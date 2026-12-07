//! Go adapter: go.dev release list + release notes → neutral [`Spec`].
//!
//! Versions are *minor* releases (`1.23`). The version list and dates come
//! from `go.dev/doc/devel/release`; the notes come from `go.dev/doc/go1.NN`.
//!
//! - notes: every section except the introduction and platform ports;
//! - highlights: the paragraphs of "Changes to the language";
//! - availability: `h3` sections under "Standard library" that are titled
//!   "New … package";
//! - compatibility: empty — Go keeps its compatibility promise, and its notes
//!   do not mark breaking changes, so claiming any would be guessing.
//!
//! Pages are cached on disk, so `--offline` rebuilds without the network.

use crate::html;
use crate::upgrade::{
    Availability, Channel, Compatibility, Kind, Release, SCHEMA_VERSION, Section, Source, Spec,
    now_iso8601, plain, split_sections, truncate, version_key,
};
use std::path::PathBuf;

/// Every Go release, with dates, grouped by minor release on the page.
pub const RELEASES_URL: &str = "https://go.dev/doc/devel/release";

/// The release notes for one minor release.
pub fn notes_url(minor: &str) -> String {
    format!("https://go.dev/doc/go{minor}")
}

/// Refuse to build a package from an unreasonable range.
const MAX_MINORS: usize = 12;

/// Longest highlight kept, in characters.
const HIGHLIGHT_CHARS: usize = 160;

/// How many highlights a release may contribute.
const HIGHLIGHTS_PER_RELEASE: usize = 4;

/// Adapter options, filled from the CLI.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Minor release that is *not* included (e.g. `1.22`).
    pub from: Option<String>,
    /// Last included minor; `None` or `latest` means the current stable.
    pub to: Option<String>,
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub refresh: bool,
    pub quiet: bool,
}

/// One release parsed from the release page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    /// `1.23`
    pub minor: String,
    /// `0` for `1.23.0`
    pub patch: u64,
    pub date: Option<String>,
}

/// The current stable minor, e.g. `1.24`.
pub fn current_stable(opts: &Options) -> Result<String, String> {
    let releases = fetch_releases(opts)?;
    releases
        .iter()
        .max_by_key(|release| (version_key(&release.minor), release.patch))
        .map(|release| release.minor.clone())
        .ok_or_else(|| "go.dev release page lists no release".to_string())
}

/// Build the neutral spec for the requested Go range.
pub fn build(opts: &Options) -> Result<Spec, String> {
    let from = resolve_minor(
        opts.from
            .as_deref()
            .ok_or("--from is required (the Go minor being left, e.g. 1.22)")?,
    )?;
    let releases = fetch_releases(opts)?;
    let stable = current_stable(opts)?;
    let to = match opts.to.as_deref() {
        None | Some("latest") => stable.clone(),
        Some(version) => resolve_minor(version)?,
    };
    if !opts.quiet && version_key(&stable) > version_key(&to) {
        eprintln!("note: stable {stable} is newer than --to {to}; the package stops at {to}");
    }

    let minors = select_minors(&releases, &from, &to)?;
    let mut entries = Vec::with_capacity(minors.len());
    let mut availability = Vec::new();
    for minor in &minors {
        let parsed = parse_notes(
            &crate::upgrade::fetch(
                &notes_url(minor),
                cache_dir(opts).as_deref(),
                opts.offline,
                opts.refresh,
                opts.quiet,
            )?,
            minor,
        );
        availability.extend(parsed.availability);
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
        ecosystem: "go".to_string(),
        name: "go".to_string(),
        kind: Kind::Language,
        from,
        to,
        latest: Some(stable),
        generated_at: Some(now_iso8601()),
        sources: vec![Source {
            label: "go.dev release history".to_string(),
            url: RELEASES_URL.to_string(),
        }],
        releases: entries,
        availability,
        compatibility: Vec::<Compatibility>::new(),
    })
}

/// Parse `go.dev/doc/devel/release`.
pub fn parse_releases(page: &str) -> Vec<Published> {
    let text = html::to_markdown(page);
    let mut releases: Vec<Published> = Vec::new();
    let mut rest = text.as_str();
    while let Some(position) = rest.find("go1.") {
        let tail = &rest[position + "go".len()..];
        let Some((version, used)) = scan_version(tail) else {
            rest = &tail[1..];
            continue;
        };
        rest = &tail[used..];
        let after = rest.trim_start();
        let Some(date) = after
            .strip_prefix("(released ")
            .and_then(|tail| tail.split(')').next())
        else {
            continue;
        };
        let Some((minor, patch)) = split_minor(&version) else {
            continue;
        };
        if !releases
            .iter()
            .any(|release| release.minor == minor && release.patch == patch)
        {
            releases.push(Published {
                minor,
                patch,
                date: Some(date.trim().to_string()),
            });
        }
    }
    releases
}

/// Read `1.23.4` at the start of `text`; returns it and how many bytes it used.
fn scan_version(text: &str) -> Option<(String, usize)> {
    let mut used = 0;
    let mut parts = 0;
    for character in text.chars() {
        if character.is_ascii_digit() || (character == '.' && parts < 2) {
            if character == '.' {
                parts += 1;
            }
            used += 1;
        } else {
            break;
        }
    }
    let version = &text[..used];
    let parts: Vec<&str> = version.split('.').collect();
    (parts.len() == 3 && parts.iter().all(|part| !part.is_empty()))
        .then(|| (version.to_string(), used))
}

fn split_minor(version: &str) -> Option<(String, u64)> {
    let mut parts = version.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;
    let patch: u64 = parts.next()?.parse().ok()?;
    Some((format!("{major}.{minor}"), patch))
}

/// `1.22` or `go1.22.3` → `1.22`.
fn resolve_minor(version: &str) -> Result<String, String> {
    let version = version
        .trim()
        .trim_start_matches("go")
        .trim_start_matches('v');
    let mut parts = version.split('.');
    let major = parts.next().unwrap_or_default();
    let minor = parts.next().unwrap_or_default();
    let valid = !major.is_empty()
        && !minor.is_empty()
        && major.chars().all(|c| c.is_ascii_digit())
        && minor.chars().all(|c| c.is_ascii_digit());
    if valid {
        Ok(format!("{major}.{minor}"))
    } else {
        Err(format!(
            "expected a Go minor version like 1.23, got {version:?}"
        ))
    }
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
            "no Go releases between {from} (exclusive) and {to} (inclusive)"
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

/// What one release-notes page contributes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedNotes {
    pub notes: String,
    pub highlights: Vec<String>,
    pub availability: Vec<Availability>,
}

/// Parse `go.dev/doc/go1.NN`.
pub fn parse_notes(page: &str, minor: &str) -> ParsedNotes {
    let markdown = html::to_markdown(page);
    let sections = split_sections(&markdown);

    let mut notes = String::new();
    for section in &sections {
        if section.title == "(intro)"
            || is_introduction(&section.title)
            || is_ports(&section.title)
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
        .find(|section| is_language(&section.title))
        .map(prose_lines)
        .unwrap_or_default()
        .into_iter()
        .map(|text| truncate(plain(text), HIGHLIGHT_CHARS))
        .filter(|text| starts_sentence(text))
        .take(HIGHLIGHTS_PER_RELEASE)
        .collect();

    let availability = sections
        .iter()
        .filter(|section| section.title.eq_ignore_ascii_case("Standard library"))
        .flat_map(|section| section.lines.iter())
        .filter_map(|line| line.strip_prefix("### "))
        .filter_map(|title| {
            let name = new_package_name(title)?;
            Some(Availability {
                item: name,
                since: minor.to_string(),
                note: Some(title.trim().to_string()),
            })
        })
        .collect();

    ParsedNotes {
        notes: notes.trim_end().to_string(),
        highlights,
        availability,
    }
}

/// Prose lines of a section: no headings, no bullets, no fenced code.
fn prose_lines(section: &Section) -> Vec<&str> {
    let mut out = Vec::new();
    let mut fenced = false;
    for line in &section.lines {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || line.starts_with('#') || line.starts_with("- ") {
            continue;
        }
        out.push(line.as_str());
    }
    out
}

/// A paragraph cut in two by a `<pre>` block leaves a lowercase remainder; those
/// fragments are not highlights on their own.
fn starts_sentence(text: &str) -> bool {
    text.chars()
        .next()
        .is_some_and(|first| !first.is_lowercase())
}

fn is_introduction(title: &str) -> bool {
    title.to_ascii_lowercase().starts_with("introduction to go")
}

fn is_ports(title: &str) -> bool {
    title.eq_ignore_ascii_case("Ports")
}

fn is_language(title: &str) -> bool {
    title.eq_ignore_ascii_case("Changes to the language")
}

/// `New unique package` → `unique`.
fn new_package_name(title: &str) -> Option<String> {
    let lower = title.to_ascii_lowercase();
    if !lower.starts_with("new ") || !lower.contains(" package") {
        return None;
    }
    let name = title
        .trim_start_matches("New ")
        .trim_end_matches(" package")
        .trim();
    (!name.is_empty()).then(|| name.to_string())
}

fn date_of_minor(releases: &[Published], minor: &str) -> Option<String> {
    releases
        .iter()
        .filter(|release| release.minor == minor)
        .min_by_key(|release| release.patch)
        .and_then(|release| release.date.clone())
}

fn cache_dir(opts: &Options) -> Option<PathBuf> {
    opts.cache_dir
        .clone()
        .or_else(|| crate::cache::default_dir().map(|dir| dir.join("upgrade-notes")))
}

fn fetch_releases(opts: &Options) -> Result<Vec<Published>, String> {
    let page = crate::upgrade::fetch(
        RELEASES_URL,
        cache_dir(opts).as_deref(),
        opts.offline,
        opts.refresh,
        opts.quiet,
    )?;
    let releases = parse_releases(&page);
    if releases.is_empty() {
        return Err("go.dev release page has no parseable releases".to_string());
    }
    Ok(releases)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASES: &str = include_str!("../tests/fixtures/go/releases.html");
    const NOTES: &str = include_str!("../tests/fixtures/go/go1.23.html");

    #[test]
    fn release_page_yields_minors_and_dates() {
        let releases = parse_releases(RELEASES);
        assert!(
            releases
                .iter()
                .any(|release| release.minor == "1.23" && release.patch == 0)
        );
        assert_eq!(
            date_of_minor(&releases, "1.23").as_deref(),
            Some("2024-08-13")
        );
        assert!(
            releases.iter().any(|release| release.patch == 1),
            "patches parsed"
        );
        assert!(releases.iter().any(|release| release.minor == "1.22"));
    }

    #[test]
    fn notes_yield_sections_highlights_and_new_packages() {
        let parsed = parse_notes(NOTES, "1.23");
        assert!(
            parsed.notes.contains("## Changes to the language"),
            "{}",
            parsed.notes
        );
        assert!(
            parsed.notes.contains("## Standard library"),
            "{}",
            parsed.notes
        );
        assert!(
            !parsed.notes.contains("Introduction to Go"),
            "intro dropped"
        );
        assert!(!parsed.notes.contains("## Ports"), "ports dropped");
        assert!(
            !parsed.highlights.is_empty(),
            "language paragraphs expected"
        );
        assert!(
            parsed.availability.iter().any(|item| item.item == "unique"),
            "{:?}",
            parsed.availability
        );
    }

    #[test]
    fn minors_are_selected_exclusively_from() {
        let releases = parse_releases(RELEASES);
        assert_eq!(
            select_minors(&releases, "1.21", "1.23").unwrap(),
            vec!["1.22", "1.23"]
        );
        assert!(select_minors(&releases, "1.23", "1.23").is_err());
    }

    #[test]
    fn versions_are_normalised_to_minors() {
        assert_eq!(resolve_minor("1.23").unwrap(), "1.23");
        assert_eq!(resolve_minor("go1.23.4").unwrap(), "1.23");
        assert!(resolve_minor("latest").is_err());
    }

    #[test]
    fn paragraph_helpers_ignore_markup() {
        assert_eq!(
            new_package_name("New unique package").as_deref(),
            Some("unique")
        );
        assert_eq!(
            new_package_name("New structs package").as_deref(),
            Some("structs")
        );
        assert_eq!(new_package_name("Iterator changes"), None);
        assert!(starts_sentence("The range clause now accepts iterators."));
        assert!(!starts_sentence("as range expressions."));
    }
}
