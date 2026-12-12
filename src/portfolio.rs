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
    /// Every direct dependency of the project (not only the outdated ones), so
    /// the aggregate can answer "who shares this package?".
    pub deps: Vec<crate::model::Dep>,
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
            // A project boundary: `manifest::scan` already recurses into it, so
            // descending further would count its dependencies twice. (`root`
            // itself never reaches here: `discover` returns it up front.)
            out.push(dir);
            if out.len() >= MAX_PROJECTS {
                return;
            }
            continue;
        }
        // A nested checkout is a boundary too, even when its top level holds no
        // manifest (solution files, monorepo wrappers). Without this the walk
        // runs straight through the repository and one clone's nested manifests
        // consume the whole budget, hiding every sibling.
        if dir.join(".git").exists() {
            out.push(dir);
            if out.len() >= MAX_PROJECTS {
                return;
            }
            continue;
        }
        walk(&dir, depth + 1, out);
    }
}

/// Project roots under `root` (sorted, capped). `root` itself is included when
/// it is a project.
pub fn discover(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if crate::manifest::is_project_root(root) {
        return vec![root.to_path_buf()];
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
/// Check the portfolio root before scanning: a missing or unreadable path must
/// never look like a successful empty scan.
pub fn validate(root: &Path) -> Result<(), String> {
    if !root.exists() {
        return Err(format!("{}: no such directory", root.display()));
    }
    if !root.is_dir() {
        return Err(format!("{}: not a directory", root.display()));
    }
    std::fs::read_dir(root)
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", root.display()))
}

pub fn run(root: &Path, opts: &Options, mut state: Option<&mut crate::state::State>) -> Vec<Entry> {
    let sig = crate::state::options_signature(opts);
    discover(root)
        .into_iter()
        .map(|p| {
            // One fingerprint per project, reused for both the cache lookup and
            // the store, so an uncached project is not walked and hashed twice.
            let key = crate::state::fingerprint(&p).map(|fp| format!("{sig}:{fp}"));
            let cached = state
                .as_deref_mut()
                .and_then(|st| st.get(&p, key.as_deref()?));
            // Local manifest parse: cheap, and independent of the report cache.
            let deps = crate::manifest::scan(&p);
            let report = match cached {
                Some(report) => report,
                None => {
                    let report = scan::run(&p, opts);
                    if let (Some(st), Some(key)) = (state.as_deref_mut(), key)
                        && !st.put(&p, key, &report)
                        && !opts.quiet
                    {
                        eprintln!("incremental: report not stored: {}", p.display());
                    }
                    report
                }
            };
            Entry { report, deps }
        })
        .collect()
}

/// A dependency shared by at least two projects, with the versions in use.
#[derive(Default)]
struct Shared {
    versions: BTreeMap<String, Vec<String>>,
}

/// `(ecosystem, name)` → versions per project, over **all** direct deps.
///
/// Up-to-date dependencies count too: "which projects share serde?" is a
/// different question from "which projects are behind", and answering it from
/// `outdated` alone silently dropped every healthy package.
fn shared(entries: &[Entry]) -> BTreeMap<(String, String), Shared> {
    let mut map: BTreeMap<(String, String), Shared> = BTreeMap::new();
    for e in entries {
        let mut seen: Vec<(String, String, String)> = Vec::new();
        for dep in &e.deps {
            let row = (
                dep.ecosystem.to_string(),
                dep.name.clone(),
                dep.current.clone(),
            );
            if !seen.contains(&row) {
                seen.push(row);
            }
        }
        for (ecosystem, name, current) in seen {
            let slot = map.entry((ecosystem, name)).or_default();
            slot.versions
                .entry(current)
                .or_default()
                .push(e.report.project.clone());
        }
    }
    // Keep only deps that really appear in 2+ distinct projects.
    map.retain(|_, s| {
        let mut projects: Vec<&String> = s.versions.values().flatten().collect();
        projects.sort();
        projects.dedup();
        projects.len() >= 2
    });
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

/// One advisory seen across the portfolio, with the projects it affects.
struct VulnAgg {
    ecosystem: String,
    package: String,
    advisory: String,
    severity: Option<String>,
    summary: String,
    projects: Vec<String>,
}

/// Union of security findings across projects, keyed by finding `fingerprint`
/// (ecosystem:package:canonical-advisory), so the same advisory on the same
/// package collapses across projects and versions.
fn vuln_union(entries: &[Entry]) -> BTreeMap<String, VulnAgg> {
    let mut map: BTreeMap<String, VulnAgg> = BTreeMap::new();
    for e in entries {
        for f in &e.report.security {
            for v in &f.vulns {
                let fp = crate::delta::vuln_fingerprint(f.ecosystem, &f.name, v);
                let slot = map.entry(fp).or_insert_with(|| VulnAgg {
                    ecosystem: f.ecosystem.to_string(),
                    package: f.name.clone(),
                    advisory: crate::security::canonical_key_of(v),
                    severity: v.severity.clone(),
                    summary: v.summary.clone(),
                    projects: Vec::new(),
                });
                if !slot.projects.contains(&e.report.project) {
                    slot.projects.push(e.report.project.clone());
                }
            }
        }
    }
    for slot in map.values_mut() {
        slot.projects.sort();
    }
    map
}

/// Machine-readable portfolio report.
pub fn to_json(entries: &[Entry]) -> serde_json::Value {
    let shared_map = shared(entries);
    let union_map = outdated_union(entries);
    let vuln_map = vuln_union(entries);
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
        "vulnerabilities": vuln_map.iter().map(|(fp, v)| {
            serde_json::json!({
                "fingerprint": fp,
                "ecosystem": v.ecosystem,
                "package": v.package,
                "advisory": v.advisory,
                "severity": v.severity,
                "summary": v.summary,
                "projects": v.projects,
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
    let unique_vulns = vuln_union(entries).len();
    out.push_str(&format!(
        "portfolio: {} project(s) | deps {total_deps} | outdated {total_outdated} | advisories {unique_vulns} | errors {total_errors}\n",
        entries.len()
    ));
    for e in entries {
        let r = &e.report;
        let flags = [
            if r.timed_out { " TIMED OUT" } else { "" },
            if !r.unused.is_empty() {
                " HAS-UNUSED"
            } else {
                ""
            },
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
            let mut latest = String::new();
            for (_, _, l) in rows {
                if latest.is_empty() || crate::registry::version_gt(l, &latest) {
                    latest = l.clone();
                }
            }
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

    let vuln_map = vuln_union(entries);
    if !vuln_map.is_empty() {
        out.push_str("\nvulnerabilities across the portfolio:\n");
        for v in vuln_map.values() {
            let sev = v
                .severity
                .as_deref()
                .map(|s| format!(" {s}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "  [{}] {} {}{} — {} project(s): {}\n",
                v.ecosystem,
                v.package,
                v.advisory,
                sev,
                v.projects.len(),
                v.projects.join(", ")
            ));
        }
    }
    out
}

/// Collect outdated entries from every project (used by the CLI `--json` mode
/// when the caller wants per-project detail as well).
pub fn all_outdated(entries: &[Entry]) -> Vec<&Outdated> {
    entries
        .iter()
        .flat_map(|e| e.report.outdated.iter())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dep(ecosystem: &'static str, name: &str, current: &str) -> crate::model::Dep {
        crate::model::Dep {
            ecosystem,
            name: name.to_string(),
            current: current.to_string(),
            file: "manifest".to_string(),
            indirect: false,
            dev: None,
            alias: None,
        }
    }

    fn entry_with(
        project: &str,
        outdated: Vec<(&'static str, &str, &str, &str)>,
        deps: Vec<crate::model::Dep>,
    ) -> Entry {
        Entry {
            deps,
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
                        dev: None,
                        alias: None,
                        repo: None,
                        bump: None,
                        changelog: None,
                        usage: None,
                    })
                    .collect(),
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
            },
        }
    }

    /// Entry whose deps mirror its outdated list (the common case).
    fn entry(project: &str, outdated: Vec<(&'static str, &str, &str, &str)>) -> Entry {
        let deps = outdated
            .iter()
            .map(|(eco, name, current, _)| dep(eco, name, current))
            .collect();
        entry_with(project, outdated, deps)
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
        // The root is itself a project and recursively includes child manifests.
        assert_eq!(found, vec!["".to_string()]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn treats_nested_checkouts_as_boundaries() {
        // A folder of clones: one project per checkout, however deep its
        // manifests run. Without the .git boundary the first clone fills the
        // whole budget and every sibling vanishes from the report.
        let root = std::env::temp_dir().join(format!("dw-portfolio-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in [
            "big/.git",
            "big/nested/deeper",
            "plain/.git",
            "plain/src/app",
        ] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("big/Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(root.join("big/nested/deeper/package.json"), "{}").unwrap();
        // A checkout with no manifest at its top level (solution-style repo).
        std::fs::write(root.join("plain/src/app/app.csproj"), "<Project/>").unwrap();

        let found: Vec<String> = discover(&root)
            .iter()
            .map(|p| {
                p.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(found, vec!["big".to_string(), "plain".to_string()]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn git_file_worktree_is_a_boundary() {
        // `git worktree add` and submodule checkouts keep `.git` as a *file*
        // ("gitdir: ...") instead of a directory; it is a boundary all the same.
        let root =
            std::env::temp_dir().join(format!("dw-portfolio-gitfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["sub/src/deep", "wt/src/deep"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("sub/.git"), "gitdir: ../.git/modules/sub\n").unwrap();
        std::fs::write(root.join("wt/.git"), "gitdir: /elsewhere/worktrees/wt\n").unwrap();
        std::fs::write(root.join("wt/Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(root.join("sub/src/deep/package.json"), "{}").unwrap();
        std::fs::write(root.join("wt/src/deep/package.json"), "{}").unwrap();

        let found: Vec<String> = discover(&root)
            .iter()
            .map(|p| {
                p.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(found, vec!["sub".to_string(), "wt".to_string()]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn shared_and_union_reports() {
        let entries = vec![
            entry(
                "/p1",
                vec![
                    ("cargo", "serde", "1.0.0", "1.1.0"),
                    ("cargo", "anyhow", "1.0.0", "1.0.1"),
                ],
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

        // Up-to-date dependencies count as shared too — this is the case that
        // the old "outdated only" aggregate silently dropped.
        let healthy = vec![
            entry_with("/q1", vec![], vec![dep("cargo", "log", "0.4.20")]),
            entry_with("/q2", vec![], vec![dep("cargo", "log", "0.4.20")]),
        ];
        let j2 = to_json(&healthy);
        let sh2 = j2["shared"].as_array().unwrap();
        assert_eq!(sh2.len(), 1, "an up-to-date shared dep must be reported");
        assert_eq!(sh2[0]["name"], "log");
        assert!(j2["outdated"].as_array().unwrap().is_empty());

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

    fn sec_finding(project: &str, pkg: &str, id: &str, alias: &str) -> Entry {
        Entry {
            deps: Vec::new(),
            report: crate::scan::Report {
                project: project.to_string(),
                total: 0,
                outdated: Vec::new(),
                security: vec![crate::model::SecurityFinding {
                    ecosystem: "cargo",
                    name: pkg.to_string(),
                    current: "1.0.0".to_string(),
                    indirect: false,
                    dev: None,
                    usage: None,
                    path: Vec::new(),
                    paths: Vec::new(),
                    risk: crate::model::Risk::default(),
                    provenance: None,
                    vulns: vec![crate::model::Vuln {
                        id: id.to_string(),
                        summary: "s".to_string(),
                        aliases: vec![alias.to_string()],
                        severity: Some("HIGH".to_string()),
                        fixed: None,
                        published: None,
                        cvss: None,
                        epss: None,
                    }],
                }],
                errors: 0,
                lookup_errors: Vec::new(),
                security_errors: 0,
                security_summary: None,
                timed_out: false,
                unused: Vec::new(),
                usage_complete: true,
                audit: None,
                dependabot: None,
            },
        }
    }

    #[test]
    fn vuln_union_aggregates_across_projects() {
        let a = sec_finding("a", "serde", "GHSA-1", "CVE-1");
        let b = sec_finding("b", "serde", "GHSA-1", "CVE-1");
        let c = sec_finding("c", "tokio", "GHSA-2", "CVE-2");
        let map = vuln_union(&[a, b, c]);
        assert_eq!(map.len(), 2);
        let serde = map.get("cargo:serde:CVE-1").expect("serde advisory");
        assert_eq!(serde.projects, vec!["a".to_string(), "b".to_string()]);
        assert!(map.contains_key("cargo:tokio:CVE-2"));

        let j = to_json(&[sec_finding("a", "serde", "GHSA-1", "CVE-1")]);
        let vulns = j["vulnerabilities"].as_array().unwrap();
        assert_eq!(vulns.len(), 1);
        assert_eq!(vulns[0]["fingerprint"], "cargo:serde:CVE-1");
        assert_eq!(vulns[0]["projects"][0], "a");
    }
}
