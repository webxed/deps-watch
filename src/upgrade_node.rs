//! Node.js adapter: nodejs.org release index + CHANGELOG → neutral [`Spec`].
//!
//! Versions are *major* releases (`22`): that is how Node.js documents what
//! changed between lines. The version list, dates and LTS names come from
//! `https://nodejs.org/dist/index.json`; the notes come from the Markdown
//! changelog at `nodejs/node/doc/changelogs/CHANGELOG_V<major>.md`.
//!
//! - notes: every release with a "Notable Changes" section, newest first;
//! - highlights: the notable changes of `x.0.0`;
//! - compatibility: the "Semver-Major Commits" of `x.0.0` — the breaking ones;
//! - availability: not extracted — Node's changelog has no per-item "since"
//!   index, and inventing one would be guessing.
//!
//! Everything is cached on disk, so `--offline` rebuilds without the network.

use crate::upgrade::{
    Availability, Channel, Compatibility, Kind, Release, SCHEMA_VERSION, Source, Spec, now_iso8601,
    plain, truncate, version_key,
};
use std::path::PathBuf;

/// Every Node.js release, newest first, with dates and LTS names.
pub const INDEX_URL: &str = "https://nodejs.org/dist/index.json";

/// The Markdown changelog for one major line.
pub fn changelog_url(major: &str) -> String {
    format!(
        "https://raw.githubusercontent.com/nodejs/node/main/doc/changelogs/CHANGELOG_V{major}.md"
    )
}

/// Refuse to build a package from an unreasonable range.
const MAX_MAJORS: usize = 12;

/// Longest highlight kept, in characters.
const HIGHLIGHT_CHARS: usize = 160;

/// How many highlights a release may contribute.
const HIGHLIGHTS_PER_RELEASE: usize = 4;

/// Adapter options, filled from the CLI.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Major release that is *not* included (the project's current pin).
    pub from: Option<String>,
    /// Last included major; `None` or `latest` means the current stable.
    pub to: Option<String>,
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub refresh: bool,
    pub quiet: bool,
}

/// One published release from the nodejs.org index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// `v22.1.0` → `22.1.0`
    pub version: String,
    pub date: Option<String>,
    /// `Some("Jod")` for an LTS release.
    pub lts: Option<String>,
    pub pre_release: bool,
}

/// The current stable major, e.g. `22`.
pub fn current_stable(opts: &Options) -> Result<String, String> {
    let releases = fetch_index(opts)?;
    releases
        .iter()
        .filter(|release| !release.pre_release)
        .max_by_key(|release| (release.major, release.minor, release.patch))
        .map(|release| release.major.to_string())
        .ok_or_else(|| "nodejs.org index lists no stable release".to_string())
}

/// Build the neutral spec for the requested Node.js range.
pub fn build(opts: &Options) -> Result<Spec, String> {
    let from = resolve_major(
        opts.from
            .as_deref()
            .ok_or("--from is required (the Node.js major being left, e.g. 20)")?,
    )?;
    let releases = fetch_index(opts)?;
    let stable = current_stable(opts)?;
    let to = match opts.to.as_deref() {
        None | Some("latest") => stable.clone(),
        Some(version) => resolve_major(version)?,
    };
    if !opts.quiet && version_key(&stable) > version_key(&to) {
        eprintln!("note: stable {stable} is newer than --to {to}; the package stops at {to}");
    }

    let majors = select_majors(&releases, &from, &to)?;
    let mut entries = Vec::with_capacity(majors.len());
    let mut compatibility = Vec::new();
    for major in &majors {
        let changelog = crate::upgrade::fetch(
            &changelog_url(major),
            cache_dir(opts).as_deref(),
            opts.offline,
            opts.refresh,
            opts.quiet,
        )?;
        let parsed = parse_changelog(&changelog);
        let major_entry = parsed
            .releases
            .iter()
            .find(|entry| entry.version == format!("{major}.0.0"))
            // A changelog may start at a later patch (or spell its first release
            // differently); fall back to the earliest entry so the major still
            // gets highlights and compatibility notes instead of silence.
            .or_else(|| parsed.releases.first());

        let highlights = major_entry
            .into_iter()
            .flat_map(|entry| entry.notable.iter())
            .take(HIGHLIGHTS_PER_RELEASE)
            .map(|item| truncate(clean_commit(item), HIGHLIGHT_CHARS))
            .filter(|item| !item.is_empty())
            .collect();

        if let Some(entry) = major_entry {
            compatibility.extend(entry.semver_major.iter().filter_map(|item| {
                let note = clean_commit(item);
                (!note.is_empty()).then(|| Compatibility {
                    version: format!("{major}.0.0"),
                    note,
                })
            }));
        }

        entries.push(Release {
            version: major.clone(),
            date: date_of_major(&releases, major),
            channel: Channel::Stable,
            notes: render_notes(&parsed),
            highlights,
        });
    }

    Ok(Spec {
        schema: SCHEMA_VERSION,
        ecosystem: "node".to_string(),
        name: "node".to_string(),
        kind: Kind::Runtime,
        from,
        to,
        latest: Some(stable),
        generated_at: Some(now_iso8601()),
        sources: vec![Source {
            label: "nodejs.org release index".to_string(),
            url: INDEX_URL.to_string(),
        }],
        releases: entries,
        availability: Vec::<Availability>::new(),
        compatibility,
    })
}

/// Parse `https://nodejs.org/dist/index.json`.
pub fn parse_index(json: &str) -> Result<Vec<Published>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("nodejs index: {e}"))?;
    let entries = value
        .as_array()
        .ok_or_else(|| "nodejs index: expected an array".to_string())?;
    let mut releases = Vec::new();
    for entry in entries {
        let Some(version) = entry.get("version").and_then(|value| value.as_str()) else {
            continue;
        };
        let Some((major, minor, patch, pre_release)) = parse_version(version) else {
            continue;
        };
        releases.push(Published {
            major,
            minor,
            patch,
            version: version.trim_start_matches('v').to_string(),
            date: entry
                .get("date")
                .and_then(|value| value.as_str())
                .map(|value| value.to_string()),
            lts: entry
                .get("lts")
                .and_then(|value| value.as_str())
                .map(|value| value.to_string()),
            pre_release,
        });
    }
    Ok(releases)
}

/// `v22.1.0` → `(22, 1, 0, false)`; `v27.0.0-alpha.0.2.0` → pre-release.
fn parse_version(version: &str) -> Option<(u64, u64, u64, bool)> {
    let version = version.trim().trim_start_matches('v');
    let (core, rest) = match version.split_once('-') {
        Some((core, rest)) => (core, Some(rest)),
        None => (version, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    Some((major, minor, patch, rest.is_some()))
}

/// `22` or `22.1.0` → `22`.
fn resolve_major(version: &str) -> Result<String, String> {
    let version = version.trim().trim_start_matches('v');
    let major = version.split('.').next().unwrap_or_default();
    if !major.is_empty() && major.chars().all(|c| c.is_ascii_digit()) {
        Ok(major.to_string())
    } else {
        Err(format!(
            "expected a Node.js major version like 22, got {version:?}"
        ))
    }
}

/// Majors in `(from, to]` that have a stable release, ascending.
fn select_majors(releases: &[Published], from: &str, to: &str) -> Result<Vec<String>, String> {
    let (from_key, to_key) = (version_key(from), version_key(to));
    let mut stable: Vec<(u64, String)> = releases
        .iter()
        .filter(|release| !release.pre_release)
        .map(|release| (release.major, release.major.to_string()))
        .collect();
    stable.sort_by_key(|(major, _)| *major);
    stable.dedup_by_key(|(major, _)| *major);
    let chosen: Vec<String> = stable
        .into_iter()
        .filter_map(|(_, major)| {
            let key = version_key(&major);
            (key > from_key && key <= to_key).then_some(major)
        })
        .collect();
    if chosen.is_empty() {
        return Err(format!(
            "no Node.js releases between {from} (exclusive) and {to} (inclusive)"
        ));
    }
    if chosen.len() > MAX_MAJORS {
        return Err(format!(
            "the range covers {} majors (max {MAX_MAJORS}); use a narrower --from/--to",
            chosen.len()
        ));
    }
    Ok(chosen)
}

/// One release inside a CHANGELOG file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: Option<String>,
    pub notable: Vec<String>,
    pub semver_major: Vec<String>,
}

/// A CHANGELOG file, newest release first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changelog {
    pub releases: Vec<ChangelogEntry>,
}

/// Parse `doc/changelogs/CHANGELOG_V<major>.md`.
pub fn parse_changelog(markdown: &str) -> Changelog {
    let mut entries: Vec<ChangelogEntry> = Vec::new();
    let mut current: Option<ChangelogEntry> = None;
    let mut section = Section::Other;
    for line in markdown.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            let (version, date) = parse_release_heading(rest);
            current = Some(ChangelogEntry {
                version,
                date,
                ..Default::default()
            });
            section = Section::Other;
            continue;
        }
        if let Some(title) = line.strip_prefix("### ") {
            section = Section::from_title(title);
            continue;
        }
        let Some(entry) = current.as_mut() else {
            continue;
        };
        let Some(item) = line.strip_prefix("* ") else {
            continue;
        };
        match section {
            Section::Notable => entry.notable.push(item.to_string()),
            Section::SemverMajor => entry.semver_major.push(item.to_string()),
            Section::Other => {}
        }
    }
    if let Some(entry) = current {
        entries.push(entry);
    }
    Changelog { releases: entries }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Notable,
    SemverMajor,
    Other,
}

impl Section {
    fn from_title(title: &str) -> Section {
        let title = title.trim().to_ascii_lowercase();
        if title.contains("notable changes") {
            Section::Notable
        } else if title.starts_with("semver-major") {
            Section::SemverMajor
        } else {
            Section::Other
        }
    }
}

/// `2024-04-24, Version 22.0.0 (Current), @x` → (`22.0.0`, `2024-04-24`).
fn parse_release_heading(rest: &str) -> (String, Option<String>) {
    let date = rest
        .split(',')
        .next()
        .map(str::trim)
        .filter(|value| looks_like_date(value))
        .map(|value| value.to_string());
    let version = rest
        .split_once("Version ")
        .map(|(_, tail)| tail)
        .and_then(|tail| tail.split([',', ' ']).next())
        .unwrap_or_default()
        .to_string();
    (version, date)
}

fn looks_like_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
}

/// `\* [\[`hash`\](url)] - **(SEMVER-MAJOR)** **deps**: text` → `deps: text`.
fn clean_commit(item: &str) -> String {
    let tail = match item.find("] - ") {
        Some(position) => &item[position + 4..],
        None => item,
    };
    let stripped = tail.replace("**", "");
    let stripped = stripped
        .trim_start_matches("(SEMVER-MAJOR)")
        .trim_start_matches("(SEMVER-MINOR)")
        .trim_start_matches("(SEMVER-PATCH)");
    node_text(stripped.trim())
}

/// Node's changelog backslash-escapes Markdown punctuation; undo that before
/// collapsing the text for tables and bullets.
fn unescape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\'
            && let Some(&next) = chars.peek()
            && matches!(
                next,
                '_' | '*'
                    | '['
                    | ']'
                    | '`'
                    | '<'
                    | '>'
                    | '&'
                    | '|'
                    | '#'
                    | '-'
                    | '.'
                    | '('
                    | ')'
                    | '!'
            )
        {
            out.push(next);
            chars.next();
            continue;
        }
        out.push(ch);
    }
    out
}

/// Plain single-line text for a Node bullet or table cell.
fn node_text(text: &str) -> String {
    plain(&unescape_markdown(text))
}

/// Notes: one `### <version> (<date>)` block per release with notable changes.
fn render_notes(changelog: &Changelog) -> String {
    let mut out = String::new();
    for entry in &changelog.releases {
        if entry.notable.is_empty() {
            continue;
        }
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("### {}", entry.version));
        if let Some(date) = &entry.date {
            let _ = std::fmt::Write::write_fmt(&mut out, format_args!(" ({date})"));
        }
        out.push_str("\n\n");
        for item in &entry.notable {
            out.push_str("- ");
            out.push_str(&clean_commit(item));
            out.push('\n');
        }
        out.push('\n');
    }
    out.trim_end().to_string()
}

fn date_of_major(releases: &[Published], major: &str) -> Option<String> {
    let major: u64 = major.parse().ok()?;
    releases
        .iter()
        .filter(|release| release.major == major && !release.pre_release)
        .min_by_key(|release| (release.minor, release.patch))
        .and_then(|release| release.date.clone())
}

fn cache_dir(opts: &Options) -> Option<PathBuf> {
    opts.cache_dir
        .clone()
        .or_else(|| crate::cache::default_dir().map(|dir| dir.join("upgrade-notes")))
}

fn fetch_index(opts: &Options) -> Result<Vec<Published>, String> {
    parse_index(&crate::upgrade::fetch(
        INDEX_URL,
        cache_dir(opts).as_deref(),
        opts.offline,
        opts.refresh,
        opts.quiet,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = include_str!("../tests/fixtures/node/index.json");
    const CHANGELOG: &str = include_str!("../tests/fixtures/node/CHANGELOG_V22.md");

    #[test]
    fn index_yields_versions_dates_and_lts() {
        let releases = parse_index(INDEX).unwrap();
        assert_eq!(releases[0].version, "22.1.0");
        assert!(
            releases
                .iter()
                .any(|release| release.lts.as_deref() == Some("Iron"))
        );
        assert!(
            releases.iter().any(|release| release.pre_release),
            "pre-releases are parsed but flagged"
        );
        assert!(releases.iter().all(|release| release.major >= 20));
        assert_eq!(releases[0].date.as_deref(), Some("2024-05-03"));
    }

    #[test]
    fn changelog_splits_notable_and_semver_major() {
        let changelog = parse_changelog(CHANGELOG);
        let first = &changelog.releases[0];
        assert_eq!(first.version, "22.1.0");
        assert!(!first.notable.is_empty());
        assert!(first.semver_major.is_empty());

        let major = changelog
            .releases
            .iter()
            .find(|entry| entry.version == "22.0.0")
            .unwrap();
        assert_eq!(major.date.as_deref(), Some("2024-04-24"));
        assert!(!major.notable.is_empty());
        assert!(!major.semver_major.is_empty(), "breaking changes expected");
        assert!(
            clean_commit(&major.semver_major[0]).starts_with("deps:"),
            "{:?}",
            major.semver_major[0]
        );
    }

    #[test]
    fn majors_are_selected_exclusively_from() {
        let releases = parse_index(INDEX).unwrap();
        assert_eq!(select_majors(&releases, "20", "22").unwrap(), vec!["22"]);
        assert!(select_majors(&releases, "22", "22").is_err());
    }

    #[test]
    fn versions_are_normalised_to_majors() {
        assert_eq!(resolve_major("22").unwrap(), "22");
        assert_eq!(resolve_major("v22.1.0").unwrap(), "22");
        assert!(resolve_major("latest").is_err());
    }

    #[test]
    fn notes_include_notable_sections_only() {
        let changelog = parse_changelog(CHANGELOG);
        let notes = render_notes(&changelog);
        assert!(notes.contains("### 22.0.0 (2024-04-24)"), "{notes}");
        assert!(notes.contains("- "), "{notes}");
        assert!(!notes.contains("Commits"), "{notes}");
    }
}
