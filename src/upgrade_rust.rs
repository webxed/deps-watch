//! Rust adapter: `releases.rs` → neutral upgrade [`Spec`].
//!
//! Reads the release index (`https://releases.rs/`), enumerates every release
//! in the requested range and parses each release page:
//!
//! - the release date from the `Released on:` hint;
//! - notes per section (Language, Libraries, Cargo, Rustdoc, Compatibility …);
//! - newly stable API items → the availability index;
//! - compatibility notes → breakage warnings;
//! - short highlights from the sections that usually require code changes.
//!
//! Pages are cached on disk for 30 days (release notes never change), so
//! `--offline` rebuilds a package without touching the network.

use crate::html;
use crate::http::https_get;
use crate::upgrade::{
    Availability, Channel, Compatibility, Kind, Release, SCHEMA_VERSION, Source, Spec, sha256_hex,
    version_key,
};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The release index: it links every version and names stable/beta/nightly.
pub const INDEX_URL: &str = "https://releases.rs/";

/// Release notes never change, so a month-long cache is safe.
const TTL_SECS: u64 = 30 * 24 * 60 * 60;

/// Refuse to build a package from an unreasonable range.
const MAX_VERSIONS: usize = 60;

/// Sections that do not go into the notes: stabilized APIs are represented by
/// the availability index, and the others rarely require an application change.
const EXCLUDED: &[&str] = &[
    "stabilized apis",
    "compiler",
    "platform support",
    "internal changes",
];

/// Sections that produce actionable highlights, in priority order.
const PRIORITY: &[&str] = &["language", "libraries", "cargo", "rustdoc", "other"];

/// Longest highlight kept, in characters.
const HIGHLIGHT_CHARS: usize = 160;

/// How many highlights a release may contribute.
const HIGHLIGHTS_PER_RELEASE: usize = 4;

/// Adapter options, filled from the CLI.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// First version that is *not* included (the project's current pin).
    pub from: Option<String>,
    /// Last included version; `None` or `latest` means the current stable.
    pub to: Option<String>,
    /// Read the starting version from a `rust-version` field.
    pub cargo_toml: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub refresh: bool,
    pub quiet: bool,
}

/// The current stable Rust release, as `releases.rs` reports it.
pub fn current_stable(opts: &Options) -> Result<String, String> {
    let index = parse_index(&fetch(INDEX_URL, opts)?);
    index
        .stable
        .ok_or_else(|| "releases.rs index does not name a stable version".to_string())
}

/// Build the neutral spec for the requested Rust range.
pub fn build(opts: &Options) -> Result<Spec, String> {
    let index = parse_index(&fetch(INDEX_URL, opts)?);
    let stable = index
        .stable
        .clone()
        .ok_or("releases.rs index does not name a stable version")?;
    let from = resolve_from(opts)?;
    let to = match opts.to.as_deref() {
        None | Some("latest") => stable.clone(),
        Some(version) => normalize(version),
    };
    let versions = select_versions(&index.versions, &from, &to)?;
    if !opts.quiet && version_key(&stable) > version_key(&to) {
        eprintln!("note: stable {stable} is newer than --to {to}; the package stops at {to}");
    }

    let mut releases = Vec::with_capacity(versions.len());
    let mut availability = Vec::new();
    let mut compatibility = Vec::new();
    for version in &versions {
        let url = format!("https://releases.rs/docs/{version}/");
        let parsed = parse_release(&fetch(&url, opts)?, version);
        availability.extend(parsed.availability);
        compatibility.extend(parsed.compatibility);
        releases.push(Release {
            version: version.clone(),
            date: parsed.date,
            channel: index.channel_of(version),
            notes: parsed.notes,
            highlights: parsed.highlights,
        });
    }

    Ok(Spec {
        schema: SCHEMA_VERSION,
        ecosystem: "rust".to_string(),
        name: "rust".to_string(),
        kind: Kind::Language,
        from,
        to,
        latest: Some(stable),
        generated_at: Some(now_iso8601()),
        sources: vec![Source {
            label: "releases.rs".to_string(),
            url: INDEX_URL.to_string(),
        }],
        releases,
        availability,
        compatibility,
    })
}

/// Where one fetched page is cached; also used by tests to seed `--offline`.
pub fn cache_file(dir: &Path, url: &str) -> PathBuf {
    dir.join(format!("{}.html", sha256_hex(url.as_bytes())))
}

/// The parsed release index.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Index {
    pub versions: Vec<String>,
    pub stable: Option<String>,
    pub beta: Option<String>,
    pub nightly: Option<String>,
}

impl Index {
    fn channel_of(&self, version: &str) -> Channel {
        if self.beta.as_deref() == Some(version) {
            Channel::Beta
        } else if self.nightly.as_deref() == Some(version) {
            Channel::Nightly
        } else {
            Channel::Stable
        }
    }
}

/// Parse the index page: every `/docs/<version>` link plus the three legends.
pub fn parse_index(html: &str) -> Index {
    let mut versions = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("/docs/") {
        let tail = &rest[pos + "/docs/".len()..];
        let end = tail.find(version_char_end).unwrap_or(tail.len());
        let candidate = &tail[..end];
        if candidate.starts_with(|c: char| c.is_ascii_digit()) {
            versions.push(candidate.to_string());
        }
        rest = &tail[end..];
    }
    versions.sort_by_key(|version| version_key(version));
    versions.dedup();
    Index {
        versions,
        stable: legend(html, "Stable:"),
        beta: legend(html, "Beta:"),
        nightly: legend(html, "Nightly:"),
    }
}

fn version_char_end(c: char) -> bool {
    !(c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '+')
}

/// Read `Label: <version>` from the index page.
fn legend(html: &str, label: &str) -> Option<String> {
    let tail = &html[html.find(label)? + label.len()..];
    let start = tail.find(|c: char| c.is_ascii_digit())?;
    let rest = &tail[start..];
    let end = rest.find(version_char_end).unwrap_or(rest.len());
    Some(rest[..end].to_string())
}

/// What one release page contributes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedRelease {
    pub date: Option<String>,
    pub notes: String,
    pub highlights: Vec<String>,
    pub availability: Vec<Availability>,
    pub compatibility: Vec<Compatibility>,
}

/// Parse one `releases.rs/docs/<version>/` page.
pub fn parse_release(page: &str, version: &str) -> ParsedRelease {
    let markdown = html::to_markdown(page);
    let body = markdown
        .lines()
        .skip_while(|line| line.trim() != format!("# {version}"))
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n");
    let body = if body.trim().is_empty() {
        markdown.clone()
    } else {
        body
    };
    let sections = split_sections(&body);

    let mut notes = String::new();
    for section in &sections {
        let title = section.title.to_ascii_lowercase();
        if EXCLUDED.contains(&title.as_str()) || section.lines.is_empty() {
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

    let mut highlights = Vec::new();
    for wanted in PRIORITY {
        let Some(section) = sections
            .iter()
            .find(|section| section.title.eq_ignore_ascii_case(wanted))
        else {
            continue;
        };
        for item in bullets(section) {
            if highlights.len() == HIGHLIGHTS_PER_RELEASE {
                break;
            }
            let text = truncate(strip_links(item), HIGHLIGHT_CHARS);
            if !text.is_empty() {
                highlights.push(text);
            }
        }
        if highlights.len() == HIGHLIGHTS_PER_RELEASE {
            break;
        }
    }

    let availability = section_items(&sections, "Stabilized APIs")
        .into_iter()
        .filter_map(|item| {
            let item = plain(item);
            (!item.is_empty()).then(|| Availability {
                item,
                since: version.to_string(),
                note: None,
            })
        })
        .collect();
    let compatibility = section_items(&sections, "Compatibility Notes")
        .into_iter()
        .filter_map(|item| {
            let note = plain(item);
            (!note.is_empty()).then(|| Compatibility {
                version: version.to_string(),
                note,
            })
        })
        .collect();

    ParsedRelease {
        date: date_of(page, "Released on:").map(|raw| iso_date(&raw)),
        notes: notes.trim_end().to_string(),
        highlights,
        availability,
        compatibility,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Section {
    title: String,
    lines: Vec<String>,
}

fn split_sections(markdown: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();
    let mut current: Option<Section> = None;
    for line in markdown.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            if let Some(section) = current.take() {
                sections.push(section);
            }
            current = Some(Section {
                title: title.trim().to_string(),
                lines: Vec::new(),
            });
        } else if line.trim().is_empty() {
            continue;
        } else if let Some(section) = current.as_mut() {
            section.lines.push(line.to_string());
        } else {
            current = Some(Section {
                title: "(intro)".to_string(),
                lines: vec![line.to_string()],
            });
        }
    }
    if let Some(section) = current {
        sections.push(section);
    }
    sections
}

fn bullets(section: &Section) -> impl Iterator<Item = &str> {
    section
        .lines
        .iter()
        .filter_map(|line| line.strip_prefix("- "))
}

fn section_items<'a>(sections: &'a [Section], title: &str) -> Vec<&'a str> {
    sections
        .iter()
        .filter(|section| section.title.eq_ignore_ascii_case(title))
        .flat_map(bullets)
        .collect()
}

/// Pick the versions in `(from, to]`, ascending.
fn select_versions(all: &[String], from: &str, to: &str) -> Result<Vec<String>, String> {
    let from = normalize(from);
    let to = normalize(to);
    let (from_key, to_key) = (version_key(&from), version_key(&to));
    let mut chosen: Vec<String> = all
        .iter()
        .filter(|version| {
            let key = version_key(version);
            key > from_key && key <= to_key
        })
        .cloned()
        .collect();
    chosen.sort_by_key(|version| version_key(version));
    chosen.dedup();
    if chosen.is_empty() {
        return Err(format!(
            "no releases between {from} (exclusive) and {to} (inclusive)"
        ));
    }
    if chosen.len() > MAX_VERSIONS {
        return Err(format!(
            "the range covers {} releases (max {MAX_VERSIONS}); use a narrower --from/--to",
            chosen.len()
        ));
    }
    Ok(chosen)
}

fn resolve_from(opts: &Options) -> Result<String, String> {
    if let Some(from) = &opts.from {
        return Ok(normalize(from));
    }
    let Some(path) = &opts.cargo_toml else {
        return Err("--from is required (or --cargo-toml to read rust-version)".to_string());
    };
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let value = text
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("rust-version"))
        .and_then(|rest| rest.trim_start().strip_prefix('='))
        .map(|value| {
            value
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string()
        })
        .ok_or_else(|| format!("{}: no rust-version field", path.display()))?;
    Ok(normalize(&value))
}

/// `1.99` → `1.99.0`, `v1.99.0` → `1.99.0`.
fn normalize(version: &str) -> String {
    let version = version.trim().trim_start_matches(['v', 'V']);
    if version.matches('.').count() == 1 && version.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        format!("{version}.0")
    } else {
        version.to_string()
    }
}

/// Read `<label> <em>value</em>` from the raw page.
fn date_of(page: &str, label: &str) -> Option<String> {
    let tail = &page[page.find(label)?..];
    let start = tail.find("<em>")? + "<em>".len();
    let rest = &tail[start..];
    let end = rest.find("</em>")?;
    Some(rest[..end].trim().to_string())
}

/// `12 November, 2026` → `2026-11-12`; anything else is kept verbatim.
fn iso_date(raw: &str) -> String {
    let mut day = None;
    let mut month = None;
    let mut year = None;
    for token in raw.replace(',', " ").split_whitespace() {
        if let Ok(number) = token.parse::<u32>() {
            if (1900..=2200).contains(&number) {
                year = Some(number);
            } else {
                day = Some(number);
            }
        } else if let Some(number) = month_number(token) {
            month = Some(number);
        }
    }
    match (year, month, day) {
        (Some(year), Some(month), Some(day)) => format!("{year:04}-{month:02}-{day:02}"),
        _ => raw.to_string(),
    }
}

fn month_number(token: &str) -> Option<u32> {
    let prefix: String = token.to_ascii_lowercase().chars().take(3).collect();
    let month = match prefix.as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return None,
    };
    Some(month)
}

/// `[text](url)` → `text`, leaving Rust syntax such as `&[T]` alone.
fn strip_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let tail = &rest[open..];
        let Some(close) = tail.find("](") else {
            out.push('[');
            rest = &tail[1..];
            continue;
        };
        let Some(end) = tail[close..].find(')') else {
            out.push('[');
            rest = &tail[1..];
            continue;
        };
        out.push_str(&tail[1..close]);
        rest = &tail[close + end + 1..];
    }
    out.push_str(rest);
    out
}

/// Plain single-line text for tables: no links, no code ticks.
fn plain(text: &str) -> String {
    strip_links(text)
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn truncate(text: String, limit: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= limit {
        return text;
    }
    let mut out: String = text.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Fetch `url`, honouring the cache, `--refresh` and `--offline`.
fn fetch(url: &str, opts: &Options) -> Result<String, String> {
    let dir = opts
        .cache_dir
        .clone()
        .or_else(|| crate::cache::default_dir().map(|dir| dir.join("upgrade-notes")));
    let Some(dir) = dir else {
        if opts.offline {
            return Err(format!(
                "offline: {url} cannot be cached without a cache directory"
            ));
        }
        return fetch_http(url, opts);
    };
    let path = cache_file(&dir, url);
    if !opts.refresh
        && let Ok(metadata) = std::fs::metadata(&path)
        && is_fresh(&metadata)
    {
        return std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()));
    }
    if opts.offline {
        return std::fs::read_to_string(&path)
            .map_err(|_| format!("offline: {url} is not cached (expected {})", path.display()));
    }
    let body = fetch_http(url, opts)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::write(&path, &body).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(body)
}

fn is_fresh(metadata: &std::fs::Metadata) -> bool {
    metadata
        .modified()
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age.as_secs() < TTL_SECS)
}

fn fetch_http(url: &str, opts: &Options) -> Result<String, String> {
    if !opts.quiet {
        eprintln!("fetching {url}");
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| format!("unsupported URL: {url}"))?;
    let (host, path) = match rest.split_once('/') {
        Some((host, path)) => (host, format!("/{path}")),
        None => (rest, "/".to_string()),
    };
    https_get(host, &path)
}

/// ISO 8601 UTC timestamp, for `Spec::generated_at`.
fn now_iso8601() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Days since the Unix epoch → civil date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = include_str!("../tests/fixtures/releases-rs/index.html");
    const REL_100: &str = include_str!("../tests/fixtures/releases-rs/1.100.0.html");
    const REL_99: &str = include_str!("../tests/fixtures/releases-rs/1.99.0.html");

    #[test]
    fn index_lists_versions_and_the_legends() {
        let index = parse_index(INDEX);
        assert_eq!(index.stable.as_deref(), Some("1.100.1"));
        assert_eq!(index.beta.as_deref(), Some("1.101.0"));
        assert_eq!(index.nightly.as_deref(), Some("1.102.0"));
        assert!(index.versions.contains(&"1.99.0".to_string()));
        assert!(index.versions.contains(&"1.100.0".to_string()));
        assert_eq!(index.channel_of("1.100.1"), Channel::Stable);
        assert_eq!(index.channel_of("1.101.0"), Channel::Beta);
    }

    #[test]
    fn release_page_yields_date_notes_and_breakage() {
        let parsed = parse_release(REL_100, "1.100.0");
        assert_eq!(parsed.date.as_deref(), Some("2026-11-12"));
        assert!(parsed.notes.contains("## Language"), "{}", parsed.notes);
        assert!(parsed.notes.contains("Libraries"), "{}", parsed.notes);
        assert!(!parsed.notes.contains("## Stabilized APIs"), "excluded");
        assert!(!parsed.highlights.is_empty(), "highlights expected");
        assert!(
            parsed
                .availability
                .iter()
                .any(|item| item.item.contains("Allocator")),
            "{:?}",
            parsed.availability
        );
        assert!(
            parsed
                .compatibility
                .iter()
                .any(|note| note.note.contains("capture")),
            "{:?}",
            parsed.compatibility
        );
        assert!(parsed.availability.iter().all(|i| i.since == "1.100.0"));
    }

    #[test]
    fn older_release_parses_too() {
        let parsed = parse_release(REL_99, "1.99.0");
        assert_eq!(parsed.date.as_deref(), Some("2026-10-01"));
        assert!(!parsed.notes.is_empty());
    }

    #[test]
    fn selection_is_exclusive_from_inclusive_to() {
        let all: Vec<String> = vec![
            "1.98.0".to_string(),
            "1.99.0".to_string(),
            "1.100.0".to_string(),
            "1.100.1".to_string(),
            "1.101.0".to_string(),
        ];
        let chosen = select_versions(&all, "1.99", "1.100.0").unwrap();
        assert_eq!(chosen, vec!["1.100.0".to_string()]);

        let chosen = select_versions(&all, "1.99.0", "1.100.1").unwrap();
        assert_eq!(chosen, vec!["1.100.0", "1.100.1"]);

        assert!(select_versions(&all, "1.100.1", "1.100.1").is_err());
    }

    #[test]
    fn dates_and_versions_are_normalised() {
        assert_eq!(iso_date("12 November, 2026"), "2026-11-12");
        assert_eq!(iso_date("1 May 2024"), "2024-05-01");
        assert_eq!(iso_date("soon"), "soon");
        assert_eq!(normalize("1.99"), "1.99.0");
        assert_eq!(normalize("v1.99.0"), "1.99.0");
        assert_eq!(normalize("1.100.0-beta.1"), "1.100.0-beta.1");
    }

    #[test]
    fn epoch_maps_to_1970() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_000), (2022, 1, 8));
    }

    #[test]
    fn links_are_stripped_but_rust_syntax_survives() {
        assert_eq!(
            strip_links("[Stabilize `extern \"custom\"`](https://github.com/x)"),
            "Stabilize `extern \"custom\"`"
        );
        assert_eq!(strip_links("impl PartialEq<&[T]>"), "impl PartialEq<&[T]>");
        assert_eq!(plain("`std::alloc::Allocator`"), "std::alloc::Allocator");
    }

    #[test]
    fn missing_from_needs_cargo_toml() {
        let err = resolve_from(&Options::default()).unwrap_err();
        assert!(err.contains("--from"), "{err}");
    }
}
