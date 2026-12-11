//! Usage map: where each dependency is actually referenced in the source tree.
//!
//! Idea borrowed from CodeGraph's "references" concept (see README
//! acknowledgements): instead of comparing versions blindly, tell the user
//! whether an upgrade touches any code at all. A dependency with zero
//! references is a safe candidate for removal.
//!
//! Scanning is deliberately lexical: no parsing, no regex crate, and no false
//! "unused" verdict for ecosystems we cannot match reliably (Java), which are
//! reported as "not checked" instead.
//!
//! All limits exist so a scan of a huge repository cannot hang: at most
//! `MAX_FILES` files, `MAX_FILE_BYTES` per file and `MAX_TOTAL_BYTES` overall.

use crate::model::Dep;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Directories that never contain first-party source.
const SKIP_DIRS: &[&str] = &[
    "target",
    "node_modules",
    "vendor",
    ".git",
    ".hg",
    ".svn",
    ".venv",
    "venv",
    "__pycache__",
    "build",
    "dist",
    "out",
    ".dart_tool",
    ".gradle",
    "obj",
    "bin",
    "Pods",
    "coverage",
    ".next",
    ".nuxt",
    ".idea",
    ".vscode",
];

fn collect_paths(entries: impl Iterator<Item = std::io::Result<PathBuf>>) -> (Vec<PathBuf>, bool) {
    let mut paths = Vec::new();
    let mut complete = true;
    for entry in entries {
        match entry {
            Ok(path) => paths.push(path),
            Err(_) => complete = false,
        }
    }
    (paths, complete)
}

const MAX_FILES: usize = 20_000;
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
/// Per-file reference cap, so a generated file cannot dominate the count.
const MAX_REFS_PER_FILE: usize = 1_000;

/// References to one dependency: how many lines mention it, in which files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    pub references: usize,
    pub files: Vec<String>,
}

impl Usage {
    pub fn is_unused(&self) -> bool {
        self.references == 0
    }
}

/// Ecosystems whose imports we can match reliably.
pub fn supported(ecosystem: &str) -> bool {
    matches!(
        ecosystem,
        "cargo" | "pypi" | "npm" | "pub" | "go" | "composer" | "nuget" | "ruby"
    )
}

fn extensions(ecosystem: &str) -> &'static [&'static str] {
    match ecosystem {
        "cargo" => &["rs"],
        "pypi" => &["py", "pyi"],
        "npm" => &["js", "jsx", "ts", "tsx", "mjs", "cjs", "vue", "svelte"],
        "pub" => &["dart"],
        "go" => &["go"],
        "composer" => &["php"],
        "nuget" => &["cs", "fs", "vb"],
        "ruby" => &["rb"],
        _ => &[],
    }
}

/// Collect candidate files, filtered by extension *before* the budget is spent,
/// so unrelated files (assets, logs) can never starve the scan of source files.
///
/// Returns `false` when the walk could not be completed (unreadable directory or
/// budget exhausted) — callers must then treat the map as partial.
fn walk(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>, budget: &mut usize) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let (mut paths, mut complete) = collect_paths(entries.map(|entry| entry.map(|e| e.path())));
    // Deterministic order keeps reports stable across runs and machines.
    paths.sort();
    for path in paths {
        if path.is_dir() {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            if name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            complete &= walk(&path, exts, out, budget);
        } else if path.is_file() {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_lowercase();
            if !exts.contains(&ext.as_str()) {
                continue;
            }
            if *budget == 0 {
                return false;
            }
            out.push(path);
            *budget -= 1;
        }
    }
    complete
}

fn is_ident(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// `name` appears as a standalone identifier (not a prefix of `name_other`).
fn ident_at(line: &str, name: &str) -> bool {
    let mut from = 0;
    while let Some(pos) = line[from..].find(name) {
        let start = from + pos;
        let before_ok = line[..start]
            .chars()
            .next_back()
            .map(|c| !is_ident(c))
            .unwrap_or(true);
        let end = start + name.len();
        let after_ok = line[end..]
            .chars()
            .next()
            .map(|c| !is_ident(c))
            .unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
        from = start + name.len().max(1);
        if from >= line.len() {
            break;
        }
    }
    false
}

/// `name` appears as a quoted module specifier, optionally with a subpath.
fn quoted_at(line: &str, name: &str) -> bool {
    for quote in ['"', '\''] {
        let needle = format!("{quote}{name}");
        let mut from = 0;
        while let Some(pos) = line[from..].find(&needle) {
            let after = from + pos + needle.len();
            let ok = line[after..]
                .chars()
                .next()
                .map(|c| c == quote || c == '/')
                .unwrap_or(false);
            if ok {
                return true;
            }
            from = after;
            if from >= line.len() {
                break;
            }
        }
    }
    false
}

fn starts_with_kw(line: &str, kws: &[&str]) -> bool {
    let t = line.trim_start();
    kws.iter().any(|k| t.starts_with(k))
}

/// Does this source line reference `dep`?
fn line_hits(line: &str, dep: &Dep) -> bool {
    match dep.ecosystem {
        "cargo" => {
            // Crate names use dashes in Cargo.toml but underscores in Rust code
            // (`webpki-roots` → `webpki_roots`), so accept both forms.
            let dashed = dep.name.strip_prefix("r#").unwrap_or(&dep.name);
            let underscored = dashed.replace('-', "_");
            let ident = ident_at(line, dashed) || ident_at(line, &underscored);
            let path =
                line.contains(&format!("{underscored}::")) || line.contains(&format!("{dashed}::"));
            ident && (path || line.contains("use ") || line.contains("extern crate"))
        }
        "pypi" => {
            let ident = dep.name.replace('-', "_").to_lowercase();
            let lower = line.to_lowercase();
            starts_with_kw(&lower, &["import ", "from "])
                && (ident_at(&lower, &ident) || lower.contains(&format!("import {ident},")))
        }
        "npm" => quoted_at(line, &dep.name),
        "pub" => line.contains(&format!("package:{}/", dep.name)),
        "go" => quoted_at(line, &dep.name),
        "composer" => {
            // `vendor/pkg` → `use Vendor\Pkg` / `new Vendor\Pkg\...`.
            // Namespaces drop dashes, so compare with separators normalized away:
            // symfony/http-foundation → "symfonyhttpfoundation".
            let (vendor, pkg) = match dep.name.split_once('/') {
                Some((v, p)) => (v, p),
                None => ("", dep.name.as_str()),
            };
            let needle: String = format!("{vendor}{pkg}")
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect();
            if needle.is_empty() {
                return false;
            }
            let lower = line.to_lowercase();
            if !starts_with_kw(&lower, &["use ", "new ", "extends ", "implements "]) {
                return false;
            }
            let flat: String = lower.chars().filter(|c| c.is_alphanumeric()).collect();
            flat.contains(&needle)
        }
        "nuget" => {
            let lower = line.to_lowercase();
            lower.contains(&format!("using {}", dep.name.to_lowercase()))
        }
        "ruby" => quoted_at(line, &dep.name),
        _ => false,
    }
}

/// Result of a usage scan.
///
/// `complete` is the honesty flag: when it is false the tree was only partially
/// read (budget exhausted, unreadable directory, oversized or non-UTF-8 file), so
/// "zero references" must not be read as "the dependency is unused".
pub struct Scan {
    pub map: HashMap<(String, String), Usage>,
    pub complete: bool,
    /// Files in scope that could not be read, so the caller can report why.
    pub skipped: usize,
}

impl Scan {
    /// An empty, explicitly incomplete result: nothing was readable, so the map
    /// must never drive a verdict.
    pub fn empty() -> Self {
        Scan {
            map: HashMap::new(),
            complete: false,
            skipped: 0,
        }
    }
}

/// Count references to every supported dependency, keyed by `(ecosystem, name)`.
/// Dependencies with zero references are absent from the map.
pub fn scan(project: &Path, deps: &[Dep]) -> Scan {
    let mut result: HashMap<(String, String), Usage> = HashMap::new();
    let wanted: Vec<&Dep> = deps.iter().filter(|d| supported(d.ecosystem)).collect();
    if wanted.is_empty() {
        return Scan {
            map: result,
            complete: true,
            skipped: 0,
        };
    }

    // Only extensions that some wanted ecosystem can appear in.
    let mut exts: Vec<&str> = wanted
        .iter()
        .flat_map(|d| extensions(d.ecosystem).iter().copied())
        .collect();
    exts.sort_unstable();
    exts.dedup();

    let mut files = Vec::new();
    let mut budget = MAX_FILES;
    let mut complete = walk(project, &exts, &mut files, &mut budget);
    let mut skipped = 0usize;

    let mut total_bytes = 0usize;
    for path in files {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_lowercase();
        let here: Vec<&&Dep> = wanted
            .iter()
            .filter(|d| extensions(d.ecosystem).contains(&ext.as_str()))
            .collect();
        if here.is_empty() {
            continue;
        }
        let size = std::fs::metadata(&path)
            .map(|m| m.len())
            .unwrap_or(u64::MAX);
        if size > MAX_FILE_BYTES {
            skipped += 1;
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        total_bytes += text.len();
        if total_bytes > MAX_TOTAL_BYTES {
            complete = false;
            break;
        }
        let rel = path
            .strip_prefix(project)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        for dep in here {
            let mut hits = 0usize;
            for line in text.lines() {
                if hits >= MAX_REFS_PER_FILE {
                    break;
                }
                if line_hits(line, dep) {
                    hits += 1;
                }
            }
            if hits > 0 {
                let entry = result
                    .entry((dep.ecosystem.to_string(), dep.name.clone()))
                    .or_default();
                entry.references += hits;
                entry.files.push(rel.clone());
            }
        }
    }

    for usage in result.values_mut() {
        usage.files.sort();
        usage.files.dedup();
    }
    Scan {
        map: result,
        complete: complete && skipped == 0,
        skipped,
    }
}

/// How an upgrade ripples through the code: which top-level modules reference
/// the dependency and a coarse risk estimate (bump × fan-in).
///
/// This is the "impact" view of the usage map: `files` answers "how much code",
/// `modules` answers "where", `risk` answers "should I look at this first".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Impact {
    pub files: usize,
    pub modules: Vec<String>,
    /// `low` | `medium` | `high`
    pub risk: &'static str,
}

impl Impact {
    /// Compute the impact of bumping a dependency.
    ///
    /// `breaking` is true for a major bump (or a 0.x minor, which the report
    /// already classifies as major). Risk is a ranking aid, not a prediction:
    /// a breaking change touching many modules is worth a review first.
    pub fn new(usage: &Usage, breaking: bool) -> Self {
        let mut modules: Vec<String> = Vec::new();
        for f in &usage.files {
            let top = f.split('/').next().unwrap_or(f).to_string();
            if !modules.contains(&top) {
                modules.push(top);
            }
        }
        modules.sort();
        let risk = if breaking && usage.files.len() >= 3 {
            "high"
        } else if breaking || usage.files.len() >= 5 {
            "medium"
        } else {
            "low"
        };
        Impact {
            files: usage.files.len(),
            modules,
            risk,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_entry_error_makes_walk_incomplete() {
        let entries = vec![
            Ok(PathBuf::from("a.rs")),
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "entry",
            )),
            Ok(PathBuf::from("b.rs")),
        ];
        let (paths, complete) = collect_paths(entries.into_iter());
        assert!(!complete);
        assert_eq!(paths, vec![PathBuf::from("a.rs"), PathBuf::from("b.rs")]);
    }

    fn dep(eco: &'static str, name: &str) -> Dep {
        Dep {
            ecosystem: eco,
            name: name.to_string(),
            current: "1.0.0".to_string(),
            file: "Cargo.toml".to_string(),
            indirect: false,
            dev: None,
            alias: None,
        }
    }

    #[test]
    fn ident_matching_respects_boundaries() {
        assert!(ident_at("use serde::Serialize;", "serde"));
        assert!(!ident_at("use serde_json::Value;", "serde"));
        assert!(ident_at("serialize(serde)", "serde"));
        assert!(!ident_at("myserde_thing", "serde"));
    }

    #[test]
    fn quoted_matching_allows_subpaths() {
        assert!(quoted_at("import x from 'lodash';", "lodash"));
        assert!(quoted_at("const x = require(\"lodash/fp\");", "lodash"));
        assert!(!quoted_at("import x from 'lodash-es';", "lodash"));
    }

    #[test]
    fn line_hits_per_ecosystem() {
        assert!(line_hits("use anyhow::Result;", &dep("cargo", "anyhow")));
        assert!(!line_hits("let x = 1;", &dep("cargo", "anyhow")));
        // Cargo.toml dashes map to underscores in Rust code.
        assert!(line_hits(
            "roots.extend(webpki_roots::TLS_SERVER_ROOTS);",
            &dep("cargo", "webpki-roots")
        ));
        assert!(line_hits(
            "use serde_yaml::Value;",
            &dep("cargo", "serde_yaml")
        ));
        assert!(line_hits(
            "from requests.auth import Basic",
            &dep("pypi", "requests")
        ));
        assert!(line_hits("import numpy as np", &dep("pypi", "numpy")));
        assert!(!line_hits("x = 1", &dep("pypi", "numpy")));
        assert!(line_hits(
            "import 'package:flutter/material.dart';",
            &dep("pub", "flutter")
        ));
        assert!(line_hits(
            "using Newtonsoft.Json;",
            &dep("nuget", "Newtonsoft.Json")
        ));
        assert!(!line_hits(
            "use Symfony\\Component\\HttpFoundation\\Request;",
            &dep("composer", "symfony/http-foundation")
        ));
        assert!(line_hits(
            "use Symfony\\HttpFoundation\\Request;",
            &dep("composer", "symfony/http-foundation")
        ));
        assert!(line_hits("require 'rails'", &dep("ruby", "rails")));
        assert!(line_hits(
            "import \"github.com/pkg/errors\"",
            &dep("go", "github.com/pkg/errors")
        ));
    }

    #[test]
    fn scans_project_tree() {
        let root = std::env::temp_dir().join(format!("dw-usage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::write(
            root.join("src/main.rs"),
            "use anyhow::Result;\nuse anyhow::Context;\nfn main() {}\n",
        )
        .unwrap();
        std::fs::write(root.join("target/generated.rs"), "use anyhow::Result;\n").unwrap();
        std::fs::write(
            root.join("src/app.py"),
            "import requests\nprint(requests)\n",
        )
        .unwrap();

        let deps = vec![
            dep("cargo", "anyhow"),
            dep("cargo", "unused-crate"),
            dep("pypi", "requests"),
            dep("java", "guava"),
        ];
        let scan_result = scan(&root, &deps);
        let map = &scan_result.map;

        let anyhow = &map[&("cargo".to_string(), "anyhow".to_string())];
        assert_eq!(anyhow.references, 2);
        assert_eq!(anyhow.files, vec!["src/main.rs".to_string()]);
        // `target/` is skipped, so generated code never counts.
        assert!(!map.contains_key(&("cargo".to_string(), "unused-crate".to_string())));
        assert!(map.contains_key(&("pypi".to_string(), "requests".to_string())));
        assert!(!map.contains_key(&("java".to_string(), "guava".to_string())));

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn impact_ranks_by_bump_and_fan_in() {
        let one = Usage {
            references: 1,
            files: vec!["src/a.rs".to_string()],
        };
        let i = Impact::new(&one, false);
        assert_eq!(i.risk, "low");
        assert_eq!(i.files, 1);
        assert_eq!(i.modules, vec!["src".to_string()]);

        // Breaking change across several modules ranks highest.
        let many = Usage {
            references: 9,
            files: vec![
                "src/a.rs".to_string(),
                "src/b.rs".to_string(),
                "tests/c.rs".to_string(),
            ],
        };
        let i = Impact::new(&many, true);
        assert_eq!(i.risk, "high");
        assert_eq!(i.modules, vec!["src".to_string(), "tests".to_string()]);

        // 3 files without a breaking bump stays low.
        assert_eq!(Impact::new(&many, false).risk, "low");

        // 5+ files without a breaking bump ranks medium.
        let wide = Usage {
            references: 5,
            files: (0..5).map(|n| format!("src/f{n}.rs")).collect(),
        };
        assert_eq!(Impact::new(&wide, false).risk, "medium");
    }

    #[test]
    fn java_is_not_checked() {
        assert!(!supported("java"));
        assert!(!supported("maven"));
        assert!(supported("cargo"));
        assert!(supported("nuget"));
    }

    /// Guard: the ecosystem ids here must match the ones `manifest.rs` emits,
    /// otherwise a whole ecosystem silently drops out of the usage map.
    #[test]
    fn ecosystem_ids_match_manifests() {
        for eco in [
            "cargo", "pypi", "npm", "pub", "go", "composer", "nuget", "ruby",
        ] {
            assert!(
                supported(eco),
                "manifest ecosystem `{eco}` must be supported"
            );
            assert!(!extensions(eco).is_empty(), "no extensions for `{eco}`");
        }
    }
}
