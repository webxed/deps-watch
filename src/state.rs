//! Incremental scan state: reuse a project's report when nothing that affects
//! it has changed.
//!
//! Two rules keep this honest:
//!
//! 1. **Nothing stale survives.** Even with an unchanged fingerprint, an entry
//!    expires after `--state-ttl` seconds (default 1 hour) because registry
//!    "latest" versions and OSV advisories move on their own. `--no-cache`
//!    disables reuse entirely.
//! 2. **Only clean reports are stored.** A report with lookup errors, OSV
//!    errors or a truncated (`timed_out`) scan is never cached — one flaky
//!    network moment must not become a permanent answer.
//!
//! The fingerprint covers every input the scanner actually reads: the whole
//! project tree (manifests, lockfiles, props files and source files by content;
//! other files by path, size and modification time). If the tree cannot be read
//! completely, the fingerprint is unavailable and the entry can never be reused.

use crate::scan::{self, Report};
use std::collections::BTreeMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Bumped when the stored shape changes.
const FORMAT: u32 = 5;

/// Severity bucket used when an advisory has no known severity.
const UNKNOWN_SEVERITY: &str = "unknown";

/// Normalise an advisory severity into a stable bucket for per-severity learning.
fn normalize_severity(value: Option<&str>) -> String {
    match value.map(|s| s.trim().to_ascii_lowercase()) {
        Some(s) if !s.is_empty() => match s.as_str() {
            "medium" => "moderate".to_string(),
            other => other.to_string(),
        },
        _ => UNKNOWN_SEVERITY.to_string(),
    }
}

/// Default reuse window.
pub const DEFAULT_TTL_SECS: u64 = 3600;

/// Findings a project must resolve before a cadence is learned from them.
pub const MIN_CADENCE_SAMPLES: usize = 3;

/// Cap on stored resolved lifetimes per project (a bounded rolling window).
const MAX_FIXED_SAMPLES: usize = 256;

/// Wall-clock guard rails for the fingerprint walk.
const MAX_FILES: usize = 50_000;
const MAX_HASHED_BYTES: u64 = 128 * 1024 * 1024;

/// Manifest, lockfile and props files: hashed by content.
const FINGERPRINT_FILES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "pyproject.toml",
    "poetry.lock",
    "Pipfile",
    "Pipfile.lock",
    "pubspec.yaml",
    "pubspec.lock",
    "package.json",
    "package-lock.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "go.mod",
    "go.sum",
    "composer.json",
    "composer.lock",
    "Gemfile",
    "Gemfile.lock",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "packages.lock.json",
    "Directory.Packages.props",
    "Directory.Build.props",
];

/// Source files the usage map reads: hashed by content.
const SOURCE_EXTS: &[&str] = &[
    "rs", "py", "pyi", "js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte", "dart", "go",
    "php", "cs", "fs", "vb", "rb",
];

/// Directories that never contain first-party inputs (mirrors `manifest.rs`).
const SKIP_DIRS: &[&str] = &[
    "target",
    ".delta",
    "node_modules",
    ".git",
    ".venv",
    "__pycache__",
    "vendor",
    ".agents",
    ".codegraph",
    ".pytest_cache",
    ".ruff_cache",
    "dist",
    ".tmptest",
];

#[derive(serde::Serialize, serde::Deserialize)]
struct File {
    format: u32,
    entries: BTreeMap<String, Entry>,
    #[serde(default)]
    first_seen: BTreeMap<String, u64>,
    #[serde(default)]
    projects: BTreeMap<String, ProjectHistory>,
}

/// Aggregate trend for one project's stored finding history (`--trend`).
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Trend {
    /// Findings currently open.
    pub open: usize,
    /// Open findings first seen more than 30 days ago.
    pub over_30d: usize,
    /// Open findings first seen more than 90 days ago.
    pub over_90d: usize,
    /// Median age (days) of open findings.
    pub median_open_age_days: Option<u64>,
    /// Findings this project has resolved (sample size for the cadence).
    pub resolved: usize,
    /// Median lifetime (days) of resolved findings; needs `MIN_CADENCE_SAMPLES`.
    pub median_time_to_fix_days: Option<u64>,
    /// Open findings per normalised severity.
    pub open_by_severity: BTreeMap<String, usize>,
}

impl Trend {
    /// Plain-text lines for the `TREND` section.
    pub fn to_text(&self) -> String {
        let mut out = String::from("\nTREND\n");
        out.push_str(&format!(
            "  open: {} (older than 30d: {}, 90d: {})\n",
            self.open, self.over_30d, self.over_90d
        ));
        if let Some(days) = self.median_open_age_days {
            out.push_str(&format!("  median open age: {days}d\n"));
        }
        match self.median_time_to_fix_days {
            Some(days) => out.push_str(&format!(
                "  median time to fix: {days}d ({} resolved)\n",
                self.resolved
            )),
            None => out.push_str(&format!(
                "  median time to fix: n/a ({} resolved, need {})\n",
                self.resolved, MIN_CADENCE_SAMPLES
            )),
        }
        for (severity, count) in &self.open_by_severity {
            out.push_str(&format!("  {severity}: {count} open\n"));
        }
        out
    }
}

/// Per-project finding history: what is open now and how long past findings
/// took to close.
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
struct ProjectHistory {
    /// Currently open findings: fingerprint -> first-seen unix seconds.
    #[serde(default)]
    open: BTreeMap<String, u64>,
    /// Advisory severity per open fingerprint (normalised).
    #[serde(default)]
    open_severity: BTreeMap<String, String>,
    /// Lifetimes (seconds) of findings this project resolved, bounded.
    #[serde(default)]
    fixed: Vec<u64>,
    /// Resolved lifetimes bucketed by severity, bounded per bucket.
    #[serde(default)]
    fixed_by_severity: BTreeMap<String, Vec<u64>>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct Entry {
    /// Fingerprint + options signature.
    key: String,
    /// Unix seconds when the entry was written.
    created: u64,
    /// The report as produced by `scan::to_json`.
    report: serde_json::Value,
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Options that change what a report contains (and so invalidate a cached one).
pub fn options_signature(opts: &scan::Options) -> String {
    format!(
        "v{}-{}{}{}{}{}{}{}{}|a:{}|d:{}|p:{}|s:{}",
        env!("CARGO_PKG_VERSION"),
        if opts.security { "s" } else { "-" },
        if opts.transitive { "t" } else { "-" },
        if opts.changelogs { "c" } else { "-" },
        if opts.usage { "u" } else { "-" },
        if opts.audit { "a" } else { "-" },
        if opts.production_only { "P" } else { "-" },
        if opts.respect_dependabot { "D" } else { "-" },
        if opts.epss { "E" } else { "-" },
        opts.allow_license.join(","),
        opts.deny_license.join(","),
        crate::http::proxy_signature(),
        crate::registry::source_signature(),
    )
}

/// A report may be reused only when it is complete and error-free.
pub fn is_cacheable(report: &Report) -> bool {
    report.errors == 0
        && report.security_errors == 0
        && !report.timed_out
        && report
            .audit
            .as_ref()
            .is_none_or(|audit| audit.errors == 0 && !audit.truncated)
}

fn is_manifest(name: &str) -> bool {
    FINGERPRINT_FILES.contains(&name)
        || name.ends_with(".csproj")
        || name.ends_with(".fsproj")
        || name.ends_with(".vbproj")
        || name.ends_with(".versions.toml")
        || (name.starts_with("requirements") && name.ends_with(".txt"))
}

fn is_source(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| SOURCE_EXTS.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Walk the tree hashing every input; `None` means "cannot prove completeness".
struct TreeHasher {
    hasher: DefaultHasher,
    files: usize,
    bytes: u64,
}

impl TreeHasher {
    fn add_file(&mut self, path: &Path, rel: &Path) -> Option<()> {
        let meta = std::fs::metadata(path).ok()?;
        self.files += 1;
        if self.files > MAX_FILES {
            return None;
        }
        rel.to_string_lossy()
            .replace('\\', "/")
            .hash(&mut self.hasher);
        meta.len().hash(&mut self.hasher);
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if is_manifest(name) || is_source(name) {
            // Content hash: this is exactly what the scanner reads.
            let bytes = std::fs::read(path).ok()?;
            self.bytes += bytes.len() as u64;
            if self.bytes > MAX_HASHED_BYTES {
                return None;
            }
            bytes.hash(&mut self.hasher);
        } else {
            // Cheap signature for everything else.
            if let Ok(modified) = meta.modified()
                && let Ok(since) = modified.duration_since(UNIX_EPOCH)
            {
                since.as_nanos().hash(&mut self.hasher);
            }
        }
        Some(())
    }

    fn walk(&mut self, dir: &Path, rel: &Path) -> Option<()> {
        let entries = std::fs::read_dir(dir).ok()?;
        let mut paths: Vec<PathBuf> = entries
            .map(|e| e.map(|e| e.path()))
            .collect::<std::io::Result<_>>()
            .ok()?;
        paths.sort();
        for path in paths {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            let child_rel = rel.join(&name);
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if meta.is_dir() {
                if SKIP_DIRS.contains(&name.as_str()) {
                    continue;
                }
                self.walk(&path, &child_rel)?;
            } else if meta.is_file() {
                self.add_file(&path, &child_rel)?;
            }
        }
        Some(())
    }
}

/// Fingerprint of everything that determines a project's report inputs.
///
/// None means "unknown": the tree could not be read completely, so
/// no entry may ever match it.
pub fn fingerprint(project: &Path) -> Option<String> {
    let mut h = TreeHasher {
        hasher: DefaultHasher::new(),
        files: 0,
        bytes: 0,
    };
    h.walk(project, Path::new(""))?;
    if h.files == 0 {
        return None;
    }
    Some(format!("{:016x}", h.hasher.finish()))
}

impl State {
    /// Load state from `path`; a missing or corrupt file starts empty (a stale
    /// or broken state must never abort a scan).
    pub fn load(path: &Path, ttl_secs: u64) -> State {
        let parsed = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<File>(&s).ok());
        // A file written by a newer deps-watch (a higher `format`) is left alone:
        // loading it as empty is safe, and `save` must not clobber it.
        let readonly = parsed.as_ref().is_some_and(|f| f.format > FORMAT);
        // Accept the previous schema too: serde defaults fill the new fields, so
        // history learned under format N-1 migrates in memory and is rewritten as
        // the current format on the next save.
        let file = parsed.filter(|f| f.format == FORMAT || f.format == FORMAT - 1);
        let (entries, first_seen, projects) = file
            .map(|f| (f.entries, f.first_seen, f.projects))
            .unwrap_or_default();
        State {
            path: path.to_path_buf(),
            ttl: ttl_secs,
            entries,
            first_seen,
            projects,
            dirty: false,
            hits: 0,
            misses: 0,
            readonly,
        }
    }

    /// Record the first time each fingerprint was seen and return the stored
    /// first-seen timestamps for these fingerprints (`now` for new ones).
    pub fn touch_findings(&mut self, fingerprints: &[String], now: u64) -> BTreeMap<String, u64> {
        let mut out = BTreeMap::new();
        for fingerprint in fingerprints {
            let first = *self.first_seen.entry(fingerprint.clone()).or_insert(now);
            out.insert(fingerprint.clone(), first);
        }
        if !out.is_empty() {
            self.dirty = true;
        }
        out
    }

    /// Record this scan's findings for `project` and return their first-seen
    /// times. When `resolve_absent` is true, findings previously open for this
    /// project but missing from `fingerprints` are recorded as resolved: their
    /// lifetime feeds the learned cadence. Callers pass `false` for an
    /// incomplete security scan, so a network hiccup never looks like a fix.
    ///
    /// The history is keyed by project, so one project's scan never resolves
    /// (or ages) another project's findings in a shared state file.
    pub fn touch_project(
        &mut self,
        project: &str,
        fingerprints: &[String],
        now: u64,
        resolve_absent: bool,
    ) -> BTreeMap<String, u64> {
        let items: Vec<(String, Option<String>)> =
            fingerprints.iter().map(|fp| (fp.clone(), None)).collect();
        self.touch_project_with_severities(project, &items, now, resolve_absent)
    }

    /// Like `touch_project`, but also records each open finding's advisory
    /// severity so the time-to-fix is learned per severity as well as overall.
    pub fn touch_project_with_severities(
        &mut self,
        project: &str,
        items: &[(String, Option<String>)],
        now: u64,
        resolve_absent: bool,
    ) -> BTreeMap<String, u64> {
        let history = self.projects.entry(project.to_string()).or_default();
        let mut out = BTreeMap::new();
        if resolve_absent {
            let present: std::collections::BTreeSet<&str> =
                items.iter().map(|(fp, _)| fp.as_str()).collect();
            let gone: Vec<String> = history
                .open
                .keys()
                .filter(|fp| !present.contains(fp.as_str()))
                .cloned()
                .collect();
            for fingerprint in gone {
                if let Some(first) = history.open.remove(&fingerprint) {
                    let lifetime = now.saturating_sub(first);
                    history.fixed.push(lifetime);
                    let severity = history
                        .open_severity
                        .remove(&fingerprint)
                        .unwrap_or_else(|| UNKNOWN_SEVERITY.to_string());
                    let bucket = history.fixed_by_severity.entry(severity).or_default();
                    bucket.push(lifetime);
                    if bucket.len() > MAX_FIXED_SAMPLES {
                        let excess = bucket.len() - MAX_FIXED_SAMPLES;
                        bucket.drain(..excess);
                    }
                }
            }
            if history.fixed.len() > MAX_FIXED_SAMPLES {
                let excess = history.fixed.len() - MAX_FIXED_SAMPLES;
                history.fixed.drain(..excess);
            }
        }
        for (fingerprint, severity) in items {
            let first = *history.open.entry(fingerprint.clone()).or_insert(now);
            history
                .open_severity
                .insert(fingerprint.clone(), normalize_severity(severity.as_deref()));
            out.insert(fingerprint.clone(), first);
        }
        self.dirty = true;
        out
    }

    /// Median time-to-fix for `project`, learned from resolved findings, as
    /// `(days, samples)` with days rounded up to at least 1. `None` until at
    /// least `MIN_CADENCE_SAMPLES` resolutions have been seen.
    pub fn cadence_days(&self, project: &str) -> Option<(u64, usize)> {
        median_days(&self.projects.get(project)?.fixed)
    }

    /// Median time-to-fix for `project` restricted to one severity bucket.
    pub fn cadence_days_for(&self, project: &str, severity: &str) -> Option<(u64, usize)> {
        median_days(
            self.projects
                .get(project)?
                .fixed_by_severity
                .get(severity)?,
        )
    }

    /// Normalised severity bucket for an advisory severity (public mirror of the
    /// internal normaliser, so callers can look up per-severity cadence).
    pub fn severity_bucket(value: Option<&str>) -> String {
        normalize_severity(value)
    }

    /// Learned per-severity cadences for `project` that have enough samples,
    /// sorted by severity name: `(severity, days, samples)`.
    pub fn severity_cadences(&self, project: &str) -> Vec<(String, u64, usize)> {
        let Some(history) = self.projects.get(project) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (severity, samples) in &history.fixed_by_severity {
            if let Some((days, n)) = median_days(samples) {
                out.push((severity.clone(), days, n));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// How many resolved findings have been recorded for `project` (diagnostic
    /// for the "not enough history yet" hint).
    pub fn resolved_samples(&self, project: &str) -> usize {
        self.projects.get(project).map_or(0, |h| h.fixed.len())
    }

    /// Trend snapshot for `project`: how many findings are open, how old the
    /// oldest ones are, and how fast this project has been closing findings.
    /// Computed from the stored history only, so it needs no network.
    pub fn trend(&self, project: &str, now: u64) -> Trend {
        let Some(history) = self.projects.get(project) else {
            return Trend::default();
        };
        let mut trend = Trend::default();
        let mut ages: Vec<u64> = Vec::with_capacity(history.open.len());
        for (fingerprint, first_seen) in &history.open {
            let age = now.saturating_sub(*first_seen);
            ages.push(age);
            if age > 30 * 86_400 {
                trend.over_30d += 1;
            }
            if age > 90 * 86_400 {
                trend.over_90d += 1;
            }
            let severity = history
                .open_severity
                .get(fingerprint)
                .cloned()
                .unwrap_or_else(|| UNKNOWN_SEVERITY.to_string());
            *trend.open_by_severity.entry(severity).or_insert(0) += 1;
        }
        trend.open = ages.len();
        trend.median_open_age_days = median_age_days(&ages);
        trend.resolved = history.fixed.len();
        trend.median_time_to_fix_days = median_days(&history.fixed).map(|(days, _)| days);
        trend
    }

    pub fn hits(&self) -> usize {
        self.hits
    }

    pub fn misses(&self) -> usize {
        self.misses
    }

    /// Path of the state file this instance was loaded from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Report for `project` when the stored key matches and the entry is still
    /// inside the TTL window, else `None`.
    pub fn get(&mut self, project: &Path, key: &str) -> Option<Report> {
        if key.is_empty() {
            self.misses += 1;
            return None;
        }
        let path_key = project.display().to_string();
        // ttl = 0 means "never reuse": the user asked for fresh data.
        let fresh = self.entries.get(&path_key).filter(|e| {
            e.key == key && self.ttl > 0 && now_secs().saturating_sub(e.created) <= self.ttl
        });
        let hit = fresh.and_then(|e| crate::scan::report_from_json(&e.report));
        match hit {
            Some(report) => {
                self.hits += 1;
                Some(report)
            }
            None => {
                self.misses += 1;
                // Drop an entry we can never use again, so the file stays small.
                if self
                    .entries
                    .get(&path_key)
                    .map(|e| e.key == key)
                    .unwrap_or(false)
                    && self.ttl > 0
                    && self
                        .entries
                        .get(&path_key)
                        .map(|e| now_secs().saturating_sub(e.created) > self.ttl)
                        .unwrap_or(false)
                {
                    self.entries.remove(&path_key);
                    self.dirty = true;
                }
                None
            }
        }
    }

    /// Remember a freshly produced report, but only when it is worth reusing.
    ///
    /// Returns `false` when the report was rejected (errors, OSV errors or a
    /// truncated scan), so the caller can say so.
    pub fn put(&mut self, project: &Path, key: String, report: &Report) -> bool {
        if key.is_empty() || !is_cacheable(report) {
            return false;
        }
        self.entries.insert(
            project.display().to_string(),
            Entry {
                key,
                created: now_secs(),
                report: scan::to_json(report),
            },
        );
        self.dirty = true;
        true
    }

    /// Write the state back (only when something changed).
    pub fn save(&mut self) -> std::io::Result<()> {
        use std::io::Write;
        if !self.dirty || self.readonly {
            return Ok(());
        }
        let file = File {
            format: FORMAT,
            entries: self.entries.clone(),
            first_seen: self.first_seen.clone(),
            projects: self.projects.clone(),
        };
        let data = serde_json::to_vec_pretty(&file).map_err(std::io::Error::other)?;
        let parent = self
            .path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut attempt = 0u64;
        let (tmp, mut output) = loop {
            let tmp = self
                .path
                .with_extension(format!("tmp-{}-{attempt}", std::process::id()));
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)
            {
                Ok(output) => break (tmp, output),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt < 1000 => {
                    attempt += 1
                }
                Err(e) => return Err(e),
            }
        };
        let result = (|| {
            output.write_all(&data)?;
            output.sync_all()?;
            drop(output);
            std::fs::rename(&tmp, &self.path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        } else {
            self.dirty = false;
        }
        result
    }
}

/// Cross-process lock for the aging-state file.
///
/// Backed by an exclusively created `<state>.lock` file: no unsafe syscalls, so
/// it works on every platform the crate supports. A lock older than
/// `LOCK_STALE` is treated as abandoned and replaced.
pub struct Lock {
    path: PathBuf,
}

/// A lock file older than this is considered abandoned.
const LOCK_STALE: Duration = Duration::from_secs(30);

impl Lock {
    pub fn acquire(state_path: &Path) -> Result<Lock, String> {
        let path = PathBuf::from(format!("{}.lock", state_path.display()));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(_) => return Ok(Lock { path }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if is_stale(&path) {
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    if std::time::Instant::now() >= deadline {
                        return Err(format!("state lock is busy: {}", path.display()));
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(e) => return Err(format!("cannot lock {}: {e}", path.display())),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn is_stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|age| age > LOCK_STALE)
}

/// Median age in days of a set of finding lifetimes (seconds). Unlike
/// [`median_days`] this accepts a single sample, because one open finding still
/// has a meaningful age.
fn median_age_days(values: &[u64]) -> Option<u64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    Some(sorted[sorted.len() / 2] / 86_400)
}

/// Median time-to-fix in days (rounded up, at least 1) from a lifetime sample.
fn median_days(values: &[u64]) -> Option<(u64, usize)> {
    if values.len() < MIN_CADENCE_SAMPLES {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let median_secs = sorted[sorted.len() / 2];
    Some((median_secs.div_ceil(86_400).max(1), values.len()))
}

/// On-disk incremental state.
pub struct State {
    path: PathBuf,
    ttl: u64,
    entries: BTreeMap<String, Entry>,
    first_seen: BTreeMap<String, u64>,
    projects: BTreeMap<String, ProjectHistory>,
    dirty: bool,
    hits: usize,
    misses: usize,
    /// Set when the on-disk file came from a newer schema; never overwrite it.
    readonly: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Options;

    fn project(dir: &Path) {
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    }

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dw-state-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn clean_report(project: &Path) -> Report {
        Report {
            project: project.display().to_string(),
            total: 3,
            outdated: Vec::new(),
            security: Vec::new(),
            errors: 0,
            lookup_errors: Vec::new(),
            security_errors: 0,
            security_summary: None,
            timed_out: false,
            unused: Vec::new(),
            usage_complete: true,
            audit: None,
            dependabot: None,
        }
    }

    #[test]
    fn fingerprint_tracks_root_and_nested_inputs() {
        let root = tmp("fp");
        let proj = root.join("p");
        project(&proj);
        std::fs::create_dir_all(proj.join("nested")).unwrap();
        std::fs::write(proj.join("nested/package.json"), "{\"name\":\"n\"}").unwrap();
        std::fs::write(proj.join("src/a.rs"), "fn a() {}\n").unwrap();

        let baseline = fingerprint(&proj);
        assert!(baseline.is_some());
        assert_eq!(baseline, fingerprint(&proj));

        // Editing a *nested* manifest must change it (the scanner reads it).
        std::fs::write(
            proj.join("nested/package.json"),
            "{\"name\":\"n\",\"dependencies\":{}}",
        )
        .unwrap();
        let after_nested = fingerprint(&proj);
        assert_ne!(baseline, after_nested);

        // So must editing source content, with no source-tree opt-in needed.
        std::fs::write(proj.join("src/a.rs"), "fn a() { let x = 1; }\n").unwrap();
        assert_ne!(after_nested, fingerprint(&proj));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn fingerprint_covers_central_props_and_requirements() {
        let root = tmp("props");
        let proj = root.join("p");
        project(&proj);
        let base = fingerprint(&proj);
        std::fs::write(proj.join("Directory.Packages.props"), "<Project/>").unwrap();
        let with_props = fingerprint(&proj);
        assert_ne!(base, with_props);
        std::fs::write(proj.join("requirements-dev.txt"), "requests==2.0\n").unwrap();
        assert_ne!(with_props, fingerprint(&proj));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_or_unreadable_tree_never_matches() {
        let root = tmp("empty");
        // A directory with no inputs at all.
        assert!(fingerprint(&root).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn options_signature_differs_per_flag() {
        let base = options_signature(&Options::default());
        let security = options_signature(&Options {
            security: true,
            ..Options::default()
        });
        let usage = options_signature(&Options {
            usage: true,
            ..Options::default()
        });
        assert_ne!(base, security);
        assert_ne!(base, usage);
        assert_ne!(security, usage);

        let audit = options_signature(&Options {
            audit: true,
            deny_license: vec!["MIT".to_string()],
            ..Options::default()
        });
        assert_ne!(base, audit);
        assert_ne!(security, audit);
        assert_ne!(usage, audit);

        // The allow-list changes audit findings, so it must change the key too.
        let allow = options_signature(&Options {
            audit: true,
            allow_license: vec!["permissive".to_string()],
            ..Options::default()
        });
        assert_ne!(base, allow);
        assert_ne!(audit, allow);
    }

    #[test]
    fn expired_entries_are_not_reused() {
        let root = tmp("ttl");
        let proj = root.join("p");
        project(&proj);
        let state_file = root.join("state.json");
        let key = fingerprint(&proj).unwrap();

        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        assert!(state.put(&proj, key.clone(), &clean_report(&proj)));
        state.save().unwrap();

        // Fresh entry: reuse works.
        let mut warm = State::load(&state_file, DEFAULT_TTL_SECS);
        assert!(warm.get(&proj, &key).is_some());

        // ttl = 0 disables reuse even for an unchanged fingerprint.
        let mut no_ttl = State::load(&state_file, 0);
        assert!(no_ttl.get(&proj, &key).is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dirty_reports_are_not_stored() {
        let root = tmp("dirty");
        let proj = root.join("p");
        project(&proj);
        let state_file = root.join("state.json");
        let key = fingerprint(&proj).unwrap();

        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        let mut report = clean_report(&proj);
        report.errors = 1;
        assert!(
            !state.put(&proj, key.clone(), &report),
            "errors must not be cached"
        );

        let mut report = clean_report(&proj);
        report.security_errors = 1;
        assert!(
            !state.put(&proj, key.clone(), &report),
            "OSV errors must not be cached"
        );

        let mut report = clean_report(&proj);
        report.timed_out = true;
        assert!(
            !state.put(&proj, key.clone(), &report),
            "truncated scans must not be cached"
        );

        // A clean report is accepted.
        assert!(state.put(&proj, key.clone(), &clean_report(&proj)));
        state.save().unwrap();
        let mut again = State::load(&state_file, DEFAULT_TTL_SECS);
        assert!(again.get(&proj, &key).is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn roundtrip_keeps_usage_completeness_flag() {
        let root = tmp("roundtrip");
        let proj = root.join("p");
        project(&proj);
        let state_file = root.join("state.json");
        let key = fingerprint(&proj).unwrap();

        let mut report = clean_report(&proj);
        report.usage_complete = false;
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        assert!(state.put(&proj, key.clone(), &report));
        state.save().unwrap();

        let mut again = State::load(&state_file, DEFAULT_TTL_SECS);
        let hit = again.get(&proj, &key).expect("hit");
        assert!(
            !hit.usage_complete,
            "the honesty flag must survive the roundtrip"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn trend_counts_open_ages_and_severities() {
        let root = tmp("trend");
        let state_file = root.join("state.json");
        let now = 5_000_000_000u64;
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        let day = 86_400u64;
        let old = "cargo:demo:GHSA-old";
        let new = "cargo:demo:GHSA-new";
        let items_old = [(old.to_string(), Some("high".to_string()))];
        state.touch_project_with_severities("p", &items_old, now - 100 * day, false);
        let items = [
            (old.to_string(), Some("high".to_string())),
            (new.to_string(), Some("low".to_string())),
        ];
        state.touch_project_with_severities("p", &items, now, false);

        let trend = state.trend("p", now);
        assert_eq!(trend.open, 2);
        assert_eq!(trend.over_30d, 1);
        assert_eq!(trend.over_90d, 1);
        assert_eq!(trend.median_open_age_days, Some(100));
        assert_eq!(trend.resolved, 0);
        assert_eq!(trend.median_time_to_fix_days, None);
        assert_eq!(trend.open_by_severity.get("high"), Some(&1));
        assert_eq!(trend.open_by_severity.get("low"), Some(&1));

        // Resolving both records lifetimes; the cadence needs 3 samples.
        state.touch_project_with_severities("p", &[], now + 10 * day, true);
        let after = state.trend("p", now + 10 * day);
        assert_eq!(after.open, 0);
        assert_eq!(after.resolved, 2, "two fixed lifetimes are recorded");
        assert_eq!(after.median_time_to_fix_days, None, "fewer than 3 samples");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn first_seen_is_sticky_and_persisted() {
        let root = tmp("firstseen");
        let state_file = root.join("state.json");
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        let fp = "cargo:demo:GHSA-a".to_string();
        assert_eq!(
            state.touch_findings(std::slice::from_ref(&fp), 1_000)[&fp],
            1_000
        );
        assert_eq!(
            state.touch_findings(std::slice::from_ref(&fp), 2_000)[&fp],
            1_000
        );
        state.save().unwrap();

        let mut reloaded = State::load(&state_file, DEFAULT_TTL_SECS);
        assert_eq!(
            reloaded.touch_findings(std::slice::from_ref(&fp), 3_000)[&fp],
            1_000,
            "first_seen must survive save/load"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn lock_is_exclusive_and_cleans_up() {
        let root = tmp("lock");
        let path = root.join("state.json");
        let lock = Lock::acquire(&path).unwrap();
        assert!(root.join("state.json.lock").exists());
        drop(lock);
        assert!(!root.join("state.json.lock").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_lock_is_broken() {
        let root = tmp("stale-lock");
        let path = root.join("state.json");
        let lock_path = root.join("state.json.lock");
        std::fs::write(&lock_path, b"stale").unwrap();
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&lock_path)
            .unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(120))
            .unwrap();
        let lock = Lock::acquire(&path).expect("stale lock must be replaced");
        drop(lock);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_or_foreign_state_is_ignored() {
        let root = tmp("corrupt");
        let state_file = root.join("state.json");
        std::fs::write(&state_file, "{not json").unwrap();
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        assert!(state.get(&root, "abc").is_none());

        std::fs::write(&state_file, r#"{"format":1,"entries":{}}"#).unwrap();
        let mut old = State::load(&state_file, DEFAULT_TTL_SECS);
        assert!(
            old.get(&root, "abc").is_none(),
            "old format must be dropped"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn newer_state_format_is_not_clobbered() {
        let root = tmp("future");
        let state_file = root.join("state.json");
        let original = format!(
            "{{\"format\":{},\"entries\":{{}},\"note\":\"keep\"}}",
            FORMAT + 1
        );
        std::fs::write(&state_file, &original).unwrap();

        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        assert!(
            state.get(&root, "abc").is_none(),
            "a future format loads empty"
        );
        // Any mutation must not rewrite a file from a newer binary.
        state.touch_project("p", &["fp".to_string()], 1, false);
        state.save().unwrap();
        assert_eq!(
            std::fs::read_to_string(&state_file).unwrap(),
            original,
            "a newer state file must be left untouched"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn partial_state_file_fills_defaults() {
        let root = tmp("partial");
        let state_file = root.join("state.json");
        // `projects` and `first_seen` omitted: they default rather than fail.
        std::fs::write(
            &state_file,
            format!("{{\"format\":{FORMAT},\"entries\":{{}}}}"),
        )
        .unwrap();
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        assert!(state.get(&root, "abc").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn per_severity_cadence_is_learned() {
        let root = tmp("sev-cadence");
        let state_file = root.join("state.json");
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        let day = 86_400u64;
        for round in 0..3u64 {
            let items = vec![(format!("fp{round}"), Some("HIGH".to_string()))];
            state.touch_project_with_severities("p", &items, day * (10 + round * 4), false);
            // The next call resolves the open finding, lifetime 4 days.
            state.touch_project_with_severities("p", &[], day * (14 + round * 4), true);
        }
        let (days, samples) = state.cadence_days_for("p", "high").expect("learned");
        assert_eq!(days, 4);
        assert_eq!(samples, 3);
        assert!(state.cadence_days_for("p", "critical").is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn previous_format_is_migrated() {
        let root = tmp("migrate");
        let state_file = root.join("state.json");
        std::fs::write(
            &state_file,
            format!(
                "{{\"format\":{},\"entries\":{{}},\"projects\":{{\"p\":{{\"open\":{{}},\"fixed\":[86400,86400,86400]}}}}}}",
                FORMAT - 1
            ),
        )
        .unwrap();
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        assert_eq!(
            state.cadence_days("p"),
            Some((1, 3)),
            "history survives migration"
        );
        state.touch_project("p", &[], 10, false);
        state.save().unwrap();
        let saved = std::fs::read_to_string(&state_file).unwrap();
        assert!(
            saved.contains(&format!("\"format\": {FORMAT}")),
            "rewritten at the current format: {saved}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn per_project_cadence_is_learned_from_resolved_findings() {
        let root = tmp("cadence");
        let state_file = root.join("state.json");
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        let day = 86_400u64;
        let t0 = 1_000_000u64;
        let fp = |s: &str| format!("cargo:pkg:{s}");
        state.touch_project("A", &[fp("a"), fp("b"), fp("c")], t0, true);
        // Close one finding per day; the others keep their original age.
        state.touch_project("A", &[fp("b"), fp("c")], t0 + day, true);
        state.touch_project("A", &[fp("c")], t0 + 2 * day, true);
        state.touch_project("A", &[], t0 + 3 * day, true);
        assert_eq!(state.resolved_samples("A"), 3);
        // Lifetimes 1, 2 and 3 days -> median 2 days from 3 samples.
        assert_eq!(state.cadence_days("A"), Some((2, 3)));
        // A different project shares the file but not the history.
        state.touch_project("B", &[fp("z")], t0, true);
        assert_eq!(state.resolved_samples("B"), 0);
        assert_eq!(state.cadence_days("B"), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn cadence_needs_minimum_samples() {
        let root = tmp("cadence-min");
        let state_file = root.join("state.json");
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        let day = 86_400u64;
        let t0 = 1_000_000u64;
        let fp = |s: &str| format!("cargo:pkg:{s}");
        state.touch_project("A", &[fp("a"), fp("b")], t0, true);
        state.touch_project("A", &[fp("b")], t0 + day, true);
        state.touch_project("A", &[], t0 + 2 * day, true);
        assert_eq!(state.resolved_samples("A"), 2);
        assert_eq!(
            state.cadence_days("A"),
            None,
            "two samples are below MIN_CADENCE_SAMPLES"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn incomplete_scan_does_not_resolve_findings() {
        let root = tmp("noresolve");
        let state_file = root.join("state.json");
        let mut state = State::load(&state_file, DEFAULT_TTL_SECS);
        let t0 = 1_000_000u64;
        let day = 86_400u64;
        let a = vec!["cargo:pkg:a".to_string()];
        state.touch_project("A", &a, t0, true);
        // An incomplete security scan passes resolve_absent=false: 'a' stays open.
        state.touch_project("A", &[], t0 + day, false);
        assert_eq!(state.resolved_samples("A"), 0);
        let seen = state.touch_project("A", &a, t0 + 2 * day, true);
        assert_eq!(
            seen.get("cargo:pkg:a"),
            Some(&t0),
            "the original first-seen time must survive"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
