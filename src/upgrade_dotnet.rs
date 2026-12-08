//! .NET adapter: the dotnet release-metadata index → neutral [`Spec`].
//!
//! .NET is upgraded by *channel* (major.minor, e.g. `8.0` → `10.0`), so each
//! covered channel becomes one [`Release`] whose version is the channel (e.g.
//! `10.0`). Everything comes from a single structured JSON document — the
//! `releases-index.json` published by the .NET team — so nothing is scraped:
//!
//! - date: the channel's `latest-release-date`;
//! - channel: always stable, since only released channels are listed;
//! - notes: synthesized from `release-type`, `support-phase`, `eol-date` and the
//!   latest SDK/runtime, because the release metadata carries no changelog text
//!   (only per-patch release-notes links);
//! - highlights: the target framework, the latest SDK and the support window;
//! - availability/compatibility: empty — .NET's breaking changes are not
//!   machine-readable here, so claiming any would be guessing.
//!
//! The index is cached on disk, so `--offline` rebuilds without the network.

use crate::upgrade::{
    Availability, Channel, Compatibility, Kind, Release, SCHEMA_VERSION, Source, Spec, now_iso8601,
    version_key,
};
use std::path::PathBuf;

/// One JSON document listing every supported and EOL .NET channel.
pub const INDEX_URL: &str =
    "https://dotnetcli.blob.core.windows.net/dotnet/release-metadata/releases-index.json";

/// Refuse to build a package from an unreasonable range.
const MAX_CHANNELS: usize = 12;

/// Adapter options, filled from the CLI.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Channel that is *not* included (e.g. `8.0`).
    pub from: Option<String>,
    /// Last included channel; `None` or `latest` means the current stable.
    pub to: Option<String>,
    pub cache_dir: Option<PathBuf>,
    pub offline: bool,
    pub refresh: bool,
    pub quiet: bool,
}

/// One channel parsed from the index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelEntry {
    /// `10.0`
    pub version: String,
    /// `10.0.15` — the channel's latest servicing release.
    pub latest_release: String,
    pub date: Option<String>,
    pub latest_sdk: Option<String>,
    pub latest_runtime: Option<String>,
    /// `lts` or `sts`.
    pub release_type: Option<String>,
    /// `active`, `eol` or `preview`.
    pub support_phase: Option<String>,
    pub eol_date: Option<String>,
    /// Whether the latest servicing release carried security fixes.
    pub security: bool,
}

/// The current stable channel — the highest one still in active support,
/// e.g. `10.0`.
pub fn current_stable(opts: &Options) -> Result<String, String> {
    let channels = fetch_index(opts)?;
    current_stable_from(&channels)
}

/// Build the neutral spec for the requested .NET channel range.
pub fn build(opts: &Options) -> Result<Spec, String> {
    let from = resolve_channel(
        opts.from
            .as_deref()
            .ok_or("--from is required (the .NET channel being left, e.g. 8.0)")?,
    )?;
    let channels = fetch_index(opts)?;
    let stable = current_stable_from(&channels)?;
    let to = match opts.to.as_deref() {
        None | Some("latest") => stable.clone(),
        Some(version) => resolve_channel(version)?,
    };
    if !opts.quiet && version_key(&stable) > version_key(&to) {
        eprintln!("note: stable {stable} is newer than --to {to}; the package stops at {to}");
    }

    let selected = select_channels(&channels, &from, &to)?;
    let mut entries = Vec::with_capacity(selected.len());
    for channel in &selected {
        entries.push(Release {
            version: channel.version.clone(),
            date: channel.date.clone(),
            channel: Channel::Stable,
            notes: render_notes(channel),
            highlights: highlights(channel),
        });
    }

    Ok(Spec {
        schema: SCHEMA_VERSION,
        ecosystem: "dotnet".to_string(),
        name: "dotnet".to_string(),
        kind: Kind::Runtime,
        from,
        to,
        latest: Some(stable),
        generated_at: Some(now_iso8601()),
        sources: vec![Source {
            label: ".NET release metadata".to_string(),
            url: INDEX_URL.to_string(),
        }],
        releases: entries,
        availability: Vec::<Availability>::new(),
        compatibility: Vec::<Compatibility>::new(),
    })
}

/// Parse `releases-index.json`.
pub fn parse_index(json: &str) -> Result<Vec<ChannelEntry>, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("dotnet releases-index: {e}"))?;
    let entries = value
        .get("releases-index")
        .and_then(|value| value.as_array())
        .ok_or_else(|| "dotnet releases-index: expected a `releases-index` array".to_string())?;
    let mut channels = Vec::new();
    for entry in entries {
        let Some(version) = entry.get("channel-version").and_then(|v| v.as_str()) else {
            continue;
        };
        channels.push(ChannelEntry {
            version: version.to_string(),
            latest_release: text(entry, "latest-release").unwrap_or_default(),
            date: text(entry, "latest-release-date"),
            latest_sdk: text(entry, "latest-sdk"),
            latest_runtime: text(entry, "latest-runtime"),
            release_type: text(entry, "release-type"),
            support_phase: text(entry, "support-phase"),
            eol_date: text(entry, "eol-date"),
            security: entry
                .get("security")
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
        });
    }
    if channels.is_empty() {
        return Err("dotnet releases-index lists no channels".to_string());
    }
    Ok(channels)
}

fn text(entry: &serde_json::Value, key: &str) -> Option<String> {
    entry
        .get(key)
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

/// Highest channel still in active support.
fn current_stable_from(channels: &[ChannelEntry]) -> Result<String, String> {
    channels
        .iter()
        .filter(|channel| {
            channel
                .support_phase
                .as_deref()
                .is_some_and(|phase| phase.eq_ignore_ascii_case("active"))
        })
        .max_by_key(|channel| version_key(&channel.version))
        .map(|channel| channel.version.clone())
        .ok_or_else(|| "the .NET index lists no channel in active support".to_string())
}

/// `net10.0`, `.NET 8`, `10.0.15`, `9` → `10.0`, `8.0`, `10.0`, `9.0`.
fn resolve_channel(version: &str) -> Result<String, String> {
    let lower = version.trim().to_ascii_lowercase();
    let bare = lower.trim_start_matches('v');
    let bare = bare
        .strip_prefix(".net")
        .or_else(|| bare.strip_prefix("net"))
        .unwrap_or(bare)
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
        return Err(format!(
            "expected a .NET channel like 8.0 or 10, got {version:?}"
        ));
    }
    let minor = if minor.is_empty() {
        "0"
    } else {
        minor.as_str()
    };
    Ok(format!("{major}.{minor}"))
}

/// Channels in `(from, to]`, ascending.
fn select_channels(
    channels: &[ChannelEntry],
    from: &str,
    to: &str,
) -> Result<Vec<ChannelEntry>, String> {
    let (from_key, to_key) = (version_key(from), version_key(to));
    let mut all: Vec<&ChannelEntry> = channels.iter().collect();
    all.sort_by_key(|channel| version_key(&channel.version));
    all.dedup_by(|a, b| a.version == b.version);
    let chosen: Vec<ChannelEntry> = all
        .into_iter()
        .filter(|channel| {
            let key = version_key(&channel.version);
            key > from_key && key <= to_key
        })
        .cloned()
        .collect();
    if chosen.is_empty() {
        return Err(format!(
            "no .NET channels between {from} (exclusive) and {to} (inclusive)"
        ));
    }
    if chosen.len() > MAX_CHANNELS {
        return Err(format!(
            "the range covers {} channels (max {MAX_CHANNELS}); use a narrower --from/--to",
            chosen.len()
        ));
    }
    Ok(chosen)
}

/// Notes for one channel, as a bullet list (no heading, so it nests cleanly).
fn render_notes(channel: &ChannelEntry) -> String {
    let mut lines = Vec::new();
    if let Some(release_type) = &channel.release_type {
        lines.push(format!(
            "- **Release type:** {}",
            release_type.to_ascii_uppercase()
        ));
    }
    if let Some(phase) = &channel.support_phase {
        match &channel.eol_date {
            Some(eol) => lines.push(format!("- **Support:** {phase} (end of support {eol})")),
            None => lines.push(format!("- **Support:** {phase}")),
        }
    }
    if let Some(sdk) = &channel.latest_sdk {
        lines.push(format!("- **Latest SDK:** {sdk}"));
    }
    if let Some(runtime) = &channel.latest_runtime {
        lines.push(format!("- **Latest runtime:** {runtime}"));
    }
    lines.join("\n")
}

/// Actionable checklist items for one channel.
fn highlights(channel: &ChannelEntry) -> Vec<String> {
    let mut items = Vec::new();
    let kind = channel
        .release_type
        .as_deref()
        .map(|value| value.to_ascii_uppercase())
        .unwrap_or_default();
    if kind.is_empty() {
        items.push(format!("Target .NET {}", channel.version));
    } else {
        items.push(format!("Target .NET {} ({kind})", channel.version));
    }
    if let Some(sdk) = &channel.latest_sdk {
        items.push(format!("Update the SDK to {sdk}"));
    }
    if channel.security && !channel.latest_release.is_empty() {
        items.push(format!(
            "The latest servicing release {} includes security fixes",
            channel.latest_release
        ));
    }
    if channel
        .support_phase
        .as_deref()
        .is_some_and(|phase| phase.eq_ignore_ascii_case("eol"))
    {
        let msg = match &channel.eol_date {
            Some(eol) => format!(
                "Support for {} ended on {eol}; migrate before shipping",
                channel.version
            ),
            None => format!(
                "Support for {} has ended; migrate before shipping",
                channel.version
            ),
        };
        items.push(msg);
    }
    items
}

fn cache_dir(opts: &Options) -> Option<PathBuf> {
    opts.cache_dir
        .clone()
        .or_else(|| crate::cache::default_dir().map(|dir| dir.join("upgrade-notes")))
}

fn fetch_index(opts: &Options) -> Result<Vec<ChannelEntry>, String> {
    let json = crate::upgrade::fetch(
        INDEX_URL,
        cache_dir(opts).as_deref(),
        opts.offline,
        opts.refresh,
        opts.quiet,
    )?;
    parse_index(&json)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"{
      "releases-index": [
        {"channel-version": "11.0", "latest-release": "11.0.0", "latest-release-date": "2026-11-10",
         "latest-sdk": "11.0.100", "latest-runtime": "11.0.0", "support-phase": "active",
         "release-type": "sts", "eol-date": "2028-11-14", "security": true},
        {"channel-version": "10.0", "latest-release": "10.0.15", "latest-release-date": "2026-11-10",
         "latest-sdk": "10.0.404", "latest-runtime": "10.0.15", "support-phase": "active",
         "release-type": "lts", "eol-date": "2028-11-14", "security": true},
        {"channel-version": "9.0", "latest-release": "9.0.23", "latest-release-date": "2026-11-10",
         "latest-sdk": "9.0.321", "latest-runtime": "9.0.23", "support-phase": "eol",
         "release-type": "sts", "eol-date": "2026-11-10", "security": true},
        {"channel-version": "8.0", "latest-release": "8.0.34", "latest-release-date": "2026-11-10",
         "latest-sdk": "8.0.428", "latest-runtime": "8.0.34", "support-phase": "eol",
         "release-type": "lts", "eol-date": "2026-11-10", "security": true}
      ]
    }"#;

    #[test]
    fn index_yields_channels_and_metadata() {
        let channels = parse_index(INDEX).unwrap();
        assert_eq!(channels.len(), 4);
        assert_eq!(channels[0].version, "11.0");
        assert_eq!(channels[0].latest_sdk.as_deref(), Some("11.0.100"));
        assert_eq!(channels[0].release_type.as_deref(), Some("sts"));
        assert_eq!(channels[0].support_phase.as_deref(), Some("active"));
        assert_eq!(channels[0].eol_date.as_deref(), Some("2028-11-14"));
        assert!(channels[0].security);
    }

    #[test]
    fn current_stable_is_the_highest_active_channel() {
        let channels = parse_index(INDEX).unwrap();
        assert_eq!(current_stable_from(&channels).unwrap(), "11.0");
    }

    #[test]
    fn channels_are_selected_exclusively_from() {
        let channels = parse_index(INDEX).unwrap();
        let chosen = select_channels(&channels, "8.0", "10.0").unwrap();
        let versions: Vec<&str> = chosen.iter().map(|c| c.version.as_str()).collect();
        assert_eq!(versions, vec!["9.0", "10.0"]);
    }

    #[test]
    fn channels_normalise_to_major_minor() {
        assert_eq!(resolve_channel("net10.0").unwrap(), "10.0");
        assert_eq!(resolve_channel(".NET 8").unwrap(), "8.0");
        assert_eq!(resolve_channel("10.0.15").unwrap(), "10.0");
        assert_eq!(resolve_channel("9").unwrap(), "9.0");
        assert!(resolve_channel("latest").is_err());
    }

    #[test]
    fn notes_and_highlights_describe_the_channel() {
        let channels = parse_index(INDEX).unwrap();
        let lts = channels.iter().find(|c| c.version == "10.0").unwrap();
        let notes = render_notes(lts);
        assert!(notes.contains("Release type:** LTS"));
        assert!(notes.contains("end of support 2028-11-14"));
        assert!(notes.contains("Latest SDK:** 10.0.404"));
        let items = highlights(lts);
        assert!(items.iter().any(|i| i.contains("Target .NET 10.0 (LTS)")));
        assert!(items.iter().any(|i| i.contains("security fixes")));
    }

    #[test]
    fn eol_channel_warns_to_migrate() {
        let channels = parse_index(INDEX).unwrap();
        let old = channels.iter().find(|c| c.version == "8.0").unwrap();
        let items = highlights(old);
        assert!(items.iter().any(|i| i.contains("ended on 2026-11-10")));
    }
}
