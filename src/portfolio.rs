//! Portfolio mode: scan several projects in one run and aggregate the results.
//!
//! Idea from CodeGraph's "graph" concept (see README acknowledgements): instead
//! of looking at one repository, answer portfolio-level questions —
//! "who else is still on log4j 2.14.1?", "which deps are shared by most
//! projects?", "what is the union of outdated versions?".
//!
//! Discovery is breadth-limited and skips build/VCS directories, so pointing it
//! at a workspace root is cheap; each project is then scanned with the same
//! options as a single-project run.

use crate::model::Outdated;
use crate::scan::{self, Options, Report};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Hard cap on discovered projects, so a stray home-directory path cannot run
/// for hours.
const MAX_PROJECTS: usize = 200;
/// Directory depth below the portfolio root.
const MAX_DEPTH: usize = 5;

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
    "dist",
    "build",
    "out",
    ".dart_tool",
    ".gradle",
    "obj",
    "Pods",
    "coverage",
];

/// One project in the portfolio.
pub struct Entry {
    pub report: Report,
}

fn walk(root: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= MAX_PROJECTS || depth > MAX_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    for dir in dirs {
        let name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        if name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
            continue;
        }
        if crate::manifest::is_project_root(&dir) {
            out.push(dir.clone());
            if out.len() >= MAX_PROJECTS {
                return;
            }
        }
        walk(&dir, depth + 1, out);
    }
}

/// Project roots under `root` (sorted, capped). `root` itself is included when
/// it is a project.
pub fn discover(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if crate::manifest::is_project_root(root) {
        out.push(root.to_path_buf());
    }
    walk(root, 0, &mut out);
    out.sort();
    out.dedup();
    out.truncate(MAX_PROJECTS);
    out
}

/// Scan every project under `root`.
///
/// When `state` is given, unchanged projects reuse their stored report instead
/// of being scanned again (incremental mode).
pub fn run(root: &Path, opts: &Options, mut state: Option<&mut crate::state::State>) -> Vec<Entry> {
    let sig = crate::state::options_signature(opts);
    discover(root)
        .into_iter()
        .map(|p| {
            let cached = state.as_deref_mut().and_then(|st| {
                let key = format!("{sig}:{}", crate::state::fingerprint(&p, opts.usage));
                st.get(&p, &key).map(|r| (key, r))
            });
            match cached {
                Some((_, report)) => Entry { report },
                None => {
                    let report = scan::run(&p, opts);
                    if let Some(st) = state.as_deref_mut() {
                        let key = format!("{sig}:{}", crate::state::fingerprint(&p, opts.usage));
                        st.put(&p, key, &report);
                    }
                    Entry { report }
                }
            }
        })
        .collect()
}

/// A dependency shared by at least two projects, with the versions in use.
#[derive(Default)]
struct Shared {
    versions: BTreeMap<String, Vec<String>>,
}

/// `(ecosystem, name)` → versions per project.
fn shared(entries: &[Entry]) -> BTreeMap<(String, String), Shared> {
    let mut map: BTreeMap<(String, String), Shared> = BTreeMap::new();
    for e in entries {
        for o in &e.report.outdated {
            let key = (o.ecosystem.to_string(), o.name.clone());
            let slot = map.entry(key).or_default();
            slot.versions
                .entry(o.current.clone())
                .or_default()
                .push(e.report.project.clone());
        }
    }
    map.retain(|_, s| s.versions.values().map(|v| v.len()).sum::<usize>() >= 2);
    map
}

/// One project's use of an outdated dep: `(project, current, latest)`.
type UseRow = (String, String, String);

/// Union of outdated deps across projects: `(eco, name)` → rows.
type Union = BTreeMap<(String, String), Vec<UseRow>>;

/// Union of outdated deps across projects: `(eco, name)` → projects using it.
fn outdated_union(entries: &[Entry]) -> Union {
    let mut map: Union = BTreeMap::new();
    for e in entries {
        for o in &e.report.outdated {
            let key = (o.ecosystem.to_string(), o.name.clone());
            let row = (
                e.report.project.clone(),
                o.current.clone(),
                o.latest.clone(),
            );
            let slot = map.entry(key).or_default();
            if !slot.contains(&row) {
                slot.push(row);
            }
        }
    }
    for rows in map.values_mut() {
        rows.sort();
    }
    map
}

/// Machine-readable portfolio report.
pub fn to_json(entries: &[Entry]) -> serde_json::Value {
    let shared_map = shared(entries);
    let union_map = outdated_union(entries);
    serde_json::json!({
        "projects": entries.iter().map(|e| {
            let r = &e.report;
            serde_json::json!({
                "project": r.project,
                "total": r.total,
                "outdated": r.outdated.len(),
                "unused": r.unused.len(),
                "security": r.security.len(),
                "errors": r.errors,
                "security_errors": r.security_errors,
                "timed_out": r.timed_out,
            })
        }).collect::<Vec<_>>(),
        "shared": shared_map.iter().map(|((eco, name), s)| {
            serde_json::json!({
                "ecosystem": eco,
                "name": name,
                "versions": s.versions.iter().map(|(version, projects)| {
                    serde_json::json!({
                        "version": version,
                        "projects": projects,
                    })
                }).collect::<Vec<_>>(),
            })
        }).collect::<Vec<_>>(),
        "outdated": union_map.iter().map(|((eco, name), rows)| {
            serde_json::json!({
                "ecosystem": eco,
                "name": name,
                "uses": rows.iter().map(|(project, current, latest)| {
                    serde_json::json!({
                        "project": project,
                        "current": current,
                        "latest": latest,
                    })
                }).collect::<Vec<_>>(),
            })
        }).collect::<Vec<_>>(),
    })
}

/// Human-readable portfolio summary.
pub fn to_text(entries: &[Entry]) -> String {
    if entries.is_empty() {
        return "portfolio: no projects found\n".to_string();
    }
    let mut out = String::new();
    let total_deps: usize = entries.iter().map(|e| e.report.total).sum();
    let total_outdated: usize = entries.iter().map(|e| e.report.outdated.len()).sum();
    let total_errors: usize = entries
        .iter()
        .map(|e| e.report.errors + e.report.security_errors)
        .sum();
    out.push_str(&format!(
        "portfolio: {} project(s) | deps {total_deps} | outdated {total_outdated} | errors {total_errors}\n",
        entries.len()
    ));
    for e in entries {
        let r = &e.report;
        let flags = [
            if r.timed_out { " TIMED OUT" } else { "" },
            if !r.unused.is_empty() { " HAS-UNUSED" } else { "" },
        ]
        .concat();
        out.push_str(&format!(
            "  {} — deps {} | outdated {} | security {} | errors {}{}\n",
            r.project,
            r.total,
            r.outdated.len(),
            r.security.len(),
            r.errors + r.security_errors,
            flags
        ));
    }

    let union_map = outdated_union(entries);
    if !union_map.is_empty() {
        out.push_str("\noutdated across the portfolio:\n");
        for ((eco, name), rows) in &union_map {
            let projects = rows.len();
            let latest = rows
                .iter()
                .map(|(_, _, l)| l.clone())
                .max()
                .unwrap_or_default();
            out.push_str(&format!(
                "  [{eco}] {name}: {projects} project(s) behind, latest {latest}\n"
            ));
        }
    }

    let shared_map = shared(entries);
    if !shared_map.is_empty() {
        out.push_str("\nshared dependencies (same dep in 2+ projects):\n");
        for ((eco, name), s) in &shared_map {
            let mut parts = Vec::new();
            for (version, projects) in &s.versions {
                parts.push(format!("{version} ×{}", projects.len()));
            }
            out.push_str(&format!("  [{eco}] {name}: {}\n", parts.join(", ")));
        }
    }
    out
}

/// Collect outdated entries from every project (used by the CLI `--json` mode
/// when the caller wants per-project detail as well).
pub fn all_outdated(entries: &[Entry]) -> Vec<&Outdated> {
    entries.iter().flat_map(|e| e.report.outdated.iter()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(project: &str, outdated: Vec<(&'static str, &str, &str, &str)>) -> Entry {
        Entry {
            report: crate::scan::Report {
                project: project.to_string(),
                total: outdated.len(),
                outdated: outdated
                    .into_iter()
                    .map(|(eco, name, current, latest)| Outdated {
                        ecosystem: eco,
                        name: name.to_string(),
                        current: current.to_string(),
                        latest: latest.to_string(),
                        repo: None,
                        bump: None,
                        changelog: None,
                        usage: None,
                    })
                    .collect(),
                security: Vec::new(),
                errors: 0,
                security_errors: 0,
                timed_out: false,
                unused: Vec::new(),
            },
        }
    }

    #[test]
    fn discovers_nested_projects_and_skips_build_dirs() {
        let root = std::env::temp_dir().join(format!("dw-portfolio-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["a", "a/sub", "node_modules/skip", "target/skip2"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("Cargo.toml"), "[package]\nname=\"root\"\n").unwrap();
        std::fs::write(root.join("a/package.json"), "{\"name\":\"a\"}").unwrap();
        std::fs::write(root.join("a/sub/go.mod"), "module x\n").unwrap();
        std::fs::write(root.join("node_modules/skip/package.json"), "{}").unwrap();
        std::fs::write(root.join("target/skip2/Cargo.toml"), "[package]\n").unwrap();

        let found: Vec<String> = discover(&root)
            .iter()
            .map(|p| {
                p.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(found, vec!["".to_string(), "a".to_string(), "a/sub".to_string()]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn shared_and_union_reports() {
        let entries = vec![
            entry(
                "/p1",
                vec![("cargo", "serde", "1.0.0", "1.1.0"), ("cargo", "anyhow", "1.0.0", "1.0.1")],
            ),
            entry("/p2", vec![("cargo", "serde", "1.0.0", "1.1.0")]),
            entry("/p3", vec![("cargo", "serde", "0.9.0", "1.1.0")]),
        ];
        let j = to_json(&entries);
        assert_eq!(j["projects"].as_array().unwrap().len(), 3);

        // serde is shared by 3 projects in two versions; anyhow by one.
        let sh = j["shared"].as_array().unwrap();
        assert_eq!(sh.len(), 1);
        assert_eq!(sh[0]["name"], "serde");
        assert_eq!(sh[0]["versions"].as_array().unwrap().len(), 2);

        // Outdated union covers everything with a per-project breakdown.
        let un = j["outdated"].as_array().unwrap();
        assert_eq!(un.len(), 2);
        let serde = un.iter().find(|u| u["name"] == "serde").unwrap();
        assert_eq!(serde["uses"].as_array().unwrap().len(), 3);

        let t = to_text(&entries);
        assert!(t.contains("portfolio: 3 project(s)"));
        assert!(t.contains("shared dependencies"));
        assert!(t.contains("[cargo] serde"));
        assert!(t.contains("/p1"));
    }

    #[test]
    fn empty_portfolio_is_not_an_error() {
        let t = to_text(&[]);
        assert!(t.contains("no projects found"));
    }
}
