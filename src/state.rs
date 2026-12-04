//! Incremental scan state: reuse a project's report when nothing that affects
//! it has changed.
//!
//! A fingerprint covers the manifests/lockfiles in the project root (and, with
//! `--usage`, the source tree: paths, sizes and mtimes). The scan options are
//! part of the key too, so `--security` off→on never reuses a security-less
//! report. Registry "latest" answers can move on their own, so the state is a
//! speed optimisation, not a source of truth: pass `--cache-ttl`/`--no-cache`
//! semantics through to the registry cache for freshness.

use crate::scan::{self, Report};
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// Bumped when the stored shape changes.
const FORMAT: u32 = 1;

/// Manifest and lockfile names that participate in a fingerprint.
const FINGERPRINT_FILES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "pyproject.toml",
    "poetry.lock",
    "Pipfile",
    "Pipfile.lock",
    "requirements.txt",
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
];

#[derive(serde::Serialize, serde::Deserialize)]
struct File {
    format: u32,
    entries: BTreeMap<String, Entry>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct Entry {
    /// Fingerprint + options signature.
    key: String,
    /// The report as produced by `scan::to_json`.
    report: serde_json::Value,
}

/// On-disk incremental state.
pub struct State {
    path: PathBuf,
    entries: BTreeMap<String, Entry>,
    dirty: bool,
    hits: usize,
    misses: usize,
}

/// Options that change what a report contains (and so invalidate a cached one).
pub fn options_signature(opts: &scan::Options) -> String {
    format!(
        "v{}-{}{}{}{}",
        env!("CARGO_PKG_VERSION"),
        if opts.security { "s" } else { "-" },
        if opts.transitive { "t" } else { "-" },
        if opts.changelogs { "c" } else { "-" },
        if opts.usage { "u" } else { "-" },
    )
}

fn hash_dir(dir: &Path, hasher: &mut DefaultHasher, include_sources: bool) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    let mut any = false;
    for path in files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let known = FINGERPRINT_FILES.contains(&name)
            || name.ends_with(".csproj")
            || name.ends_with(".fsproj")
            || name.ends_with(".vbproj");
        if known {
            name.hash(hasher);
            if let Ok(bytes) = std::fs::read(&path) {
                bytes.hash(hasher);
                any = true;
            }
        }
    }
    if include_sources {
        any |= hash_sources(dir, hasher, 0);
    }
    any
}

/// Cheap source-tree signature: path, size and mtime — enough to notice edits
/// without reading every file.
fn hash_sources(dir: &Path, hasher: &mut DefaultHasher, depth: usize) -> bool {
    if depth > 8 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    let mut any = false;
    for path in paths {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name.starts_with('.') || matches!(name, "target" | "node_modules" | "vendor" | "dist" | "build") {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            any |= hash_sources(&path, hasher, depth + 1);
        } else if meta.is_file() {
            name.hash(hasher);
            meta.len().hash(hasher);
            if let Ok(modified) = meta.modified() {
                if let Ok(since) = modified.duration_since(std::time::UNIX_EPOCH) {
                    since.as_secs().hash(hasher);
                }
            }
            any = true;
        }
    }
    any
}

/// Fingerprint of everything that determines a project's report inputs.
pub fn fingerprint(project: &Path, include_sources: bool) -> String {
    let mut hasher = DefaultHasher::new();
    let any = hash_dir(project, &mut hasher, include_sources);
    if !any {
        // Nothing to key on: never claim a hit for an unknown layout.
        return String::new();
    }
    format!("{:016x}", hasher.finish())
}

impl State {
    /// Load state from `path`; a missing or corrupt file starts empty (a stale
    /// or broken state must never abort a scan).
    pub fn load(path: &Path) -> State {
        let entries = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<File>(&s).ok())
            .filter(|f| f.format == FORMAT)
            .map(|f| f.entries)
            .unwrap_or_default();
        State {
            path: path.to_path_buf(),
            entries,
            dirty: false,
            hits: 0,
            misses: 0,
        }
    }

    pub fn hits(&self) -> usize {
        self.hits
    }

    pub fn misses(&self) -> usize {
        self.misses
    }

    /// Report for `project` when the stored key matches, else `None`.
    pub fn get(&mut self, project: &Path, key: &str) -> Option<Report> {
        if key.is_empty() {
            self.misses += 1;
            return None;
        }
        let path_key = project.display().to_string();
        let hit = self
            .entries
            .get(&path_key)
            .filter(|e| e.key == key)
            .and_then(|e| crate::scan::report_from_json(&e.report));
        match hit {
            Some(report) => {
                self.hits += 1;
                Some(report)
            }
            None => {
                self.misses += 1;
                None
            }
        }
    }

    /// Remember a freshly produced report.
    pub fn put(&mut self, project: &Path, key: String, report: &Report) {
        self.entries.insert(
            project.display().to_string(),
            Entry {
                key,
                report: scan::to_json(report),
            },
        );
        self.dirty = true;
    }

    /// Write the state back (only when something changed).
    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        let file = File {
            format: FORMAT,
            entries: self.entries.clone(),
        };
        let Ok(json) = serde_json::to_string_pretty(&file) else {
            return;
        };
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // Atomic-ish replace: write a sibling temp file, then rename over.
        let tmp = self.path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
        self.dirty = false;
    }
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

    #[test]
    fn fingerprint_changes_with_manifest_and_sources() {
        let root = tmp("fp");
        let proj = root.join("p");
        project(&proj);

        let a = fingerprint(&proj, false);
        assert!(!a.is_empty());
        // Stable across calls.
        assert_eq!(a, fingerprint(&proj, false));

        // Editing the manifest changes it.
        std::fs::write(proj.join("Cargo.toml"), "[package]\nname = \"y\"\n").unwrap();
        let b = fingerprint(&proj, false);
        assert_ne!(a, b);

        // Source edits are only visible with include_sources.
        let manifests_only = fingerprint(&proj, false);
        let with_sources_before = fingerprint(&proj, true);
        std::fs::write(proj.join("src/main.rs"), "fn main() { let _ = 1; }\n").unwrap();
        assert_eq!(manifests_only, fingerprint(&proj, false));
        assert_ne!(with_sources_before, fingerprint(&proj, true));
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
    }

    #[test]
    fn roundtrip_hit_miss_and_save() {
        let root = tmp("rt");
        let proj = root.join("p");
        project(&proj);
        let state_file = root.join("state.json");

        let report = Report {
            project: proj.display().to_string(),
            total: 3,
            outdated: Vec::new(),
            security: Vec::new(),
            errors: 0,
            security_errors: 0,
            timed_out: false,
            unused: Vec::new(),
        };

        let key = fingerprint(&proj, false);
        let mut state = State::load(&state_file);
        assert!(state.get(&proj, &key).is_none(), "empty state must miss");
        state.put(&proj, key.clone(), &report);
        state.save();

        // A fresh load sees the entry.
        let mut state2 = State::load(&state_file);
        let hit = state2.get(&proj, &key).expect("hit after save");
        assert_eq!(hit.total, 3);
        assert_eq!(hit.project, report.project);

        // A different key misses.
        assert!(state2.get(&proj, "deadbeef").is_none());
        // An unknown project misses.
        assert!(state2.get(&root.join("other"), &key).is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_state_is_ignored() {
        let root = tmp("corrupt");
        let state_file = root.join("state.json");
        std::fs::write(&state_file, "{not json").unwrap();
        let mut state = State::load(&state_file);
        assert!(state.get(&root, "abc").is_none());
        // Saving over it works.
        state.put(&root, "abc".to_string(),  &Report {
            project: "x".to_string(),
            total: 0,
            outdated: Vec::new(),
            security: Vec::new(),
            errors: 0,
            security_errors: 0,
            timed_out: false,
            unused: Vec::new(),
        });
        state.save();
        let mut again = State::load(&state_file);
        assert!(again.get(&root, "abc").is_some());
        let _ = std::fs::remove_dir_all(&root);
    }
}
