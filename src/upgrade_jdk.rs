//! OpenJDK adapter: jdk.java.net archive + OpenJDK project pages → [`Spec`].
//!
//! Versions are *feature releases* (`21`, `25`). The list of released majors
//! comes from the reference-implementation links on `jdk.java.net/archive/`;
//! each major's page at `openjdk.org/projects/jdk/<major>/` carries the JEP
//! table and the GA date.
//!
//! - notes: the JEP list of the release;
//! - highlights: the first JEPs of the release;
//! - compatibility: JEPs whose title removes or deprecates something — JDK
//!   release pages mark those explicitly, so the filter is visible, not guessed;
//! - availability: empty — JEPs are not per-API availability records.
//!
//! Pages are cached on disk, so `--offline` rebuilds without the network.

use crate::html::decode_entities;
use crate::upgrade::{
    Availability, Channel, Compatibility, Kind, Release, SCHEMA_VERSION, Source, Spec, now_iso8601,
    truncate,
};
use std::path::PathBuf;

/// Reference-implementation links for every released JDK.
pub const ARCHIVE_URL: &str = "https://jdk.java.net/archive/";

/// The project page with the JEP table and the release schedule.
pub fn project_url(major: &str) -> String {
    format!("https://openjdk.org/projects/jdk/{major}/")
}

/// Oldest major with a uniform project page; JDK 8–10 predate this layout.
pub const MIN_MAJOR: u64 = 11;

/// Refuse to build a package from an unreasonable range.
const MAX_MAJORS: usize = 12;

/// Longest highlight kept, in characters.
const HIGHLIGHT_CHARS: usize = 160;

/// How many highlights a release may contribute.
const HIGHLIGHTS_PER_RELEASE: usize = 4;

/// Adapter options, filled from the CLI.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Major that is *not* included (the project's current JDK).
    pub from: Option<String>,
    /// Last included major; `None` or `latest` means the current stable.
    pub to: Option<String>,
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub refresh: bool,
    pub quiet: bool,
}

/// One JEP listed on a release page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jep {
    pub number: u32,
    pub title: String,
}

impl Jep {
    /// `JEP 470: PEM Encodings of Cryptographic Objects (Preview)`
    pub fn label(&self) -> String {
        format!("JEP {}: {}", self.number, self.title)
    }
}

/// What one project page contributes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedRelease {
    pub date: Option<String>,
    pub jeps: Vec<Jep>,
}

/// The current stable major.
pub fn current_stable(opts: &Options) -> Result<String, String> {
    let majors = fetch_majors(opts)?;
    majors
        .last()
        .cloned()
        .ok_or_else(|| "jdk.java.net archive lists no released JDK".to_string())
}

/// Build the neutral spec for the requested JDK range.
pub fn build(opts: &Options) -> Result<Spec, String> {
    let from = resolve_major(
        opts.from
            .as_deref()
            .ok_or("--from is required (the JDK being left, e.g. 21)")?,
    )?;
    let majors = fetch_majors(opts)?;
    let stable = majors
        .last()
        .cloned()
        .ok_or_else(|| "jdk.java.net archive lists no released JDK".to_string())?;
    let to = match opts.to.as_deref() {
        None | Some("latest") => stable.clone(),
        Some(version) => resolve_major(version)?,
    };
    if !opts.quiet && parse_major(&stable)? > parse_major(&to)? {
        eprintln!("note: stable {stable} is newer than --to {to}; the package stops at {to}");
    }

    let chosen = select_majors(&majors, &from, &to)?;
    let mut entries = Vec::with_capacity(chosen.len());
    let mut compatibility = Vec::new();
    for major in &chosen {
        let parsed = parse_release(&crate::upgrade::fetch(
            &project_url(major),
            cache_dir(opts).as_deref(),
            opts.offline,
            opts.refresh,
            opts.quiet,
        )?);

        let highlights = parsed
            .jeps
            .iter()
            .take(HIGHLIGHTS_PER_RELEASE)
            .map(|jep| truncate(jep.label(), HIGHLIGHT_CHARS))
            .collect();

        compatibility.extend(
            parsed
                .jeps
                .iter()
                .filter(|jep| is_breaking(&jep.title))
                .map(|jep| Compatibility {
                    version: major.clone(),
                    note: jep.label(),
                }),
        );

        entries.push(Release {
            version: major.clone(),
            notes: render_notes(&parsed),
            date: parsed.date.clone(),
            channel: Channel::Stable,
            highlights,
        });
    }

    Ok(Spec {
        schema: SCHEMA_VERSION,
        ecosystem: "java".to_string(),
        name: "openjdk".to_string(),
        kind: Kind::Language,
        from,
        to,
        latest: Some(stable),
        generated_at: Some(now_iso8601()),
        sources: vec![Source {
            label: "jdk.java.net archive".to_string(),
            url: ARCHIVE_URL.to_string(),
        }],
        releases: entries,
        availability: Vec::<Availability>::new(),
        compatibility,
    })
}

/// Released majors, ascending, from the archive page's reference links.
pub fn parse_majors(page: &str) -> Vec<String> {
    let mut majors: Vec<u64> = Vec::new();
    let mut rest = page;
    while let Some(position) = rest.find("java-se-ri/") {
        let tail = &rest[position + "java-se-ri/".len()..];
        let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(major) = digits.parse::<u64>()
            && major >= MIN_MAJOR
        {
            majors.push(major);
        }
        rest = tail;
    }
    majors.sort_unstable();
    majors.dedup();
    majors.into_iter().map(|major| major.to_string()).collect()
}

/// Parse one `openjdk.org/projects/jdk/<major>/` page.
pub fn parse_release(page: &str) -> ParsedRelease {
    ParsedRelease {
        date: ga_date(page),
        jeps: parse_jeps(features_block(page)),
    }
}

/// The `<h2 id="Features">` block, or the whole page when absent.
fn features_block(page: &str) -> &str {
    let start = page
        .find("id=\"Features\"")
        .or_else(|| page.find("id=Features"))
        .map(|position| {
            page[position..]
                .find('>')
                .map_or(position, |offset| position + offset)
        });
    let Some(start) = start else {
        return page;
    };
    let rest = &page[start..];
    let end = rest
        .find("id=\"Schedule\"")
        .or_else(|| rest.find("id=Schedule"))
        .unwrap_or(rest.len());
    &rest[..end]
}

/// JEP rows appear as `<td>470:</td><td>…</td>` or as `181: <a …>Title</a><br />`.
fn parse_jeps(block: &str) -> Vec<Jep> {
    let mut jeps: Vec<Jep> = Vec::new();
    let mut search_from = 0;
    while let Some(relative) = block[search_from..].find(':') {
        let colon = search_from + relative;
        search_from = colon + 1;

        // The number sits immediately before the colon.
        let digits_start = block[..colon]
            .rfind(|character: char| !character.is_ascii_digit())
            .map_or(0, |position| position + 1);
        // Only accept a number that sits alone at a cell/line boundary in the
        // HTML (right after a `>` or at the block start), so a caption such as
        // `JDK 23:` or a version `1.2:` is not misread as a JEP.
        let boundary_ok = block[..digits_start]
            .chars()
            .rev()
            .find(|character| !character.is_whitespace())
            .is_none_or(|character| character == '>');
        if !boundary_ok {
            continue;
        }
        let digits = &block[digits_start..colon];
        if digits.is_empty() || digits.len() > 4 {
            continue;
        }
        let Ok(number) = digits.parse::<u32>() else {
            continue;
        };

        // In the table layout the number's cell closes before the title cell.
        let after = &block[colon + 1..];
        let after = after.strip_prefix("</td>").unwrap_or(after);
        let end = after
            .find("</td>")
            .into_iter()
            .chain(after.find("<br"))
            .chain(after.find("</tr>"))
            .min()
            .unwrap_or(after.len());
        let title = strip_tags(&after[..end]);
        if title.is_empty() || title.len() > 200 {
            continue;
        }
        if !jeps.iter().any(|jep| jep.number == number) {
            jeps.push(Jep { number, title });
        }
    }
    jeps.sort_by_key(|jep| jep.number);
    jeps
}

/// Remove tags and decode entities; collapse whitespace.
fn strip_tags(fragment: &str) -> String {
    let mut out = String::with_capacity(fragment.len());
    let mut in_tag = false;
    for character in fragment.chars() {
        match character {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(character),
            _ => {}
        }
    }
    decode_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The "General Availability" row of the schedule (the text may wrap mid-word).
fn ga_date(page: &str) -> Option<String> {
    let position = page.find("General Availa")?;
    let text = &page[..position];
    let bytes = page.as_bytes();
    let mut best = None;
    let mut index = 0;
    while index + 10 <= text.len() {
        let candidate = &bytes[index..index + 10];
        if looks_like_date(candidate) {
            best = std::str::from_utf8(candidate)
                .ok()
                .map(|date| date.replace('/', "-"));
        }
        index += 1;
    }
    best
}

fn looks_like_date(bytes: &[u8]) -> bool {
    bytes.len() == 10
        && bytes[4] == b'/'
        && bytes[7] == b'/'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
}

/// `21` or `jdk-21.0.1` → `21`.
fn resolve_major(version: &str) -> Result<String, String> {
    let version = version.trim();
    let version = version
        .strip_prefix("jdk-")
        .or_else(|| version.strip_prefix("jdk"))
        .unwrap_or(version);
    let major = version.split(['.', '-']).next().unwrap_or_default();
    match major.parse::<u64>() {
        Ok(major) if major >= MIN_MAJOR => Ok(major.to_string()),
        _ => Err(format!(
            "expected a JDK major like 21 (>= {MIN_MAJOR}), got {version:?}"
        )),
    }
}

fn parse_major(major: &str) -> Result<u64, String> {
    major
        .parse()
        .map_err(|_| format!("not a JDK major: {major:?}"))
}

/// Majors in `(from, to]`, ascending.
fn select_majors(all: &[String], from: &str, to: &str) -> Result<Vec<String>, String> {
    let (from, to) = (parse_major(from)?, parse_major(to)?);
    let chosen: Vec<String> = all
        .iter()
        .filter_map(|major| parse_major(major).ok().map(|value| (value, major)))
        .filter(|(value, _)| *value > from && *value <= to)
        .map(|(_, major)| major.clone())
        .collect();
    if chosen.is_empty() {
        return Err(format!(
            "no JDK releases between {from} (exclusive) and {to} (inclusive)"
        ));
    }
    if chosen.len() > MAX_MAJORS {
        return Err(format!(
            "the range covers {} releases (max {MAX_MAJORS}); use a narrower --from/--to",
            chosen.len()
        ));
    }
    Ok(chosen)
}

/// Removal and deprecation JEPs are the ones that can break a build.
fn is_breaking(title: &str) -> bool {
    let title = title.to_ascii_lowercase();
    title.starts_with("remove") || title.contains(" remove ") || title.contains("deprecat")
}

fn render_notes(parsed: &ParsedRelease) -> String {
    if parsed.jeps.is_empty() {
        return String::new();
    }
    let mut out = String::from("### Features (JEPs)\n\n");
    for jep in &parsed.jeps {
        out.push_str("- ");
        out.push_str(&jep.label());
        out.push('\n');
    }
    out.trim_end().to_string()
}

fn cache_dir(opts: &Options) -> Option<PathBuf> {
    opts.cache_dir
        .clone()
        .or_else(|| crate::cache::default_dir().map(|dir| dir.join("upgrade-notes")))
}

fn fetch_majors(opts: &Options) -> Result<Vec<String>, String> {
    let page = crate::upgrade::fetch(
        ARCHIVE_URL,
        cache_dir(opts).as_deref(),
        opts.offline,
        opts.refresh,
        opts.quiet,
    )?;
    let majors = parse_majors(&page);
    if majors.is_empty() {
        return Err("jdk.java.net archive has no parseable releases".to_string());
    }
    Ok(majors)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARCHIVE: &str = include_str!("../tests/fixtures/jdk/archive.html");
    const JDK23: &str = include_str!("../tests/fixtures/jdk/23.html");
    const JDK24: &str = include_str!("../tests/fixtures/jdk/24.html");

    #[test]
    fn archive_yields_released_majors() {
        let majors = parse_majors(ARCHIVE);
        assert_eq!(majors, vec!["21", "22", "23", "24", "25", "26", "27"]);
        assert!(
            !majors.contains(&"28".to_string()),
            "EA is not in the archive"
        );
    }

    #[test]
    fn table_layout_yields_jeps_and_ga_date() {
        let parsed = parse_release(JDK23);
        assert_eq!(parsed.date.as_deref(), Some("2024-09-17"));
        assert!(parsed.jeps.iter().any(|jep| jep.number == 470));
        assert!(
            parsed
                .jeps
                .iter()
                .any(|jep| jep.title.starts_with("PEM Encodings")),
            "{:?}",
            parsed.jeps
        );
        assert!(!parsed.jeps.is_empty());
    }

    #[test]
    fn br_layout_yields_jeps_too() {
        let parsed = parse_release(JDK24);
        assert!(
            parsed.jeps.iter().any(|jep| jep.number == 181),
            "{:?}",
            parsed.jeps
        );
        assert!(
            parsed
                .jeps
                .iter()
                .any(|jep| jep.title.contains("Nest-Based Access Control")),
            "{:?}",
            parsed.jeps
        );
    }

    #[test]
    fn breaking_jeps_are_removals_and_deprecations() {
        assert!(is_breaking("Remove the 32-bit x86 Port"));
        assert!(is_breaking("Deprecate the Applet API for Removal"));
        assert!(!is_breaking(
            "Compact Source Files and Instance Main Methods"
        ));
    }

    #[test]
    fn majors_are_normalised_and_selected() {
        assert_eq!(resolve_major("21").unwrap(), "21");
        assert_eq!(resolve_major("jdk-21.0.1").unwrap(), "21");
        assert!(resolve_major("8").is_err(), "JDK 8 has no project page");
        let majors: Vec<String> = ["21", "22", "23", "24"]
            .iter()
            .map(|major| major.to_string())
            .collect();
        assert_eq!(
            select_majors(&majors, "21", "23").unwrap(),
            vec!["22", "23"]
        );
        assert!(select_majors(&majors, "23", "23").is_err());
    }

    #[test]
    fn jep_parser_ignores_non_jep_colons() {
        // A `JDK 23:` caption and a `1.2:` version must not be read as JEPs; a
        // number that sits alone in its table celll must be.
        let block = "<td>JDK 23:</td><td>1.2: note</td><td>470:</td><td><a>PEM</a></td>";
        let jeps = parse_jeps(block);
        assert!(jeps.iter().any(|jep| jep.number == 470), "{jeps:?}");
        assert!(!jeps.iter().any(|jep| jep.number == 23), "{jeps:?}");
        assert!(!jeps.iter().any(|jep| jep.number == 2), "{jeps:?}");
    }
}
