//! PHP adapter: php.net release JSON → neutral [`Spec`].
//!
//! Versions are *minors* (`8.1`, `8.2`, …, `8.6`). Two structured JSON
//! documents drive it — nothing is scraped:
//!
//! - `index.php?json` lists each major's latest release and the currently
//!   supported minors;
//! - `index.php?json&version=<major>&max=1000` maps every release of one major
//!   to its date and tags.
//!
//! One [`Release`] is emitted per minor in range, carrying the minor's latest
//! patch. The notes are synthesized from that patch (version, date, security
//! tag, support status) because the JSON has no changelog text — only per
//! release-notes pages, linked from the notes.
//!
//! Pages are cached on disk, so `--offline` rebuilds without the network.

use crate::upgrade::{
    Availability, Channel, Compatibility, Kind, Release, SCHEMA_VERSION, Source, Spec, now_iso8601,
    version_key,
};
use std::path::PathBuf;

/// Overview: each major's latest release and the supported minors.
pub const RELEASES_URL: &str = "https://www.php.net/releases/index.php?json";

/// Every release of one major, as a `{version: {date, tags}}` map.
pub fn major_url(major: &str) -> String {
    format!("https://www.php.net/releases/index.php?json&version={major}&max=1000")
}

/// Refuse to build a package from an unreasonable range.
const MAX_MINORS: usize = 12;

/// Adapter options, filled from the CLI.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Minor that is *not* included (e.g. `8.1`).
    pub from: Option<String>,
    /// Last included minor; `None` or `latest` means the current stable.
    pub to: Option<String>,
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub refresh: bool,
    pub quiet: bool,
}

/// The current stable minor and the supported-minor list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overview {
    /// Highest release minor across majors, e.g. `8.6`.
    pub stable: String,
    /// Majors that exist, e.g. `["8", "7"]`.
    pub majors: Vec<String>,
    /// Minors currently in support, e.g. `["8.2", "8.3", "8.4", "8.5", "8.6"]`.
    pub supported: Vec<String>,
}

/// One release parsed from a major's map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    /// `8.5`
    pub minor: String,
    /// `8.5.13`
    pub version: String,
    pub patch: u64,
    pub date: Option<String>,
    pub security: bool,
}

/// The current stable minor, e.g. `8.6`.
pub fn current_stable(opts: &Options) -> Result<String, String> {
    Ok(fetch_overview(opts)?.stable)
}

/// Build the neutral spec for the requested PHP minor range.
pub fn build(opts: &Options) -> Result<Spec, String> {
    let from = resolve_minor(
        opts.from
            .as_deref()
            .ok_or("--from is required (the PHP minor being left, e.g. 8.1)")?,
    )?;
    let overview = fetch_overview(opts)?;
    let stable = overview.stable.clone();
    let to = match opts.to.as_deref() {
        None | Some("latest") => stable.clone(),
        Some(version) => resolve_minor(version)?,
    };
    if !opts.quiet && version_key(&stable) > version_key(&to) {
        eprintln!("note: stable {stable} is newer than --to {to}; the package stops at {to}");
    }

    let majors: Vec<String> = majors_between(&from, &to)
        .into_iter()
        .filter(|major| overview.majors.contains(major))
        .collect();
    let mut all = Vec::new();
    let mut sources = vec![Source {
        label: "php.net releases".to_string(),
        url: RELEASES_URL.to_string(),
    }];
    for major in &majors {
        let url = major_url(major);
        let page = crate::upgrade::fetch(
            &url,
            cache_dir(opts).as_deref(),
            opts.offline,
            opts.refresh,
            opts.quiet,
        )?;
        sources.push(Source {
            label: format!("php.net {major}.x releases"),
            url,
        });
        all.extend(parse_major(&page)?);
    }

    let latest = latest_per_minor(all);
    let minors = select_minors(&latest, &from, &to)?;
    let mut entries = Vec::with_capacity(minors.len());
    for minor in &minors {
        let release = latest
            .iter()
            .find(|release| &release.minor == minor)
            .expect("selected minor comes from the release set");
        entries.push(Release {
            version: minor.clone(),
            date: release.date.clone(),
            channel: Channel::Stable,
            notes: render_notes(release, &overview.supported),
            highlights: highlights(release, &overview.supported),
        });
    }

    Ok(Spec {
        schema: SCHEMA_VERSION,
        ecosystem: "php".to_string(),
        name: "php".to_string(),
        kind: Kind::Language,
        from,
        to,
        latest: Some(stable),
        generated_at: Some(now_iso8601()),
        sources,
        releases: entries,
        availability: Vec::<Availability>::new(),
        compatibility: Vec::<Compatibility>::new(),
    })
}

/// Parse `index.php?json`.
pub fn parse_overview(json: &str) -> Result<Overview, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("php releases overview: {e}"))?;
    let map = value
        .as_object()
        .ok_or_else(|| "php releases overview: expected an object".to_string())?;
    let mut majors = Vec::new();
    let mut supported: Vec<String> = Vec::new();
    let mut best_minor: Option<String> = None;
    for (major, entry) in map {
        let Some(version) = entry.get("version").and_then(|value| value.as_str()) else {
            continue;
        };
        majors.push(major.clone());
        if let Some(list) = entry.get("supported_versions").and_then(|v| v.as_array()) {
            for item in list {
                if let Some(minor) = item.as_str()
                    && !supported.iter().any(|seen| seen == minor)
                {
                    supported.push(minor.to_string());
                }
            }
        }
        let minor = minor_of(version);
        let newer = best_minor
            .as_ref()
            .map(|best| version_key(&minor) > version_key(best))
            .unwrap_or(true);
        if newer {
            best_minor = Some(minor);
        }
    }
    let stable = best_minor.ok_or_else(|| "php releases overview lists no release".to_string())?;
    majors.sort_by_key(|major| major.parse::<u64>().unwrap_or(0));
    Ok(Overview {
        stable,
        majors,
        supported,
    })
}

/// Parse one major's `{version: {date, tags}}` map.
pub fn parse_major(json: &str) -> Result<Vec<Published>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("php releases: {e}"))?;
    let map = value
        .as_object()
        .ok_or_else(|| "php releases: expected an object".to_string())?;
    let mut releases = Vec::new();
    for (version, entry) in map {
        let Some((major, minor, patch)) = parse_version(version) else {
            continue;
        };
        let security = entry
            .get("tags")
            .and_then(|tags| tags.as_array())
            .map(|tags| tags.iter().any(|tag| tag.as_str() == Some("security")))
            .unwrap_or(false);
        releases.push(Published {
            minor: format!("{major}.{minor}"),
            version: version.clone(),
            patch,
            date: entry
                .get("date")
                .and_then(|date| date.as_str())
                .and_then(iso_date),
            security,
        });
    }
    Ok(releases)
}

/// `8.5.13` → `("8", "5", 13)`.
fn parse_version(version: &str) -> Option<(String, String, u64)> {
    let mut parts = version.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;
    let patch: u64 = parts.next().unwrap_or("0").parse().ok()?;
    Some((major.to_string(), minor.to_string(), patch))
}

/// `19 Nov 2026` → `2026-11-19`.
fn iso_date(human: &str) -> Option<String> {
    let mut parts = human.split_whitespace();
    let day: u32 = parts.next()?.parse().ok()?;
    let month = month_number(parts.next()?)?;
    let year: u32 = parts.next()?.parse().ok()?;
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

fn month_number(abbr: &str) -> Option<u32> {
    Some(match abbr {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    })
}

/// `php8.4`, `v8.4`, `8.4.1`, `8` → `8.4`, `8.4`, `8.4`, `8.0`.
fn resolve_minor(version: &str) -> Result<String, String> {
    let lower = version.trim().to_ascii_lowercase();
    let bare = lower
        .trim_start_matches('v')
        .trim_start_matches("php")
        .trim();
    let mut parts = bare.split('.');
    let major = parts.next().unwrap_or_default();
    let minor: String = parts
        .next()
        .unwrap_or("0")
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let valid = !major.is_empty() && major.chars().all(|c| c.is_ascii_digit());
    if !valid {
        return Err(format!("expected a PHP minor like 8.1, got {version:?}"));
    }
    let minor = if minor.is_empty() {
        "0"
    } else {
        minor.as_str()
    };
    Ok(format!("{major}.{minor}"))
}

/// `8.6.0` → `8.6`.
fn minor_of(version: &str) -> String {
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or_default();
    let minor = parts.next().unwrap_or("0");
    format!("{major}.{minor}")
}

/// Majors spanned by `[from, to]`, ascending.
fn majors_between(from: &str, to: &str) -> Vec<String> {
    let start = from.split('.').next().and_then(|m| m.parse::<u64>().ok());
    let end = to.split('.').next().and_then(|m| m.parse::<u64>().ok());
    match (start, end) {
        (Some(start), Some(end)) if start <= end => (start..=end).map(|m| m.to_string()).collect(),
        _ => Vec::new(),
    }
}

/// Keep one entry per minor: its highest patch.
fn latest_per_minor(releases: Vec<Published>) -> Vec<Published> {
    let mut out: Vec<Published> = Vec::new();
    for release in releases {
        match out.iter_mut().find(|seen| seen.minor == release.minor) {
            Some(existing) => {
                if release.patch > existing.patch {
                    *existing = release;
                }
            }
            None => out.push(release),
        }
    }
    out
}

/// Minors in `(from, to]`, ascending.
fn select_minors(releases: &[Published], from: &str, to: &str) -> Result<Vec<String>, String> {
    let (from_key, to_key) = (version_key(from), version_key(to));
    let mut minors: Vec<String> = releases
        .iter()
        .map(|release| release.minor.clone())
        .collect();
    minors.sort_by_key(|minor| version_key(minor));
    minors.dedup();
    let chosen: Vec<String> = minors
        .into_iter()
        .filter(|minor| {
            let key = version_key(minor);
            key > from_key && key <= to_key
        })
        .collect();
    if chosen.is_empty() {
        return Err(format!(
            "no PHP releases between {from} (exclusive) and {to} (inclusive)"
        ));
    }
    if chosen.len() > MAX_MINORS {
        return Err(format!(
            "the range covers {} minors (max {MAX_MINORS}); use a narrower --from/--to",
            chosen.len()
        ));
    }
    Ok(chosen)
}

fn render_notes(release: &Published, supported: &[String]) -> String {
    let date = release.date.as_deref().unwrap_or("date unknown");
    let mut lines = vec![format!(
        "- **Latest release:** {} ({date})",
        release.version
    )];
    if release.security {
        lines.push("- **Security release:** the latest patch includes security fixes".to_string());
    }
    if !supported.is_empty() && !supported.iter().any(|minor| minor == &release.minor) {
        lines.push("- **Support:** this minor is no longer in the supported list".to_string());
    }
    lines.push(format!(
        "- **Release notes:** {}",
        release_page(&release.version)
    ));
    lines.join("\n")
}

fn highlights(release: &Published, supported: &[String]) -> Vec<String> {
    let mut items = vec![
        format!("Target PHP {}", release.minor),
        format!("Update to {}", release.version),
    ];
    if release.security {
        items.push(format!("{} includes security fixes", release.version));
    }
    if !supported.is_empty() && !supported.iter().any(|minor| minor == &release.minor) {
        items.push(format!(
            "PHP {} is no longer supported; plan a move off it",
            release.minor
        ));
    }
    items
}

/// `8.5.12` → `https://www.php.net/releases/8_5_12.php`.
fn release_page(version: &str) -> String {
    format!(
        "https://www.php.net/releases/{}.php",
        version.replace('.', "_")
    )
}

fn cache_dir(opts: &Options) -> Option<PathBuf> {
    opts.cache_dir
        .clone()
        .or_else(|| crate::cache::default_dir().map(|dir| dir.join("upgrade-notes")))
}

fn fetch_overview(opts: &Options) -> Result<Overview, String> {
    let page = crate::upgrade::fetch(
        RELEASES_URL,
        cache_dir(opts).as_deref(),
        opts.offline,
        opts.refresh,
        opts.quiet,
    )?;
    parse_overview(&page)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OVERVIEW: &str = r#"{
      "8": {"version": "8.6.0", "date": "19 Nov 2026",
            "supported_versions": ["8.2", "8.3", "8.4", "8.5", "8.6"]},
      "7": {"version": "7.4.33", "date": "03 Nov 2022"}
    }"#;

    const MAJOR_8: &str = r#"{
      "8.2.0": {"date": "08 Dec 2022", "tags": []},
      "8.3.0": {"date": "23 Nov 2023", "tags": []},
      "8.3.14": {"date": "19 Dec 2023", "tags": ["security"]},
      "8.4.0": {"date": "21 Nov 2024", "tags": []},
      "8.4.1": {"date": "19 Dec 2024", "tags": ["security"]}
    }"#;

    #[test]
    fn overview_yields_stable_and_supported() {
        let overview = parse_overview(OVERVIEW).unwrap();
        assert_eq!(overview.stable, "8.6");
        assert_eq!(overview.majors, vec!["7", "8"]);
        assert!(overview.supported.contains(&"8.6".to_string()));
        assert!(!overview.supported.contains(&"7.4".to_string()));
    }

    #[test]
    fn major_map_keeps_the_latest_patch() {
        let releases = latest_per_minor(parse_major(MAJOR_8).unwrap());
        let minor = releases.iter().find(|r| r.minor == "8.4").unwrap();
        assert_eq!(minor.version, "8.4.1");
        assert_eq!(minor.date.as_deref(), Some("2024-12-19"));
        assert!(minor.security);
    }

    #[test]
    fn minors_are_selected_exclusively_from() {
        let releases = latest_per_minor(parse_major(MAJOR_8).unwrap());
        let chosen = select_minors(&releases, "8.2", "8.4").unwrap();
        assert_eq!(chosen, vec!["8.3", "8.4"]);
    }

    #[test]
    fn minors_normalise() {
        assert_eq!(resolve_minor("php8.4").unwrap(), "8.4");
        assert_eq!(resolve_minor("8.4.1").unwrap(), "8.4");
        assert_eq!(resolve_minor("8").unwrap(), "8.0");
        assert!(resolve_minor("latest").is_err());
    }

    #[test]
    fn dates_are_normalised_to_iso() {
        assert_eq!(iso_date("19 Nov 2026").as_deref(), Some("2026-11-19"));
        assert_eq!(iso_date("03 Nov 2022").as_deref(), Some("2022-11-03"));
    }

    #[test]
    fn notes_and_highlights_describe_the_minor() {
        let releases = latest_per_minor(parse_major(MAJOR_8).unwrap());
        let release = releases.iter().find(|r| r.minor == "8.4").unwrap();
        let notes = render_notes(release, &["8.2".to_string(), "8.4".to_string()]);
        assert!(
            notes.contains("Latest release:** 8.4.1 (2024-12-19)"),
            "{notes}"
        );
        assert!(notes.contains("security fixes"), "{notes}");
        assert!(
            !notes.contains("no longer in the supported list"),
            "{notes}"
        );
        let items = highlights(release, &["8.2".to_string(), "8.4".to_string()]);
        assert!(items.iter().any(|item| item == "Target PHP 8.4"));
        assert!(items.iter().any(|item| item.contains("security fixes")));
    }
}
