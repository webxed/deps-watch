//! Neutral upgrade-knowledge packages.
//!
//! An ecosystem adapter turns release data into a [`Spec`]; this module renders
//! it into one shared, offline-readable layout:
//!
//! - `SKILL.md` — entry point, release summary and upgrade checklist;
//! - `references/versions/<version>.md` — one file per release;
//! - `references/availability.md` — "since which version does item X exist";
//! - `references/compatibility.md` — changes that can break an existing build;
//! - `manifest.json` — provenance and the SHA-256 of every generated file.
//!
//! Nothing here is ecosystem-specific: the spec names the ecosystem and whether
//! the package is a language, a runtime, a toolchain or a library, so the same
//! renderer serves Rust, Python, Node, Go, the JDK and the rest.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

/// Version of the spec/manifest schema this module reads and writes.
pub const SCHEMA_VERSION: u32 = 1;

/// Version of the `upgrade_plan` JSON contract.
///
/// Kept separate from [`SCHEMA_VERSION`] on purpose: the plan may gain fields
/// without changing what a spec or manifest may contain. Consumers should key
/// their parsing off this number and ignore fields they do not know.
pub const PLAN_SCHEMA_VERSION: u32 = 1;

/// Default output directory when `--out` is not given.
pub const DEFAULT_DIR: &str = "upgrade-skill";

/// Bound on releases per package, so a runaway spec cannot produce a giant tree.
const MAX_RELEASES: usize = 500;
/// Bound on one release's Markdown, for the same reason.
const MAX_NOTES_CHARS: usize = 1_000_000;

/// What kind of thing is being upgraded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Language,
    Runtime,
    Toolchain,
    Library,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Language => "language",
            Kind::Runtime => "runtime",
            Kind::Toolchain => "toolchain",
            Kind::Library => "library",
        }
    }

    /// What an upgrade of this kind pins, used in the generated checklist.
    fn pin_noun(self) -> &'static str {
        match self {
            Kind::Language | Kind::Toolchain => "toolchain version",
            Kind::Runtime => "runtime version",
            Kind::Library => "dependency constraint",
        }
    }
}

/// Release channel of one version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Stable,
    Beta,
    Nightly,
}

impl Channel {
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Beta => "beta",
            Channel::Nightly => "nightly",
        }
    }
}

fn default_schema() -> u32 {
    SCHEMA_VERSION
}

fn default_channel() -> Channel {
    Channel::Stable
}

/// Where the notes came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub label: String,
    pub url: String,
}

/// One release in the covered range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub version: String,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default = "default_channel")]
    pub channel: Channel,
    /// Full release notes as Markdown, already converted by the adapter.
    #[serde(default)]
    pub notes: String,
    /// Short, actionable items shown in the checklist.
    #[serde(default)]
    pub highlights: Vec<String>,
}

/// An item that only exists since a given version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Availability {
    pub item: String,
    pub since: String,
    #[serde(default)]
    pub note: Option<String>,
}

/// A change that can break an existing build.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compatibility {
    pub version: String,
    pub note: String,
}

/// Adapter output: the neutral description of an upgrade package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    #[serde(default = "default_schema")]
    pub schema: u32,
    pub ecosystem: String,
    pub name: String,
    pub kind: Kind,
    pub from: String,
    pub to: String,
    /// Latest version the adapter knows about, when that differs from `to`.
    #[serde(default)]
    pub latest: Option<String>,
    /// When the adapter produced the spec.
    #[serde(default)]
    pub generated_at: Option<String>,
    #[serde(default)]
    pub sources: Vec<Source>,
    pub releases: Vec<Release>,
    #[serde(default)]
    pub availability: Vec<Availability>,
    #[serde(default)]
    pub compatibility: Vec<Compatibility>,
}

impl Spec {
    /// Reject specs that cannot be rendered safely.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA_VERSION {
            return Err(format!(
                "unsupported spec schema {} (this build renders {SCHEMA_VERSION})",
                self.schema
            ));
        }
        for (field, value) in [
            ("ecosystem", &self.ecosystem),
            ("name", &self.name),
            ("from", &self.from),
            ("to", &self.to),
        ] {
            if value.trim().is_empty() {
                return Err(format!("spec field `{field}` is empty"));
            }
        }
        if self.releases.len() > MAX_RELEASES {
            return Err(format!(
                "too many releases: {} (max {MAX_RELEASES})",
                self.releases.len()
            ));
        }
        let mut seen = BTreeSet::new();
        for release in &self.releases {
            let version = release.version.trim();
            if version.is_empty() {
                return Err("release version is empty".to_string());
            }
            if version != release.version
                || version.contains('/')
                || version.contains('\\')
                || version.chars().any(char::is_whitespace)
                || version == ".."
            {
                return Err(format!(
                    "release version {:?} is not a safe file name",
                    release.version
                ));
            }
            if !seen.insert(version) {
                return Err(format!("duplicate release version {:?}", release.version));
            }
            if release.notes.chars().count() > MAX_NOTES_CHARS {
                return Err(format!(
                    "release {} notes exceed {MAX_NOTES_CHARS} characters",
                    release.version
                ));
            }
        }
        Ok(())
    }
}

/// Manifest written next to the rendered documents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    pub tool: Tool,
    pub package: PackageRef,
    pub range: Range,
    pub latest: Option<String>,
    pub generated_at: Option<String>,
    pub sources: Vec<Source>,
    pub documents: Vec<Document>,
}

/// The generator that produced the package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String,
    pub version: String,
}

/// Which package this manifest describes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageRef {
    pub ecosystem: String,
    pub name: String,
    pub kind: Kind,
}

/// Covered version range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub from: String,
    pub to: String,
}

/// One generated file with its integrity hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    pub path: String,
    pub bytes: usize,
    pub sha256: String,
}

/// One rendered file, relative to the package root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedFile {
    pub path: String,
    pub contents: String,
}

/// A complete render, before anything is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub files: Vec<RenderedFile>,
    pub manifest: Manifest,
}

/// Read, parse and validate a spec file.
pub fn load(path: &Path) -> Result<Spec, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec: Spec = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    spec.validate()?;
    Ok(spec)
}

/// Render every document plus the manifest in memory.
pub fn render(spec: &Spec) -> Result<Rendered, String> {
    spec.validate()?;

    let mut releases: Vec<&Release> = spec.releases.iter().collect();
    releases.sort_by_key(|release| version_key(&release.version));

    let mut files = Vec::with_capacity(releases.len() + 4);
    files.push(RenderedFile {
        path: "SKILL.md".to_string(),
        contents: render_skill(spec, &releases),
    });
    for release in &releases {
        files.push(RenderedFile {
            path: format!("references/versions/{}.md", release.version),
            contents: render_version(spec, release),
        });
    }
    files.push(RenderedFile {
        path: "references/availability.md".to_string(),
        contents: render_availability(spec, &releases),
    });
    files.push(RenderedFile {
        path: "references/compatibility.md".to_string(),
        contents: render_compatibility(spec),
    });

    let documents = files
        .iter()
        .map(|file| Document {
            path: file.path.clone(),
            bytes: file.contents.len(),
            sha256: sha256_hex(file.contents.as_bytes()),
        })
        .collect();

    let manifest = Manifest {
        schema: SCHEMA_VERSION,
        tool: Tool {
            name: "deps-watch".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
        },
        package: PackageRef {
            ecosystem: spec.ecosystem.clone(),
            name: spec.name.clone(),
            kind: spec.kind,
        },
        range: Range {
            from: spec.from.clone(),
            to: spec.to.clone(),
        },
        latest: spec.latest.clone(),
        generated_at: spec.generated_at.clone(),
        sources: spec.sources.clone(),
        documents,
    };
    Ok(Rendered { files, manifest })
}

/// Render and write the package, pruning stale per-version files.
pub fn write(spec: &Spec, out_dir: &Path) -> Result<Manifest, String> {
    let rendered = render(spec)?;

    for file in &rendered.files {
        let path = out_dir.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&path, &file.contents).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    prune_stale_versions(out_dir, &rendered.files)?;

    let manifest_path = out_dir.join("manifest.json");
    let json =
        serde_json::to_string_pretty(&rendered.manifest).map_err(|e| format!("manifest: {e}"))?;
    std::fs::write(&manifest_path, format!("{json}\n"))
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;

    Ok(rendered.manifest)
}

/// A machine-readable upgrade plan derived from a [`Spec`] or a rendered
/// package's [`Manifest`].
///
/// The plan flattens the package into an ordered list of [`PlanStep`]s an agent
/// can walk: one step per release (ascending), each carrying the release's
/// actionable highlights, the compatibility notes that apply to it, the items
/// that become available in it, and a link to its rendered document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Plan {
    /// Version of the plan JSON contract ([`PLAN_SCHEMA_VERSION`]).
    pub schema: u32,
    /// `spec` for a full plan, `manifest` for a skeleton derived from a package
    /// (a manifest stores documents, not highlights or compatibility notes).
    pub detail: String,
    pub package: PackageRef,
    pub range: Range,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated_at: Option<String>,
    pub steps: Vec<PlanStep>,
    pub references: PlanReferences,
    pub sources: Vec<Source>,
    /// Present only when the plan is degraded; explains what is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One release in a [`Plan`], with its own actions and references.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanStep {
    /// 1-based position in the ordered plan.
    pub order: usize,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    pub channel: Channel,
    /// Short, actionable items from the release's highlights.
    pub actions: Vec<String>,
    /// Compatibility notes (breaking changes) that apply to this release.
    pub breaking: Vec<String>,
    /// Items that first exist in this release.
    pub available: Vec<Availability>,
    /// Rendered document for this release, relative to the package root.
    pub notes: String,
}

/// Where the plan's underlying documents live, relative to the package root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanReferences {
    pub skill: String,
    pub availability: String,
    pub compatibility: String,
}

impl PlanReferences {
    fn defaults() -> Self {
        PlanReferences {
            skill: "SKILL.md".to_string(),
            availability: "references/availability.md".to_string(),
            compatibility: "references/compatibility.md".to_string(),
        }
    }
}

/// Build a full plan from a validated spec.
pub fn plan(spec: &Spec) -> Plan {
    let mut releases: Vec<&Release> = spec.releases.iter().collect();
    releases.sort_by_key(|release| version_key(&release.version));

    let mut steps: Vec<PlanStep> = releases
        .iter()
        .enumerate()
        .map(|(index, release)| PlanStep {
            order: index + 1,
            version: release.version.clone(),
            date: release.date.clone(),
            channel: release.channel,
            actions: release.highlights.clone(),
            breaking: Vec::new(),
            available: Vec::new(),
            notes: format!("references/versions/{}.md", release.version),
        })
        .collect();

    // Attach each compatibility note and availability item to the first release
    // at or after its version, so nothing is dropped even when a spec mentions a
    // version that is not itself a covered release.
    if !steps.is_empty() {
        for change in &spec.compatibility {
            let slot = slot_for(&steps, &version_key(&change.version));
            steps[slot].breaking.push(change.note.clone());
        }
        for item in &spec.availability {
            let slot = slot_for(&steps, &version_key(&item.since));
            steps[slot].available.push(item.clone());
        }
    }

    Plan {
        schema: PLAN_SCHEMA_VERSION,
        detail: "spec".to_string(),
        package: PackageRef {
            ecosystem: spec.ecosystem.clone(),
            name: spec.name.clone(),
            kind: spec.kind,
        },
        range: Range {
            from: spec.from.clone(),
            to: spec.to.clone(),
        },
        latest: spec.latest.clone(),
        generated_at: spec.generated_at.clone(),
        steps,
        references: PlanReferences::defaults(),
        sources: spec.sources.clone(),
        note: None,
    }
}

/// Build a skeleton plan from a rendered package's manifest.
///
/// A manifest records a package's documents but not their highlights or
/// compatibility notes, so the steps carry version, channel and document links
/// only; [`Plan::note`] points the caller at the source spec for the detail.
pub fn plan_from_manifest(manifest: &Manifest) -> Plan {
    const PREFIX: &str = "references/versions/";
    const SUFFIX: &str = ".md";

    let mut versions: Vec<String> = manifest
        .documents
        .iter()
        .filter_map(|document| {
            document
                .path
                .strip_prefix(PREFIX)
                .and_then(|rest| rest.strip_suffix(SUFFIX))
                .map(str::to_string)
        })
        .collect();
    versions.sort_by_key(|version| version_key(version));

    let steps: Vec<PlanStep> = versions
        .iter()
        .enumerate()
        .map(|(index, version)| PlanStep {
            order: index + 1,
            version: version.clone(),
            date: None,
            channel: Channel::Stable,
            actions: Vec::new(),
            breaking: Vec::new(),
            available: Vec::new(),
            notes: format!("{PREFIX}{version}{SUFFIX}"),
        })
        .collect();

    Plan {
        schema: PLAN_SCHEMA_VERSION,
        detail: "manifest".to_string(),
        package: manifest.package.clone(),
        range: manifest.range.clone(),
        latest: manifest.latest.clone(),
        generated_at: manifest.generated_at.clone(),
        steps,
        references: PlanReferences::defaults(),
        sources: manifest.sources.clone(),
        note: Some(
            "package manifest stores documents, not highlights; pass the source spec \
             for per-release actions and breaking changes"
                .to_string(),
        ),
    }
}

/// First step whose version is at or after `key`, or the last step when every
/// release is older (the change then applies from the newest release onward).
fn slot_for(steps: &[PlanStep], key: &VerKey) -> usize {
    steps
        .iter()
        .position(|step| version_key(&step.version).cmp(key) != std::cmp::Ordering::Less)
        .unwrap_or(steps.len() - 1)
}

/// How long a fetched release page stays usable: notes never change.
pub const CACHE_TTL_SECS: u64 = 30 * 24 * 60 * 60;

/// Where one fetched page is cached; the name is the URL's SHA-256.
pub fn cache_file(dir: &Path, url: &str) -> std::path::PathBuf {
    dir.join(format!("{}.html", sha256_hex(url.as_bytes())))
}

/// Fetch `url`, honouring an optional cache, `refresh` and `offline`.
pub fn fetch(
    url: &str,
    cache_dir: Option<&Path>,
    offline: bool,
    refresh: bool,
    quiet: bool,
) -> Result<String, String> {
    let Some(dir) = cache_dir else {
        if offline {
            return Err(format!(
                "offline: {url} cannot be cached without a cache directory"
            ));
        }
        return fetch_http(url, quiet);
    };
    let path = cache_file(dir, url);
    if !refresh
        && let Ok(metadata) = std::fs::metadata(&path)
        && metadata
            .modified()
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age.as_secs() < CACHE_TTL_SECS)
    {
        return std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()));
    }
    if offline {
        return std::fs::read_to_string(&path)
            .map_err(|_| format!("offline: {url} is not cached (expected {})", path.display()));
    }
    let body = fetch_http(url, quiet)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::fs::write(&path, &body).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(body)
}

fn fetch_http(url: &str, quiet: bool) -> Result<String, String> {
    if !quiet {
        eprintln!("fetching {url}");
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| format!("unsupported URL: {url}"))?;
    let (authority, path) = match rest.split_once('/') {
        Some((host, path)) => (host, format!("/{path}")),
        None => (rest, "/".to_string()),
    };
    let (host, port) = crate::http::split_host_port(authority, 443)?;
    crate::http::https_get_addr(&host, port, &path)
}

/// Remove `references/versions/*.md` files that are not part of this render, so
/// narrowing the range does not keep notes for versions that are out of scope.
fn prune_stale_versions(out_dir: &Path, files: &[RenderedFile]) -> Result<(), String> {
    let dir = out_dir.join("references").join("versions");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(());
    };
    let keep: BTreeSet<&str> = files
        .iter()
        .filter(|file| file.path.starts_with("references/versions/"))
        .map(|file| file.path.as_str())
        .collect();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let rel = format!(
            "references/versions/{}",
            entry.file_name().to_string_lossy()
        );
        if !keep.contains(rel.as_str()) {
            std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// What `check` found: the package's own files and, when a registry answer is
/// available, whether the package is stale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckReport {
    pub package: PackageRef,
    pub range: Range,
    /// The newest release the package covers (`range.to`).
    pub known: String,
    /// What the registry called stable when the package was built.
    pub built_latest: Option<String>,
    /// The registry's current stable release, when it was checked.
    pub current: Option<String>,
    pub drift: bool,
    pub documents: Integrity,
}

impl CheckReport {
    /// True when the files match and no newer stable release exists.
    pub fn is_clean(&self) -> bool {
        !self.drift && self.documents.mismatched.is_empty() && self.documents.missing.is_empty()
    }
}

/// Result of re-hashing the rendered documents against the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Integrity {
    pub checked: usize,
    pub mismatched: Vec<String>,
    pub missing: Vec<String>,
}

/// Read `manifest.json` from a rendered package.
pub fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let path = dir.join("manifest.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let manifest: Manifest =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if manifest.schema != SCHEMA_VERSION {
        return Err(format!(
            "{}: schema {} is not supported by this build (expected {SCHEMA_VERSION})",
            path.display(),
            manifest.schema
        ));
    }
    Ok(manifest)
}

/// Re-hash every document listed in the manifest.
pub fn verify_documents(dir: &Path, manifest: &Manifest) -> Integrity {
    let mut integrity = Integrity {
        checked: 0,
        mismatched: Vec::new(),
        missing: Vec::new(),
    };
    for document in &manifest.documents {
        integrity.checked += 1;
        // A package directory can come from a caller, so the manifest is
        // untrusted: never let a document path escape the package via `..`, an
        // absolute path, or a symlink. Such entries are reported as missing.
        let relative = Path::new(&document.path);
        if relative.is_absolute()
            || relative
                .components()
                .any(|part| matches!(part, std::path::Component::ParentDir))
        {
            integrity.missing.push(document.path.clone());
            continue;
        }
        let path = dir.join(relative);
        let inside = match (std::fs::canonicalize(dir), std::fs::canonicalize(&path)) {
            (Ok(real_dir), Ok(real)) => real.starts_with(&real_dir),
            _ => false,
        };
        if !inside {
            integrity.missing.push(document.path.clone());
            continue;
        }
        match std::fs::read(&path) {
            Ok(bytes) => {
                if sha256_hex(&bytes) != document.sha256 {
                    integrity.mismatched.push(document.path.clone());
                }
            }
            Err(_) => integrity.missing.push(document.path.clone()),
        }
    }
    integrity
}

/// Verify a rendered package and compare its coverage with `current` (the
/// registry's stable release, when the caller could fetch it).
///
/// Drift is measured against `range.to` — the newest release the notes actually
/// cover — not against the registry snapshot stored at build time, so a package
/// built for an older target is correctly reported as stale.
pub fn check(dir: &Path, current: Option<&str>) -> Result<CheckReport, String> {
    let manifest = read_manifest(dir)?;
    let documents = verify_documents(dir, &manifest);
    let known = manifest.range.to.clone();
    let drift = current.is_some_and(|current| version_key(current) > version_key(&known));
    Ok(CheckReport {
        package: manifest.package,
        range: manifest.range,
        known,
        built_latest: manifest.latest,
        current: current.map(str::to_string),
        drift,
        documents,
    })
}

fn render_skill(spec: &Spec, releases: &[&Release]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "---");
    let _ = writeln!(out, "name: {}-upgrade", slug(&spec.name));
    let _ = writeln!(
        out,
        "description: {}",
        yaml_str(&format!(
            "Upgrade {} ({}) from {} to {}: {} release(s) of changes, an availability \
             index, compatibility notes and a checklist. Use when planning, reviewing \
             or performing an upgrade of {}.",
            spec.name,
            spec.ecosystem,
            spec.from,
            spec.to,
            releases.len(),
            spec.name
        ))
    );
    let _ = writeln!(out, "---");
    let _ = writeln!(out);
    let _ = writeln!(out, "# {}: {} → {}", spec.name, spec.from, spec.to);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "> Ecosystem: `{}` · Kind: {} · Releases: {} · Latest known: {}",
        spec.ecosystem,
        spec.kind.as_str(),
        releases.len(),
        spec.latest.as_deref().unwrap_or(&spec.to)
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "## How to use this skill");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "1. **Stay inside the range.** Everything below covers {} → {}; older notes are out of scope.",
        spec.from, spec.to
    );
    let _ = writeln!(
        out,
        "2. **Check availability before using a new item.** `references/availability.md` says since \
         which version each item exists, so code that uses it cannot ship on an older pin."
    );
    let _ = writeln!(
        out,
        "3. **Read the compatibility notes first.** `references/compatibility.md` lists behaviour \
         and lint changes that can break an existing build."
    );
    let _ = writeln!(
        out,
        "4. **Follow the checklist** at the end and keep the build green after each step."
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "## Release summary");
    let _ = writeln!(out);
    if releases.is_empty() {
        let _ = writeln!(out, "No releases were recorded for this range.");
    } else {
        let _ = writeln!(out, "| Version | Date | Channel | Highlights |");
        let _ = writeln!(out, "|---|---|---|---|");
        for release in releases {
            let _ = writeln!(
                out,
                "| [{}](references/versions/{}.md) | {} | {} | {} |",
                cell(&release.version),
                release.version,
                cell(release.date.as_deref().unwrap_or("—")),
                release.channel.as_str(),
                match release.highlights.len() {
                    0 => "—".to_string(),
                    n => format!("{n} action(s)"),
                }
            );
        }
    }
    let _ = writeln!(out);

    let actions: Vec<(&str, &str)> = releases
        .iter()
        .flat_map(|release| {
            release
                .highlights
                .iter()
                .map(move |item| (release.version.as_str(), item.as_str()))
        })
        .collect();
    let _ = writeln!(out, "## Upgrade actions");
    let _ = writeln!(out);
    if actions.is_empty() {
        let _ = writeln!(
            out,
            "No explicit actions were extracted; read the per-version notes before upgrading."
        );
    } else {
        for (version, item) in &actions {
            let _ = writeln!(out, "- [ ] **{}**: {}", version, one_line(item));
        }
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Upgrade checklist");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- [ ] Raise the {} from `{}` to `{}`.",
        spec.kind.pin_noun(),
        spec.from,
        spec.to
    );
    let _ = writeln!(
        out,
        "- [ ] Walk the {} compatibility note(s) in `references/compatibility.md`.",
        spec.compatibility.len()
    );
    let _ = writeln!(
        out,
        "- [ ] Search `references/availability.md` before using any newly available item."
    );
    let _ = writeln!(
        out,
        "- [ ] Build and test after each version step; do not jump the whole range at once."
    );
    let _ = writeln!(
        out,
        "- [ ] Update CI pins, containers and developer machines so they agree with `{}`.",
        spec.to
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "## References");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "- `references/versions/` — one file per release in the range."
    );
    let _ = writeln!(
        out,
        "- `references/availability.md` — every item with the version that introduced it."
    );
    let _ = writeln!(
        out,
        "- `references/compatibility.md` — all known breakage in the range."
    );
    let _ = writeln!(
        out,
        "- `manifest.json` — provenance, source URLs and file hashes."
    );
    if !spec.sources.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "Sources:");
        for source in &spec.sources {
            let _ = writeln!(out, "- {} — {}", one_line(&source.label), source.url);
        }
    }
    out
}

fn render_version(spec: &Spec, release: &Release) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# {} {}", spec.name, release.version);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "> Released: {} · Channel: {} · Ecosystem: `{}`",
        release.date.as_deref().unwrap_or("unknown"),
        release.channel.as_str(),
        spec.ecosystem
    );
    let _ = writeln!(out);

    let available = spec
        .availability
        .iter()
        .filter(|item| item.since == release.version)
        .count();
    let breaking = spec
        .compatibility
        .iter()
        .filter(|note| note.version == release.version)
        .count();
    if available > 0 || breaking > 0 {
        let _ = writeln!(out, "## At a glance");
        let _ = writeln!(out);
        if available > 0 {
            let _ = writeln!(
                out,
                "- {available} item(s) become available in this version — see \
                 [availability](../availability.md)."
            );
        }
        if breaking > 0 {
            let _ = writeln!(
                out,
                "- {breaking} compatibility note(s) — see [compatibility](../compatibility.md)."
            );
        }
        let _ = writeln!(out);
    }

    if !release.notes.trim().is_empty() {
        let _ = writeln!(out, "## Notes");
        let _ = writeln!(out);
        let _ = writeln!(out, "{}", demote_headings(release.notes.trim_end()));
        let _ = writeln!(out);
    }

    if !release.highlights.is_empty() {
        let _ = writeln!(out, "## Upgrade actions");
        let _ = writeln!(out);
        for item in &release.highlights {
            let _ = writeln!(out, "- [ ] {}", one_line(item));
        }
        let _ = writeln!(out);
    }
    out
}

fn render_availability(spec: &Spec, releases: &[&Release]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Availability index — {}", spec.name);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "An item listed here exists only since the version shown, so code that uses it \
         cannot ship on an older pin."
    );
    let _ = writeln!(out);

    let order: std::collections::BTreeMap<&str, usize> = releases
        .iter()
        .enumerate()
        .map(|(index, release)| (release.version.as_str(), index))
        .collect();
    let mut items: Vec<&Availability> = spec.availability.iter().collect();
    items.sort_by_key(|item| {
        (
            order
                .get(item.since.as_str())
                .copied()
                .unwrap_or(usize::MAX),
            item.item.as_str(),
        )
    });

    if items.is_empty() {
        let _ = writeln!(out, "No availability entries were recorded for this range.");
        return out;
    }
    let _ = writeln!(out, "| Item | Since | Note |");
    let _ = writeln!(out, "|---|---|---|");
    for item in items {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} |",
            cell(&item.item),
            cell(&item.since),
            cell(item.note.as_deref().unwrap_or("—"))
        );
    }
    out
}

fn render_compatibility(spec: &Spec) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Compatibility notes — {}", spec.name);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Behaviour, lint and API changes in this range that can break an existing build. \
         Read these before upgrading."
    );
    let _ = writeln!(out);
    if spec.compatibility.is_empty() {
        let _ = writeln!(out, "No compatibility notes were recorded for this range.");
        return out;
    }
    let _ = writeln!(out, "| Version | Change |");
    let _ = writeln!(out, "|---|---|");
    for note in &spec.compatibility {
        let _ = writeln!(out, "| {} | {} |", cell(&note.version), cell(&note.note));
    }
    out
}

/// Sort key for versions: numeric core, pre-releases before the matching stable.
///
/// Pre-release identifiers are compared numerically where both are digits, so
/// `rc2 < rc10` rather than the wrong lexical `rc10 < rc2`.
#[derive(PartialEq, Eq)]
pub(crate) struct VerKey {
    core: Vec<u64>,
    stable: bool,
    pre: String,
    raw: String,
}

impl Ord for VerKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.core
            .cmp(&other.core)
            .then(self.stable.cmp(&other.stable))
            .then_with(|| cmp_prerelease(&self.pre, &other.pre))
            .then_with(|| self.raw.cmp(&other.raw))
    }
}

impl PartialOrd for VerKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Compare pre-release strings identifier by identifier: numeric identifiers
/// compare as numbers and before alphanumeric ones (SemVer 2.0 rule 11).
fn cmp_prerelease(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut left = left.split('.');
    let mut right = right.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(a), Some(b)) => {
                let ordering = match (a.parse::<u64>(), b.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => a.cmp(b),
                };
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
        }
    }
}

pub(crate) fn version_key(version: &str) -> VerKey {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let (rest, pre) = match trimmed.split_once('-') {
        Some((rest, pre)) => (rest, pre.to_string()),
        None => (trimmed, String::new()),
    };
    let core = rest
        .split('+')
        .next()
        .unwrap_or(rest)
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect();
    VerKey {
        core,
        stable: pre.is_empty(),
        pre,
        raw: version.to_string(),
    }
}

/// Shift headings in adapter-provided notes one level down so they nest under
/// the surrounding document structure. Fenced code blocks are left untouched.
fn demote_headings(notes: &str) -> String {
    let mut out = String::with_capacity(notes.len() + 16);
    let mut fenced = false;
    for line in notes.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            out.push_str(line);
        } else if !fenced && heading_level(trimmed).is_some_and(|level| level < 6) {
            out.push('#');
            out.push_str(line);
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out.pop();
    out
}

fn heading_level(line: &str) -> Option<usize> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    (hashes > 0 && line[hashes..].starts_with(' ')).then_some(hashes)
}

fn slug(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "upgrade".to_string()
    } else {
        out
    }
}

/// Backslash-escape a value for a Markdown table cell or a single-line bullet.
fn cell(value: &str) -> String {
    one_line(value).replace('|', "\\|")
}

fn one_line(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Quote a string for YAML front matter.
fn yaml_str(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if control.is_control() => out.push(' '),
            other => out.push(other),
        }
    }
    format!("\"{out}\"")
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    let mut out = String::with_capacity(digest.as_ref().len() * 2);
    for byte in digest.as_ref() {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// One `## title` section of adapter-provided Markdown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Section {
    pub title: String,
    pub lines: Vec<String>,
}

/// Split Markdown into `## `-headed sections; text before the first heading
/// becomes an `(intro)` section.
pub(crate) fn split_sections(markdown: &str) -> Vec<Section> {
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

/// Top-level bullet text of a section.
pub(crate) fn markdown_bullets(section: &Section) -> impl Iterator<Item = &str> {
    section
        .lines
        .iter()
        .filter_map(|line| line.strip_prefix("- "))
}

/// `[text](url)` → `text`, leaving Rust syntax such as `&[T]` alone.
pub(crate) fn strip_links(text: &str) -> String {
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
pub(crate) fn plain(text: &str) -> String {
    strip_links(text)
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Collapse to one line and cut to `limit` characters with an ellipsis.
pub(crate) fn truncate(text: String, limit: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= limit {
        return text;
    }
    let mut out: String = text.chars().take(limit.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// ISO 8601 UTC timestamp, for `Spec::generated_at`.
pub fn now_iso8601() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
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
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doee = z - era * 146_097;
    let yoe = (doee - doee / 1_460 + doee / 36_524 - doee / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doee - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// The registry's current stable release for an ecosystem, when it is known.
///
/// `Ok(None)` means the ecosystem has no drift source yet; callers should say
/// so instead of silently reporting "no drift".
pub fn current_stable(
    ecosystem: &str,
    cache_dir: Option<&Path>,
    offline: bool,
    refresh: bool,
    quiet: bool,
) -> Result<Option<String>, String> {
    match ecosystem {
        "rust" => Ok(Some(crate::upgrade_rust::current_stable(
            &crate::upgrade_rust::Options {
                cache_dir: cache_dir.map(Path::to_path_buf),
                offline,
                refresh,
                quiet,
                ..Default::default()
            },
        )?)),
        "python" => Ok(Some(crate::upgrade_python::current_stable(
            &crate::upgrade_python::Options {
                cache_dir: cache_dir.map(Path::to_path_buf),
                offline,
                refresh,
                quiet,
                ..Default::default()
            },
        )?)),
        "node" => Ok(Some(crate::upgrade_node::current_stable(
            &crate::upgrade_node::Options {
                cache_dir: cache_dir.map(Path::to_path_buf),
                offline,
                refresh,
                quiet,
                ..Default::default()
            },
        )?)),
        "go" => Ok(Some(crate::upgrade_go::current_stable(
            &crate::upgrade_go::Options {
                cache_dir: cache_dir.map(Path::to_path_buf),
                offline,
                refresh,
                quiet,
                ..Default::default()
            },
        )?)),
        "java" => Ok(Some(crate::upgrade_jdk::current_stable(
            &crate::upgrade_jdk::Options {
                cache_dir: cache_dir.map(Path::to_path_buf),
                offline,
                refresh,
                quiet,
                ..Default::default()
            },
        )?)),
        "dotnet" => Ok(Some(crate::upgrade_dotnet::current_stable(
            &crate::upgrade_dotnet::Options {
                cache_dir: cache_dir.map(Path::to_path_buf),
                offline,
                refresh,
                quiet,
                ..Default::default()
            },
        )?)),
        "php" => Ok(Some(crate::upgrade_php::current_stable(
            &crate::upgrade_php::Options {
                cache_dir: cache_dir.map(Path::to_path_buf),
                offline,
                refresh,
                quiet,
                ..Default::default()
            },
        )?)),
        "ruby" => Ok(Some(crate::upgrade_ruby::current_stable(
            &crate::upgrade_ruby::Options {
                cache_dir: cache_dir.map(Path::to_path_buf),
                offline,
                refresh,
                quiet,
                ..Default::default()
            },
        )?)),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Spec {
        Spec {
            schema: SCHEMA_VERSION,
            ecosystem: "rust".to_string(),
            name: "rust".to_string(),
            kind: Kind::Language,
            from: "1.99.0".to_string(),
            to: "1.100.0".to_string(),
            latest: Some("1.100.0".to_string()),
            generated_at: Some("2026-12-08T00:00:00Z".to_string()),
            sources: vec![Source {
                label: "releases.rs".to_string(),
                url: "https://releases.rs/docs/1.100.0/".to_string(),
            }],
            releases: vec![
                Release {
                    version: "1.100.0".to_string(),
                    date: Some("2026-11-12".to_string()),
                    channel: Channel::Stable,
                    notes: "## Language\n\n- let chains\n".to_string(),
                    highlights: vec!["Let chains are stable".to_string()],
                },
                Release {
                    version: "1.99.0".to_string(),
                    date: None,
                    channel: Channel::Stable,
                    notes: String::new(),
                    highlights: Vec::new(),
                },
            ],
            availability: vec![Availability {
                item: "Vec::drain_filter".to_string(),
                since: "1.100.0".to_string(),
                note: Some("renamed from drain_keep".to_string()),
            }],
            compatibility: vec![Compatibility {
                version: "1.100.0".to_string(),
                note: "New deny-by-default lint | check it".to_string(),
            }],
        }
    }

    fn file<'a>(rendered: &'a Rendered, path: &str) -> &'a str {
        rendered
            .files
            .iter()
            .find(|file| file.path == path)
            .unwrap_or_else(|| panic!("missing {path}"))
            .contents
            .as_str()
    }

    #[test]
    fn renders_the_shared_layout() {
        let rendered = render(&spec()).unwrap();
        let paths: Vec<&str> = rendered.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "SKILL.md",
                "references/versions/1.99.0.md",
                "references/versions/1.100.0.md",
                "references/availability.md",
                "references/compatibility.md",
            ]
        );
        assert!(file(&rendered, "SKILL.md").contains("# rust: 1.99.0 → 1.100.0"));
        assert!(file(&rendered, "references/versions/1.100.0.md").contains("let chains"));
        assert!(file(&rendered, "references/availability.md").contains("Vec::drain_filter"));
        assert!(file(&rendered, "references/compatibility.md").contains("check it"));
    }

    #[test]
    fn manifest_hashes_match_the_documents() {
        let rendered = render(&spec()).unwrap();
        assert_eq!(rendered.manifest.documents.len(), rendered.files.len());
        for (document, file) in rendered.manifest.documents.iter().zip(&rendered.files) {
            assert_eq!(document.path, file.path);
            assert_eq!(document.bytes, file.contents.len());
            assert_eq!(document.sha256, sha256_hex(file.contents.as_bytes()));
            assert_eq!(document.sha256.len(), 64);
        }
        assert_eq!(rendered.manifest.tool.name, "deps-watch");
        assert_eq!(rendered.manifest.package.kind, Kind::Language);
    }

    #[test]
    fn versions_sort_numerically_and_pre_releases_first() {
        let mut spec = spec();
        spec.releases.push(Release {
            version: "1.100.0-alpha.1".to_string(),
            date: None,
            channel: Channel::Beta,
            notes: String::new(),
            highlights: Vec::new(),
        });
        spec.releases.push(Release {
            version: "1.9.0".to_string(),
            date: None,
            channel: Channel::Stable,
            notes: String::new(),
            highlights: Vec::new(),
        });
        let rendered = render(&spec).unwrap();
        let versions: Vec<&str> = rendered
            .files
            .iter()
            .filter(|file| file.path.starts_with("references/versions/"))
            .map(|file| file.path.as_str())
            .collect();
        assert_eq!(
            versions,
            vec![
                "references/versions/1.9.0.md",
                "references/versions/1.99.0.md",
                "references/versions/1.100.0-alpha.1.md",
                "references/versions/1.100.0.md",
            ]
        );
    }

    #[test]
    fn pre_release_identifiers_sort_numerically() {
        let mut versions = ["1.0.0-beta.10", "1.0.0-beta.2", "1.0.0-alpha", "1.0.0"];
        versions.sort_by_key(|version| version_key(version));
        assert_eq!(
            versions,
            ["1.0.0-alpha", "1.0.0-beta.2", "1.0.0-beta.10", "1.0.0"]
        );
    }

    #[test]
    fn rendering_is_deterministic() {
        assert_eq!(render(&spec()).unwrap(), render(&spec()).unwrap());
    }

    #[test]
    fn empty_sections_render_placeholders() {
        let mut spec = spec();
        spec.releases.clear();
        spec.availability.clear();
        spec.compatibility.clear();
        let rendered = render(&spec).unwrap();
        assert!(file(&rendered, "SKILL.md").contains("No releases were recorded"));
        assert!(file(&rendered, "references/availability.md").contains("No availability entries"));
        assert!(file(&rendered, "references/compatibility.md").contains("No compatibility notes"));
    }

    #[test]
    fn table_cells_escape_pipes_and_newlines() {
        let mut s = spec();
        s.compatibility[0].note = "one | two\nthree".to_string();
        let rendered = render(&s).unwrap();
        let table = file(&rendered, "references/compatibility.md");
        assert!(table.contains("| 1.100.0 | one \\| two three |"), "{table}");
    }

    #[test]
    fn rejects_unsupported_schema_and_duplicates() {
        let mut s = spec();
        s.schema = SCHEMA_VERSION + 1;
        assert!(s.validate().is_err());

        let mut s = spec();
        s.releases[1].version = s.releases[0].version.clone();
        assert!(s.validate().unwrap_err().contains("duplicate"));

        let mut s = spec();
        s.releases[0].version = "../escape".to_string();
        assert!(s.validate().unwrap_err().contains("safe file name"));

        let mut s = spec();
        s.name.clear();
        assert!(s.validate().unwrap_err().contains("name"));
    }

    #[test]
    fn notes_headings_nest_under_the_section() {
        let mut spec = spec();
        spec.releases[0].notes =
            "## Language\n\n### Details\n\n```md\n# keep me\n```\n".to_string();
        let rendered = render(&spec).unwrap();
        let notes = file(&rendered, "references/versions/1.100.0.md");
        assert!(notes.contains("## Notes\n\n### Language"), "{notes}");
        assert!(notes.contains("#### Details"), "{notes}");
        assert!(notes.contains("# keep me"), "code fences are untouched");
    }

    /// A clean scratch directory under `target/`, per test name.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/upgrade-check-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn check_reports_integrity_and_drift() {
        let dir = scratch("check");
        write(&spec(), &dir).unwrap();

        let clean = check(&dir, Some(&spec().to)).unwrap();
        assert!(clean.is_clean(), "{clean:?}");
        assert_eq!(clean.documents.checked, 5);
        assert_eq!(clean.known, "1.100.0");

        let drifted = check(&dir, Some("1.101.0")).unwrap();
        assert!(drifted.drift);
        assert!(!drifted.is_clean());

        let older = check(&dir, Some("1.99.0")).unwrap();
        assert!(!older.drift);

        // A registry snapshot beyond the covered range must not hide drift.
        let mut spec = spec();
        spec.latest = Some("1.101.0".to_string());
        let dir = scratch("check-coverage");
        write(&spec, &dir).unwrap();
        let report = check(&dir, Some("1.101.0")).unwrap();
        assert!(report.drift, "coverage stops at 1.100.0");
        assert_eq!(report.built_latest.as_deref(), Some("1.101.0"));
    }

    #[test]
    fn check_detects_tampering_and_missing_files() {
        let dir = scratch("tamper");
        write(&spec(), &dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), "edited\n").unwrap();
        std::fs::remove_file(dir.join("references/availability.md")).unwrap();

        let report = check(&dir, None).unwrap();
        assert_eq!(report.documents.mismatched, vec!["SKILL.md".to_string()]);
        assert_eq!(
            report.documents.missing,
            vec!["references/availability.md".to_string()]
        );
        assert!(!report.drift);
        assert!(!report.is_clean());
    }

    #[test]
    fn check_rejects_unknown_manifests() {
        let dir = scratch("no-manifest");
        assert!(check(&dir, None).is_err());

        std::fs::write(dir.join("manifest.json"), r#"{"schema": 2}"#).unwrap();
        assert!(check(&dir, None).is_err());
    }

    #[test]
    fn unknown_spec_keys_are_rejected() {
        let json = r#"{"schema": 1, "ecosystem": "rust", "name": "rust", "kind": "language",
                       "from": "1", "to": "2", "releases": [], "surprise": true}"#;
        assert!(serde_json::from_str::<Spec>(json).is_err());
    }

    #[test]
    fn minimal_spec_parses_with_defaults() {
        let json = r#"{"ecosystem": "python", "name": "cpython", "kind": "language",
                       "from": "3.12", "to": "3.13",
                       "releases": [{"version": "3.13.0"}]}"#;
        let spec: Spec = serde_json::from_str(json).unwrap();
        assert_eq!(spec.schema, SCHEMA_VERSION);
        assert_eq!(spec.releases[0].channel, Channel::Stable);
        assert!(spec.releases[0].notes.is_empty());
        spec.validate().unwrap();
    }
    #[test]
    fn key_is_stable_across_ecosystems() {
        let json = r#"{"ecosystem": "node", "name": "node", "kind": "runtime",
                       "from": "18", "to": "22",
                       "releases": [{"version": "20.11.1"}, {"version": "22.0.0"}]}"#;
        let spec: Spec = serde_json::from_str(json).unwrap();
        let rendered = render(&spec).unwrap();
        assert!(file(&rendered, "SKILL.md").contains("runtime version"));
    }

    #[test]
    fn plan_orders_releases_and_attaches_changes() {
        let plan = plan(&spec());
        assert_eq!(plan.detail, "spec");
        assert_eq!(plan.references.skill, "SKILL.md");
        let versions: Vec<&str> = plan.steps.iter().map(|s| s.version.as_str()).collect();
        assert_eq!(versions, vec!["1.99.0", "1.100.0"]);
        assert_eq!(plan.steps[0].order, 1);
        assert_eq!(plan.steps[1].order, 2);
        assert_eq!(plan.steps[1].actions, vec!["Let chains are stable"]);
        assert_eq!(
            plan.steps[1].breaking,
            vec!["New deny-by-default lint | check it"]
        );
        assert_eq!(plan.steps[1].available[0].item, "Vec::drain_filter");
        assert_eq!(plan.steps[1].notes, "references/versions/1.100.0.md");
        assert!(plan.note.is_none());
    }

    #[test]
    fn plan_attaches_changes_before_the_first_release_to_it() {
        let mut spec = spec();
        // A note about a version older than every covered release still lands on
        // step 1 instead of being dropped.
        spec.compatibility.push(Compatibility {
            version: "1.50.0".to_string(),
            note: "Old change".to_string(),
        });
        let plan = plan(&spec);
        assert_eq!(plan.steps[0].version, "1.99.0");
        assert_eq!(plan.steps[0].breaking, vec!["Old change"]);
    }

    #[test]
    fn plan_from_a_manifest_is_a_skeleton() {
        let rendered = render(&spec()).unwrap();
        let plan = plan_from_manifest(&rendered.manifest);
        assert_eq!(plan.detail, "manifest");
        assert!(plan.note.is_some());
        let versions: Vec<&str> = plan.steps.iter().map(|s| s.version.as_str()).collect();
        assert_eq!(versions, vec!["1.99.0", "1.100.0"]);
        assert!(plan.steps[0].actions.is_empty());
        assert_eq!(plan.steps[0].notes, "references/versions/1.99.0.md");
        assert_eq!(plan.package.name, "rust");
    }

    /// The plan JSON is a contract agents parse: this freezes the exact key set
    /// at [`PLAN_SCHEMA_VERSION`], so a field is not renamed or dropped by
    /// accident. Adding a field means bumping the constant on purpose.
    #[test]
    fn plan_json_shape_is_a_stable_contract() {
        fn keys(value: &serde_json::Value) -> Vec<String> {
            value
                .as_object()
                .expect("a JSON object")
                .keys()
                .cloned()
                .collect()
        }

        let full = serde_json::to_value(plan(&spec())).unwrap();
        assert_eq!(full["schema"], PLAN_SCHEMA_VERSION);
        assert_eq!(
            keys(&full),
            vec![
                "detail",
                "generated_at",
                "latest",
                "package",
                "range",
                "references",
                "schema",
                "sources",
                "steps",
            ]
        );
        assert_eq!(keys(&full["package"]), vec!["ecosystem", "kind", "name"]);
        assert_eq!(keys(&full["range"]), vec!["from", "to"]);
        assert_eq!(
            keys(&full["references"]),
            vec!["availability", "compatibility", "skill"]
        );
        assert_eq!(keys(&full["sources"][0]), vec!["label", "url"]);
        assert_eq!(
            keys(&full["steps"][1]),
            vec![
                "actions",
                "available",
                "breaking",
                "channel",
                "date",
                "notes",
                "order",
                "version",
            ]
        );
        assert_eq!(full["steps"][0]["order"], 1);
        assert_eq!(full["steps"][1]["order"], 2);
        assert_eq!(full["steps"][1]["channel"], "stable");
        // A release without a date omits `date` rather than emitting null.
        assert!(
            full["steps"][0].get("date").is_none(),
            "{}",
            full["steps"][0]
        );

        // Optional fields are omitted, not null, so agents test for presence.
        let mut minimal = spec();
        minimal.latest = None;
        minimal.generated_at = None;
        let minimal = serde_json::to_value(plan(&minimal)).unwrap();
        assert_eq!(
            keys(&minimal),
            vec![
                "detail",
                "package",
                "range",
                "references",
                "schema",
                "sources",
                "steps",
            ]
        );
        assert!(minimal.get("note").is_none());

        // A manifest skeleton keeps the same contract and adds a `note`.
        let rendered = render(&spec()).unwrap();
        let skeleton = serde_json::to_value(plan_from_manifest(&rendered.manifest)).unwrap();
        assert_eq!(skeleton["schema"], PLAN_SCHEMA_VERSION);
        assert_eq!(skeleton["detail"], "manifest");
        assert_eq!(
            keys(&skeleton),
            vec![
                "detail",
                "generated_at",
                "latest",
                "note",
                "package",
                "range",
                "references",
                "schema",
                "sources",
                "steps",
            ]
        );
    }

    #[test]
    fn verify_documents_rejects_paths_that_escape_the_package() {
        let dir = scratch("verify-escape");
        let mut manifest = render(&spec()).unwrap().manifest;
        // A document that climbs out of the package must be reported missing and
        // never read, even if a matching file exists just outside it.
        manifest.documents[0].path = "../escape.txt".to_string();
        manifest.documents[0].sha256 = sha256_hex(b"secret");
        let outside = dir.parent().unwrap().join("escape.txt");
        std::fs::write(&outside, b"seecret").unwrap();

        let integrity = verify_documents(&dir, &manifest);
        assert!(integrity.missing.contains(&"../escape.txt".to_string()));
        assert!(integrity.mismatched.is_empty());

        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
