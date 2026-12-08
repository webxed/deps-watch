//! Ruby adapter: ruby-lang.org release table + per-minor `NEWS.md` → neutral
//! [`Spec`].
//!
//! Versions are *minors* (`3.3`, `3.4`, `4.0`). Two sources drive it:
//!
//! - the releases page `ruby-lang.org/en/downloads/releases/` lists every
//!   release with its date as a plain HTML table — this gives each minor's
//!   latest patch and date, and the current stable minor;
//! - `raw.githubusercontent.com/ruby/ruby/ruby_<major>_<minor>/NEWS.md` is the
//!   cumulative release notes for moving to that minor: the "Language changes"
//!   bullets become highlights, the "Compatibility issues" bullets become the
//!   compatibility list, and the whole document is the notes.
//!
//! One [`Release`] is emitted per minor in range, carrying the minor's latest
//! patch date. Pages are cached on disk, so `--offline` rebuilds without the
//! network.

use crate::upgrade::{
    Availability, Channel, Compatibility, Kind, Release, SCHEMA_VERSION, Section, Source, Spec,
    now_iso8601, plain, split_sections, truncate, version_key,
};
use std::path::PathBuf;

/// The releases table: every Ruby release with its date.
pub const RELEASES_URL: &str = "https://www.ruby-lang.org/en/downloads/releases/";

/// The cumulative `NEWS.md` for one minor, on its maintenance branch.
pub fn news_url(minor: &str) -> String {
    let branch = minor.replace('.', "_");
    format!("https://raw.githubusercontent.com/ruby/ruby/ruby_{branch}/NEWS.md")
}

/// Refuse to build a package from an unreasonable range.
const MAX_MINORS: usize = 16;

/// Longest highlight kept, in characters.
const HIGHLIGHT_CHARS: usize = 240;
/// How many highlights a release may contribute.
const MAX_HIGHLIGHTS: usize = 10;
/// Longest compatibility note kept, in characters.
const COMPAT_CHARS: usize = 240;

/// Adapter options, filled from the CLI.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Minor that is *not* included (e.g. `3.3`).
    pub from: Option<String>,
    /// Last included minor; `None` or `latest` means the current stable.
    pub to: Option<String>,
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub refresh: bool,
    pub quiet: bool,
}

/// One release parsed from the releases table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    /// `3.4`
    pub minor: String,
    /// `3.4.13`
    pub version: String,
    pub patch: u64,
    pub date: Option<String>,
}

/// The current stable minor, e.g. `4.0`.
pub fn current_stable(opts: &Options) -> Result<String, String> {
    fetch_releases(opts)?
        .into_iter()
        .max_by_key(|release| version_key(&release.minor))
        .map(|release| release.minor)
        .ok_or_else(|| "ruby releases: no stable release found".to_string())
}

/// Build the neutral spec for the requested Ruby minor range.
pub fn build(opts: &Options) -> Result<Spec, String> {
    let from = resolve_minor(
        opts.from
            .as_deref()
            .ok_or("--from is required (the Ruby minor being left, e.g. 3.3)")?,
    )?;
    let latest = latest_per_minor(fetch_releases(opts)?);
    let stable = latest
        .iter()
        .max_by_key(|release| version_key(&release.minor))
        .map(|release| release.minor.clone())
        .ok_or_else(|| "ruby releases: no stable release found".to_string())?;
    let to = match opts.to.as_deref() {
        None | Some("latest") => stable.clone(),
        Some(version) => resolve_minor(version)?,
    };
    if !opts.quiet && version_key(&stable) > version_key(&to) {
        eprintln!("note: stable {stable} is newer than --to {to}; the package stops at {to}");
    }

    let minors = select_minors(&latest, &from, &to)?;
    let mut entries = Vec::with_capacity(minors.len());
    let mut compatibility = Vec::new();
    let mut sources = vec![Source {
        label: "ruby-lang.org releases".to_string(),
        url: RELEASES_URL.to_string(),
    }];
    for minor in &minors {
        let release = latest
            .iter()
            .find(|release| &release.minor == minor)
            .expect("selected minor comes from the release set");
        let url = news_url(minor);
        let page = crate::upgrade::fetch(
            &url,
            cache_dir(opts).as_deref(),
            opts.offline,
            opts.refresh,
            opts.quiet,
        )?;
        let parsed = parse_notes(&page, minor);
        sources.push(Source {
            label: format!("Ruby {minor} NEWS"),
            url,
        });
        compatibility.extend(parsed.compatibility);
        entries.push(Release {
            version: minor.clone(),
            date: release.date.clone(),
            channel: Channel::Stable,
            notes: parsed.notes,
            highlights: parsed.highlights,
        });
    }

    Ok(Spec {
        schema: SCHEMA_VERSION,
        ecosystem: "ruby".to_string(),
        name: "ruby".to_string(),
        kind: Kind::Language,
        from,
        to,
        latest: Some(stable),
        generated_at: Some(now_iso8601()),
        sources,
        releases: entries,
        availability: Vec::<Availability>::new(),
        compatibility,
    })
}

/// Parse the releases table: one [`Published`] per stable release row.
///
/// Preview rows such as `Ruby 4.1.0-preview1` are skipped by [`split_minor`].
pub fn parse_releases(html: &str) -> Vec<Published> {
    let lines: Vec<&str> = html.lines().collect();
    let mut out = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let Some(version) = ruby_cell(line) else {
            continue;
        };
        let Some((minor, patch)) = split_minor(&version) else {
            continue;
        };
        let date = lines[index + 1..]
            .iter()
            .take(3)
            .find_map(|near| date_cell(near));
        out.push(Published {
            minor,
            version,
            patch,
            date,
        });
    }
    out
}

/// The version inside a `<td>Ruby X.Y.Z</td>` cell.
fn ruby_cell(line: &str) -> Option<String> {
    let start = line.find("<td>Ruby ")? + "<td>Ruby ".len();
    let rest = &line[start..];
    let end = rest.find("</td>")?;
    let version = rest[..end].trim();
    (!version.is_empty()).then(|| version.to_string())
}

/// The date inside a `<td>YYYY-MM-DD</td>` cell.
fn date_cell(line: &str) -> Option<String> {
    let start = line.find("<td>")? + "<td>".len();
    let rest = &line[start..];
    let end = rest.find("</td>")?;
    let text = rest[..end].trim();
    is_iso_date(text).then(|| text.to_string())
}

/// `true` for exactly `YYYY-MM-DD`.
fn is_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

/// `3.4.13` → `("3.4", 13)`; previews such as `4.1.0-preview1` are rejected.
fn split_minor(version: &str) -> Option<(String, u64)> {
    let mut parts = version.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;
    let patch = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let numeric = [major, minor, patch]
        .iter()
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()));
    if !numeric {
        return None;
    }
    Some((format!("{major}.{minor}"), patch.parse().ok()?))
}

/// `ruby-3.4.1`, `v3.4`, `3.4.1`, `3` → `3.4`, `3.4`, `3.4`, `3.0`.
fn resolve_minor(version: &str) -> Result<String, String> {
    let lower = version.trim().to_ascii_lowercase();
    let bare = lower
        .trim_start_matches("ruby-")
        .trim_start_matches("ruby")
        .trim_start_matches('v')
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
        return Err(format!("expected a Ruby minor like 3.4, got {version:?}"));
    }
    let minor = if minor.is_empty() {
        "0"
    } else {
        minor.as_str()
    };
    Ok(format!("{major}.{minor}"))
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
            "no Ruby minors in ({from}, {to}]; check --from/--to against ruby-lang.org"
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

/// Release notes extracted from one minor's `NEWS.md`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedNotes {
    pub notes: String,
    pub highlights: Vec<String>,
    pub compatibility: Vec<Compatibility>,
}

/// Turn a minor's `NEWS.md` into notes, highlights and compatibility entries.
pub fn parse_notes(markdown: &str, minor: &str) -> ParsedNotes {
    let sections = split_sections(markdown);
    let mut highlights = Vec::new();
    for section in sections.iter().filter(|s| is_language(&s.title)) {
        for bullet in bullets(section) {
            let text = plain(bullet);
            if text.is_empty() {
                continue;
            }
            highlights.push(truncate(text, HIGHLIGHT_CHARS));
            if highlights.len() >= MAX_HIGHLIGHTS {
                break;
            }
        }
        if highlights.len() >= MAX_HIGHLIGHTS {
            break;
        }
    }

    let mut compatibility = Vec::new();
    for section in sections.iter().filter(|s| is_compatibility(&s.title)) {
        for bullet in bullets(section) {
            let note = plain(bullet);
            if note.is_empty() {
                continue;
            }
            compatibility.push(Compatibility {
                version: minor.to_string(),
                note: truncate(note, COMPAT_CHARS),
            });
        }
    }

    ParsedNotes {
        notes: markdown.trim().to_string(),
        highlights,
        compatibility,
    }
}

/// Top-level `* ` or `- ` bullets of a section.
fn bullets(section: &Section) -> impl Iterator<Item = &str> {
    section
        .lines
        .iter()
        .filter_map(|line| line.strip_prefix("* ").or_else(|| line.strip_prefix("- ")))
}

fn is_language(title: &str) -> bool {
    title.eq_ignore_ascii_case("Language changes")
}

fn is_compatibility(title: &str) -> bool {
    title.eq_ignore_ascii_case("Compatibility issues")
        || title.eq_ignore_ascii_case("Stdlib compatibility issues")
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
        return Err("ruby releases: parsed no release rows".to_string());
    }
    Ok(releases)
}

fn cache_dir(opts: &Options) -> Option<PathBuf> {
    opts.cache_dir
        .clone()
        .or_else(|| crate::cache::default_dir().map(|dir| dir.join("upgrade-notes")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASES: &str = r#"<table>
<tr>
<td>Ruby 4.0.10</td>
<td>2026-11-18</td>
<td><a href="https://cache.ruby-lang.org/pub/ruby/4.0/ruby-4.0.10.tar.gz">download</a></td>
<td><a href="/en/news/2026/11/18/ruby-4-0-10-released/">more...</a></td>
</tr>
<tr>
<td>Ruby 3.4.13</td>
<td>2026-11-18</td>
<td><a href="https://cache.ruby-lang.org/pub/ruby/3.4/ruby-3.4.13.tar.gz">download</a></td>
<td><a href="/en/news/2026/11/18/ruby-3-4-13-released/">more...</a></td>
</tr>
<tr>
<td>Ruby 4.1.0-preview1</td>
<td>2026-10-23</td>
<td><a href="https://cache.ruby-lang.org/pub/ruby/4.1/ruby-4.1.0-preview1.tar.gz">download</a></td>
<td><a href="/en/news/2026/10/23/ruby-4-1-0-preview1-released/">more...</a></td>
</tr>
<tr>
<td>Ruby 3.3.14</td>
<td>2026-11-18</td>
<td><a href="https://cache.ruby-lang.org/pub/ruby/3.3/ruby-3.3.14.tar.gz">download</a></td>
<td><a href="/en/news/2026/11/18/ruby-3-3-14-released/">more...</a></td>
</tr>
</table>"#;

    const NEWS: &str = r#"# NEWS for Ruby 3.4.0

This document is a list of user-visible feature changes.

## Language changes

* `it` is added to reference a block parameter.
* String literals now emit a deprecation warning when mutated.

## Core classes updates

* Some internal change.

## Compatibility issues

* `String#+` no longer mutates a frozen string.
* `Enumerator#next` returns a value.
"#;

    #[test]
    fn releases_skip_previews_and_keep_dates() {
        let releases = parse_releases(RELEASES);
        let versions: Vec<&str> = releases.iter().map(|r| r.version.as_str()).collect();
        assert_eq!(versions, vec!["4.0.10", "3.4.13", "3.3.14"]);
        assert!(!versions.contains(&"4.1.0-preview1"));
        let latest = releases.iter().find(|r| r.version == "3.4.13").unwrap();
        assert_eq!(latest.minor, "3.4");
        assert_eq!(latest.date.as_deref(), Some("2026-11-18"));
    }

    #[test]
    fn latest_patch_wins_per_minor() {
        let html =
            "<td>Ruby 3.4.1</td>\n<td>2025-01-01</td>\n<td>Ruby 3.4.13</td>\n<td>2026-11-18</td>";
        let latest = latest_per_minor(parse_releases(html));
        assert_eq!(latest.len(), 1);
        assert_eq!(latest[0].version, "3.4.13");
    }

    #[test]
    fn stable_is_the_highest_minor() {
        let releases = latest_per_minor(parse_releases(RELEASES));
        let stable = releases
            .iter()
            .max_by_key(|r| version_key(&r.minor))
            .map(|r| r.minor.clone());
        assert_eq!(stable.as_deref(), Some("4.0"));
    }

    #[test]
    fn minors_are_selected_exclusively_from() {
        let releases = latest_per_minor(parse_releases(RELEASES));
        let chosen = select_minors(&releases, "3.3", "4.0").unwrap();
        assert_eq!(chosen, vec!["3.4", "4.0"]);
    }

    #[test]
    fn minors_normalise() {
        assert_eq!(resolve_minor("ruby-3.4.1").unwrap(), "3.4");
        assert_eq!(resolve_minor("v3.3").unwrap(), "3.3");
        assert_eq!(resolve_minor("4").unwrap(), "4.0");
        assert!(resolve_minor("nope").is_err());
    }

    #[test]
    fn notes_split_into_highlights_and_compatibility() {
        let parsed = parse_notes(NEWS, "3.4");
        assert_eq!(parsed.highlights.len(), 2);
        assert!(parsed.highlights[0].contains("block parameter"));
        assert_eq!(parsed.compatibility.len(), 2);
        assert_eq!(parsed.compatibility[0].version, "3.4");
        assert!(parsed.compatibility[0].note.contains("frozen string"));
        assert!(parsed.notes.contains("Language changes"));
    }

    #[test]
    fn news_url_points_at_the_maintenance_branch() {
        assert_eq!(
            news_url("4.0"),
            "https://raw.githubusercontent.com/ruby/ruby/ruby_4_0/NEWS.md"
        );
    }
}
