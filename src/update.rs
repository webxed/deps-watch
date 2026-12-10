//! `--update`: check published releases and print update instructions.
//!
//! The check is intentionally read-only and never changes the installed binary.
//! It asks crates.io (the source `cargo install` uses) and the GitHub releases
//! API (the source a checkout pulls from), then prints both update paths.

use semver::Version;

/// Crate name and repository shown in the update instructions.
const CRATE_NAME: &str = "deps-watch";
const REPO: &str = "webxed/deps-watch";

const CRATES_URL: &str = "https://crates.io/api/v1/crates/deps-watch";
const GITHUB_URL: &str = "https://api.github.com/repos/webxed/deps-watch/releases/latest";

/// Result of asking one release source about the latest version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// A newer version than the running binary is published.
    Available(String),
    /// The running binary is the latest published version.
    UpToDate(String),
    /// The source could not be reached or did not report a usable version.
    Unknown(String),
}

/// What `--update` reports for the running binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub current: String,
    pub cargo: Check,
    pub git: Check,
}

/// Version compiled into this binary.
pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Ask both release sources. `offline` skips the network entirely.
pub fn check(offline: bool) -> Report {
    let current = current_version();
    if offline {
        let skipped = Check::Unknown("skipped (--offline)".to_string());
        return Report {
            current,
            cargo: skipped.clone(),
            git: skipped,
        };
    }
    let cargo = match crate::http::get_url(CRATES_URL) {
        Ok(body) => classify(&current, parse_crates(&body)),
        Err(e) => Check::Unknown(e),
    };
    let git = match crate::http::get_url(GITHUB_URL) {
        Ok(body) => classify(&current, parse_github(&body)),
        Err(e) => Check::Unknown(e),
    };
    Report {
        current,
        cargo,
        git,
    }
}

/// Compare the running version with a published one.
fn classify(current: &str, latest: Option<String>) -> Check {
    let Some(latest) = latest else {
        return Check::Unknown("no version in the response".to_string());
    };
    let (Ok(current), Ok(published)) = (Version::parse(current), Version::parse(&latest)) else {
        return Check::Unknown(format!("unparseable version {latest}"));
    };
    if published > current {
        Check::Available(latest)
    } else {
        Check::UpToDate(latest)
    }
}

/// Latest stable version from the crates.io crate endpoint.
pub fn parse_crates(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let krate = value.get("crate")?;
    ["max_stable_version", "newest_version", "max_version"]
        .iter()
        .find_map(|key| {
            let version = krate.get(*key)?.as_str()?;
            Version::parse(version).ok().map(|_| version.to_string())
        })
}

/// Release tag from the GitHub `releases/latest` endpoint, without a leading `v`.
pub fn parse_github(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let tag = value.get("tag_name")?.as_str()?.trim();
    let tag = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag);
    Version::parse(tag).ok().map(|_| tag.to_string())
}

fn describe(check: &Check) -> String {
    match check {
        Check::Available(version) => format!("{version} available"),
        Check::UpToDate(version) => format!("{version} (up to date)"),
        Check::Unknown(reason) => format!("unknown: {reason}"),
    }
}

fn has_update(report: &Report) -> bool {
    matches!(&report.cargo, Check::Available(_)) || matches!(&report.git, Check::Available(_))
}

/// Human-readable report and update instructions.
pub fn render_text(report: &Report) -> String {
    let mut out = format!("{CRATE_NAME} {} — update check\n\n", report.current);
    out.push_str(&format!("  crates.io  {}\n", describe(&report.cargo)));
    out.push_str(&format!("  GitHub     {}\n", describe(&report.git)));
    if has_update(report) {
        out.push_str("\nA newer release is available. Update one of these ways:\n");
    } else if matches!(&report.cargo, Check::Unknown(_)) || matches!(&report.git, Check::Unknown(_))
    {
        out.push_str("\nCould not confirm a newer release. To update anyway:\n");
    } else {
        out.push_str("\nNo newer release found. To update anyway:\n");
    }
    out.push_str("\nWith Cargo:\n");
    out.push_str(&format!("  cargo install {CRATE_NAME} --locked --force\n"));
    out.push_str("\nFrom Git:\n");
    out.push_str(&format!(
        "  git clone https://github.com/{REPO}.git   # first time\n"
    ));
    out.push_str("  cd deps-watch && git pull\n");
    out.push_str("  cargo install --path . --locked --force\n");
    out.push_str(&format!(
        "\nSource: https://github.com/{REPO} · https://crates.io/crates/{CRATE_NAME}\n"
    ));
    out
}

/// Machine-readable report for `--update --json`.
pub fn render_json(report: &Report) -> String {
    let value = serde_json::json!({
        "current": report.current,
        "cargo": check_json(&report.cargo),
        "git": check_json(&report.git),
        "instructions": {
            "cargo": format!("cargo install {CRATE_NAME} --locked --force"),
            "git": "git pull && cargo install --path . --locked --force".to_string(),
            "repository": format!("https://github.com/{REPO}"),
        },
    });
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

fn check_json(check: &Check) -> serde_json::Value {
    match check {
        Check::Available(version) => {
            serde_json::json!({ "status": "available", "version": version })
        }
        Check::UpToDate(version) => {
            serde_json::json!({ "status": "up-to-date", "version": version })
        }
        Check::Unknown(reason) => serde_json::json!({ "status": "unknown", "error": reason }),
    }
}

/// Entry point for the `--update` fast path.
pub fn run(json: bool, offline: bool) -> i32 {
    let report = check(offline);
    if json {
        println!("{}", render_json(&report));
    } else {
        print!("{}", render_text(&report));
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_crates_endpoint() {
        let body = r#"{"crate":{"id":"deps-watch","max_stable_version":"1.99.0","newest_version":"1.99.0"}}"#;
        assert_eq!(parse_crates(body).as_deref(), Some("1.99.0"));
        // A pre-release-only or malformed value is not offered as stable news.
        assert_eq!(
            parse_crates(r#"{"crate":{"max_stable_version":null}}"#),
            None
        );
        assert_eq!(parse_crates("not json"), None);
    }

    #[test]
    fn parses_the_github_release_tag() {
        assert_eq!(
            parse_github(r#"{"tag_name":"v1.99.0"}"#).as_deref(),
            Some("1.99.0")
        );
        assert_eq!(
            parse_github(r#"{"tag_name":"1.99.0"}"#).as_deref(),
            Some("1.99.0")
        );
        assert_eq!(parse_github(r#"{"message":"Not Found"}"#), None);
    }

    #[test]
    fn classifies_newer_and_current_versions() {
        assert_eq!(
            classify("1.98.0", Some("1.99.0".to_string())),
            Check::Available("1.99.0".to_string())
        );
        assert_eq!(
            classify("1.99.0", Some("1.99.0".to_string())),
            Check::UpToDate("1.99.0".to_string())
        );
        assert_eq!(
            classify("1.99.0", Some("1.98.0".to_string())),
            Check::UpToDate("1.98.0".to_string())
        );
        assert!(matches!(classify("1.98.0", None), Check::Unknown(_)));
    }

    #[test]
    fn text_report_names_both_update_paths() {
        let report = Report {
            current: "1.98.0".to_string(),
            cargo: Check::Available("1.99.0".to_string()),
            git: Check::Unknown("offline".to_string()),
        };
        let text = render_text(&report);
        assert!(
            text.contains("cargo install deps-watch --locked --force"),
            "{text}"
        );
        assert!(
            text.contains("git clone https://github.com/webxed/deps-watch.git"),
            "{text}"
        );
        assert!(text.contains("1.99.0 available"), "{text}");
    }

    #[test]
    fn json_report_is_machine_readable() {
        let report = Report {
            current: "1.98.0".to_string(),
            cargo: Check::UpToDate("1.98.0".to_string()),
            git: Check::Unknown("offline".to_string()),
        };
        let value: serde_json::Value = serde_json::from_str(&render_json(&report)).unwrap();
        assert_eq!(value["current"], "1.98.0");
        assert_eq!(value["cargo"]["status"], "up-to-date");
        assert_eq!(value["git"]["status"], "unknown");
        assert!(
            value["instructions"]["cargo"]
                .as_str()
                .unwrap()
                .contains("cargo install")
        );
    }
}
