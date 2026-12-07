//! Python adapter: python.org release data + "What's New" → neutral [`Spec`].
//!
//! Versions are *minor* releases (`3.13`): that is the granularity Python
//! documents. The release list and the dates come from the python.org release
//! API; the notes come from `docs.python.org/3/whatsnew/<minor>.html`.
//!
//! - highlights: "Summary – Release Highlights";
//! - notes: every other section except the porting guide;
//! - availability: modules listed under "New Modules";
//! - compatibility: the bullets of "Porting to Python 3.X".
//!
//! Pages and the release list are cached on disk, so `--offline` rebuilds a
//! package without touching the network.

use crate::html;
use crate::upgrade::{
    Availability, Channel, Compatibility, Kind, Release, SCHEMA_VERSION, Source, Spec,
    markdown_bullets, now_iso8601, plain, split_sections, strip_links, truncate, version_key,
};
use std::path::PathBuf;

/// Every published Python release, with dates and pre-release flags.
pub const RELEASES_URL: &str = "https://www.python.org/api/v2/downloads/release/?format=json";

/// The "What's New" index; it lists the minors that have a page.
pub const WHATSNEW_INDEX_URL: &str = "https://docs.python.org/3/whatsnew/index.html";

/// The "What's New" page for one minor release.
pub fn whatsnew_url(minor: &str) -> String {
    format!("https://docs.python.org/3/whatsnew/{minor}.html")
}

/// Refuse to build a package from an unreasonable range.
const MAX_MINORS: usize = 20;

/// Longest highlight kept, in characters.
const HIGHLIGHT_CHARS: usize = 160;

/// How many highlights a release may contribute.
const HIGHLIGHTS_PER_RELEASE: usize = 4;

/// Adapter options, filled from the CLI.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Minor release that is *not* included (the project's current pin).
    pub from: Option<String>,
    /// Last included minor; `None` or `latest` means the current stable.
    pub to: Option<String>,
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub refresh: bool,
    pub quiet: bool,
}

/// One published release from the python.org API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    /// `3.13`
    pub minor: String,
    /// `1` for `3.13.1`
    pub patch: u64,
    /// `YYYY-MM-DD`, when the API has a date.
    pub date: Option<String>,
    pub pre_release: bool,
}

/// The current stable minor release, e.g. `3.13`.
pub fn current_stable(opts: &Options) -> Result<String, String> {
    let releases = fetch_releases(opts)?;
    releases
        .iter()
        .filter(|release| !release.pre_release)
        .max_by_key(|release| (version_key(&release.minor), release.patch))
        .map(|release| release.minor.clone())
        .ok_or_else(|| "python.org release API lists no stable release".to_string())
}

/// Build the neutral spec for the requested Python range.
pub fn build(opts: &Options) -> Result<Spec, String> {
    let from = resolve_from(opts)?;
    let releases = fetch_releases(opts)?;
    let stable = current_stable(opts)?;
    let to = match opts.to.as_deref() {
        None | Some("latest") => stable.clone(),
        Some(version) => resolve_minor(version)?,
    };
    if !opts.quiet && version_key(&stable) > version_key(&to) {
        eprintln!("note: stable {stable} is newer than --to {to}; the package stops at {to}");
    }

    let index = crate::upgrade::fetch(
        WHATSNEW_INDEX_URL,
        cache_dir(opts).as_deref(),
        opts.offline,
        opts.refresh,
        opts.quiet,
    )?;
    let available = parse_whatsnew_minors(&index);
    let minors = select_minors(&available, &from, &to)?;
    if !opts.quiet && version_key(&stable) > version_key(&to) {
        eprintln!("note: stable {stable} is newer than --to {to}; the package stops at {to}");
    }

    let mut entries = Vec::with_capacity(minors.len());
    let mut availability = Vec::new();
    let mut compatibility = Vec::new();
    for minor in &minors {
        let parsed = parse_whatsnew(&fetch_whatsnew(minor, opts)?, minor);
        availability.extend(parsed.availability);
        compatibility.extend(parsed.compatibility);
        entries.push(Release {
            version: minor.clone(),
            date: date_of_minor(&releases, minor),
            channel: Channel::Stable,
            notes: parsed.notes,
            highlights: parsed.highlights,
        });
    }

    Ok(Spec {
        schema: SCHEMA_VERSION,
        ecosystem: "python".to_string(),
        name: "cpython".to_string(),
        kind: Kind::Language,
        from,
        to,
        latest: Some(stable),
        generated_at: Some(now_iso8601()),
        sources: vec![
            Source {
                label: "python.org release API".to_string(),
                url: RELEASES_URL.to_string(),
            },
            Source {
                label: "What's New".to_string(),
                url: WHATSNEW_INDEX_URL.to_string(),
            },
        ],
        releases: entries,
        availability,
        compatibility,
    })
}

/// Parse the release API payload.
pub fn parse_releases(json: &str) -> Result<Vec<Published>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("release api: {e}"))?;
    let entries = value
        .as_array()
        .ok_or_else(|| "release api: expected an array".to_string())?;
    let mut releases = Vec::new();
    for entry in entries {
        let Some(name) = entry.get("name").and_then(|name| name.as_str()) else {
            continue;
        };
        let Some((minor, patch)) = parse_minor(name) else {
            continue;
        };
        releases.push(Published {
            minor,
            patch,
            date: entry
                .get("release_date")
                .and_then(|date| date.as_str())
                .map(|date| date.chars().take(10).collect()),
            pre_release: entry
                .get("pre_release")
                .and_then(|flag| flag.as_bool())
                .unwrap_or(false),
        });
    }
    Ok(releases)
}

/// `Python 3.13.1` → (`3.13`, 1); pre-releases such as `3.14.0a1` are skipped.
fn parse_minor(name: &str) -> Option<(String, u64)> {
    let version = name.strip_prefix("Python ")?;
    let mut parts = version.split('.');
    let major: u64 = parts.next()?.parse().ok()?;
    let minor: u64 = parts.next()?.parse().ok()?;
    let patch: u64 = parts
        .next()?
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()?;
    if major < 3 {
        return None;
    }
    Some((format!("{major}.{minor}"), patch))
}

/// Minors that have a "What's New" page, from the index page.
pub fn parse_whatsnew_minors(index: &str) -> Vec<String> {
    let mut minors: Vec<String> = Vec::new();
    let mut rest = index;
    while let Some(position) = rest.find("href=\"") {
        let tail = &rest[position + "href=\"".len()..];
        let Some(end) = tail.find('"') else {
            break;
        };
        let href = &tail[..end];
        if let Some(minor) = href.strip_suffix(".html").filter(|stem| is_minor(stem)) {
            minors.push(minor.to_string());
        }
        rest = &tail[end..];
    }
    minors.sort_by_key(|minor| version_key(minor));
    minors.dedup();
    minors
}

/// `3.13` or `3.13.1` → `3.13`.
fn resolve_minor(version: &str) -> Result<String, String> {
    let version = version.trim().trim_start_matches(['v', 'V']);
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or_default();
    let minor = parts.next().unwrap_or_default();
    if is_minor(&format!("{major}.{minor}")) {
        Ok(format!("{major}.{minor}"))
    } else {
        Err(format!(
            "expected a Python minor version like 3.13, got {version:?}"
        ))
    }
}

/// Whether `text` looks like `3.13` (digits dot digits).
fn is_minor(text: &str) -> bool {
    let mut parts = text.split('.');
    let (Some(major), Some(minor), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !major.is_empty()
        && !minor.is_empty()
        && major.chars().all(|c| c.is_ascii_digit())
        && minor.chars().all(|c| c.is_ascii_digit())
}

fn resolve_from(opts: &Options) -> Result<String, String> {
    match opts.from.as_deref() {
        Some(from) => resolve_minor(from),
        None => Err("--from is required (the Python minor being left, e.g. 3.12)".to_string()),
    }
}

/// Minors in `(from, to]`, ascending.
fn select_minors(all: &[String], from: &str, to: &str) -> Result<Vec<String>, String> {
    let (from_key, to_key) = (version_key(from), version_key(to));
    let mut chosen: Vec<String> = all
        .iter()
        .filter(|minor| {
            let key = version_key(minor);
            key > from_key && key <= to_key
        })
        .cloned()
        .collect();
    chosen.sort_by_key(|minor| version_key(minor));
    chosen.dedup();
    if chosen.is_empty() {
        return Err(format!(
            "no Python releases between {from} (exclusive) and {to} (inclusive)"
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

/// What one "What's New" page contributes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedWhatsNew {
    pub notes: String,
    pub highlights: Vec<String>,
    pub availability: Vec<Availability>,
    pub compatibility: Vec<Compatibility>,
}

/// Parse `docs.python.org/3/whatsnew/<minor>.html`.
pub fn parse_whatsnew(page: &str, minor: &str) -> ParsedWhatsNew {
    let markdown = html::to_markdown(page);
    let sections = split_sections(&markdown);

    let mut notes = String::new();
    for section in &sections {
        if is_highlights(&section.title)
            || is_porting(&section.title)
            || section
                .title
                .eq_ignore_ascii_case("Regression Test Changes")
            || section.lines.is_empty()
        {
            continue;
        }
        notes.push_str("## ");
        notes.push_str(&section.title);
        notes.push_str("\n\n");
        for line in &section.lines {
            notes.push_str(line);
            notes.push('\n');
        }
        notes.push('\n');
    }

    let highlights = sections
        .iter()
        .find(|section| is_highlights(&section.title))
        .into_iter()
        .flat_map(markdown_bullets)
        .take(HIGHLIGHTS_PER_RELEASE)
        .map(|item| truncate(strip_links(item), HIGHLIGHT_CHARS))
        .filter(|item| !item.is_empty())
        .collect();

    let availability = sections
        .iter()
        .find(|section| section.title.eq_ignore_ascii_case("New Modules"))
        .into_iter()
        .flat_map(markdown_bullets)
        .filter_map(|item| {
            let text = plain(item);
            let (item, note) = match text.split_once(':') {
                Some((name, note)) if !name.trim().is_empty() => {
                    (name.trim().to_string(), Some(note.trim().to_string()))
                }
                _ => (text, None),
            };
            (!item.is_empty()).then(|| Availability {
                item,
                since: minor.to_string(),
                note,
            })
        })
        .collect();

    let compatibility = sections
        .iter()
        .find(|section| is_porting(&section.title))
        .into_iter()
        .flat_map(markdown_bullets)
        .filter_map(|item| {
            let note = plain(item);
            (!note.is_empty()).then(|| Compatibility {
                version: minor.to_string(),
                note,
            })
        })
        .collect();

    ParsedWhatsNew {
        notes: notes.trim_end().to_string(),
        highlights,
        availability,
        compatibility,
    }
}

/// "Summary – Release Highlights" (en dash or hyphen).
fn is_highlights(title: &str) -> bool {
    let normalized = title.to_lowercase().replace('\u{2013}', "-");
    normalized.starts_with("summary") && normalized.contains("release highlights")
}

fn is_porting(title: &str) -> bool {
    title.to_ascii_lowercase().starts_with("porting to python")
}

fn date_of_minor(releases: &[Published], minor: &str) -> Option<String> {
    releases
        .iter()
        .filter(|release| release.minor == minor && !release.pre_release)
        .min_by_key(|release| release.patch)
        .and_then(|release| release.date.clone())
}

fn cache_dir(opts: &Options) -> Option<PathBuf> {
    opts.cache_dir
        .clone()
        .or_else(|| crate::cache::default_dir().map(|dir| dir.join("upgrade-notes")))
}

fn fetch_releases(opts: &Options) -> Result<Vec<Published>, String> {
    parse_releases(&crate::upgrade::fetch(
        RELEASES_URL,
        cache_dir(opts).as_deref(),
        opts.offline,
        opts.refresh,
        opts.quiet,
    )?)
}

fn fetch_whatsnew(minor: &str, opts: &Options) -> Result<String, String> {
    crate::upgrade::fetch(
        &whatsnew_url(minor),
        cache_dir(opts).as_deref(),
        opts.offline,
        opts.refresh,
        opts.quiet,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASES: &str = include_str!("../tests/fixtures/python/releases.json");
    const INDEX: &str = include_str!("../tests/fixtures/python/whatsnew-index.html");
    const PAGE: &str = include_str!("../tests/fixtures/python/whatsnew-3.13.html");

    #[test]
    fn release_api_yields_minors_and_dates() {
        let releases = parse_releases(RELEASES).unwrap();
        assert!(
            releases
                .iter()
                .any(|release| release.minor == "3.13" && release.patch == 0)
        );
        assert!(
            releases
                .iter()
                .any(|release| release.minor == "3.13" && release.patch == 1)
        );
        assert!(
            releases.iter().any(|release| release.pre_release),
            "pre-releases are parsed but flagged"
        );
        assert!(
            releases
                .iter()
                .all(|release| release.minor.starts_with("3.")),
            "2.x is skipped"
        );
    }

    #[test]
    fn index_lists_minors() {
        let minors = parse_whatsnew_minors(INDEX);
        assert!(minors.contains(&"3.12".to_string()));
        assert!(minors.contains(&"3.13".to_string()));
        assert!(
            !minors.iter().any(|minor| minor.contains("index")),
            "{minors:?}"
        );
    }

    #[test]
    fn whatsnew_page_yields_notes_highlights_and_breakage() {
        let parsed = parse_whatsnew(PAGE, "3.13");
        assert!(parsed.notes.contains("## New Features"), "{}", parsed.notes);
        assert!(
            parsed.notes.contains("## Improved Modules"),
            "{}",
            parsed.notes
        );
        assert!(
            !parsed.notes.contains("Porting to Python"),
            "porting is separate"
        );
        assert!(!parsed.notes.is_empty());
        assert!(!parsed.highlights.is_empty(), "highlights expected");
        assert!(
            parsed
                .availability
                .iter()
                .any(|item| item.item.contains("dbm.sqlite3")),
            "{:?}",
            parsed.availability
        );
        assert!(
            parsed
                .compatibility
                .iter()
                .any(|note| note.note.contains("locals()")),
            "{:?}",
            parsed.compatibility
        );
        assert!(
            parsed
                .highlights
                .iter()
                .all(|item| !item.contains("\u{b6}"))
        );
    }

    #[test]
    fn minors_are_selected_exclusively_from() {
        let all: Vec<String> = ["3.11", "3.12", "3.13", "3.14"]
            .iter()
            .map(|minor| minor.to_string())
            .collect();
        assert_eq!(select_minors(&all, "3.12", "3.13").unwrap(), vec!["3.13"]);
        assert_eq!(
            select_minors(&all, "3.11", "3.13").unwrap(),
            vec!["3.12", "3.13"]
        );
        assert!(select_minors(&all, "3.13", "3.13").is_err());
    }

    #[test]
    fn versions_are_normalised_to_minors() {
        assert_eq!(resolve_minor("3.12").unwrap(), "3.12");
        assert_eq!(resolve_minor("v3.12.4").unwrap(), "3.12");
        assert!(resolve_minor("3").is_err());
        assert!(resolve_minor("latest").is_err());
    }

    #[test]
    fn a_missing_from_is_an_error() {
        assert!(build(&Options::default()).is_err());
    }
}
