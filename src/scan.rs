//! Orchestration: scan manifests, query registries / OSV in parallel, build the report.

use crate::changelog;
use crate::manifest;
use crate::model::{Bump, Outdated, SecurityFinding};
use crate::registry;
use crate::security;
use std::path::Path;
use std::sync::Mutex;

/// Result of scanning one project.
pub struct Report {
    pub project: String,
    pub total: usize,
    pub outdated: Vec<Outdated>,
    pub security: Vec<SecurityFinding>,
}

/// Scan `project`, compare each dependency with its registry's latest version,
/// and (optionally) look up security advisories for the current versions.
pub fn run(project: &Path, with_changelogs: bool, with_security: bool) -> Report {
    let deps = manifest::scan(project);
    let n = std::thread::available_parallelism()
        .map(|x| x.get())
        .unwrap_or(4)
        .clamp(1, 8);
    let deps_ref = &deps;

    // 1) Registry lookups → outdated dependencies.
    let outdated = {
        let slots: Vec<Mutex<Vec<Outdated>>> = (0..n).map(|_| Mutex::new(Vec::new())).collect();
        std::thread::scope(|s| {
            for (t, slot) in slots.iter().enumerate() {
                s.spawn(move || {
                    for (i, d) in deps_ref.iter().enumerate() {
                        if i % n != t {
                            continue;
                        }
                        let Some((latest, repo)) = registry::query(d.ecosystem, &d.name) else {
                            continue;
                        };
                        if d.current.is_empty() || latest == d.current {
                            continue;
                        }
                        let bump = classify(&d.current, &latest);
                        let changelog = if with_changelogs {
                            repo.as_deref().and_then(changelog::fetch)
                        } else {
                            None
                        };
                        slot.lock().unwrap().push(Outdated {
                            ecosystem: d.ecosystem,
                            name: d.name.clone(),
                            current: d.current.clone(),
                            latest,
                            repo,
                            bump,
                            changelog,
                        });
                    }
                });
            }
        });
        let mut v: Vec<Outdated> = slots
            .into_iter()
            .flat_map(|m| m.into_inner().unwrap())
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name).then(a.ecosystem.cmp(b.ecosystem)));
        v
    };

    // 2) Security advisories (OSV) for the current versions.
    let security = if with_security {
        let slots: Vec<Mutex<Vec<SecurityFinding>>> =
            (0..n).map(|_| Mutex::new(Vec::new())).collect();
        std::thread::scope(|s| {
            for (t, slot) in slots.iter().enumerate() {
                s.spawn(move || {
                    for (i, d) in deps_ref.iter().enumerate() {
                        if i % n != t || d.current.is_empty() {
                            continue;
                        }
                        let vulns = security::query(d.ecosystem, &d.name, &d.current);
                        if !vulns.is_empty() {
                            slot.lock().unwrap().push(SecurityFinding {
                                ecosystem: d.ecosystem,
                                name: d.name.clone(),
                                current: d.current.clone(),
                                vulns,
                            });
                        }
                    }
                });
            }
        });
        let mut v: Vec<SecurityFinding> = slots
            .into_iter()
            .flat_map(|m| m.into_inner().unwrap())
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name).then(a.ecosystem.cmp(b.ecosystem)));
        v
    } else {
        vec![]
    };

    Report {
        project: project.display().to_string(),
        total: deps.len(),
        outdated,
        security,
    }
}

/// SemVer bump classification. Pre-1.0 rules: for `0.x` a minor bump is treated
/// as a major (breaking) change.
fn classify(current: &str, latest: &str) -> Option<Bump> {
    let c = semver::Version::parse(&norm(current)).ok()?;
    let l = semver::Version::parse(&norm(latest)).ok()?;
    if l <= c {
        return None;
    }
    if c.major == 0 && l.major == 0 {
        if l.minor > c.minor {
            Some(Bump::Major)
        } else if l.patch > c.patch {
            Some(Bump::Patch)
        } else {
            None
        }
    } else if l.major > c.major {
        Some(Bump::Major)
    } else if l.minor > c.minor {
        Some(Bump::Minor)
    } else if l.patch > c.patch {
        Some(Bump::Patch)
    } else {
        None
    }
}

fn norm(v: &str) -> String {
    let v = v.trim().trim_start_matches('v');
    let parts: Vec<&str> = v.split('.').collect();
    match parts.len() {
        1 => format!("{}.0.0", parts[0]),
        2 => format!("{}.{}.0", parts[0], parts[1]),
        _ => v.to_string(),
    }
}

/// Machine-readable report (the shape agents consume).
pub fn to_json(report: &Report) -> serde_json::Value {
    serde_json::json!({
        "project": report.project,
        "total": report.total,
        "outdated": report.outdated.iter().map(|o| serde_json::json!({
            "ecosystem": o.ecosystem,
            "name": o.name,
            "current": o.current,
            "latest": o.latest,
            "bump": o.bump.map(|b| b.as_str()),
            "repo": o.repo.as_deref(),
            "changelog": o.changelog.as_deref(),
        })).collect::<Vec<_>>(),
        "security": report.security.iter().map(|f| serde_json::json!({
            "ecosystem": f.ecosystem,
            "name": f.name,
            "current": f.current,
            "vulns": f.vulns.iter().map(|v| serde_json::json!({
                "id": v.id,
                "summary": v.summary,
                "aliases": v.aliases,
                "severity": v.severity.as_deref(),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

/// Human-readable summary.
pub fn to_text(report: &Report) -> String {
    let mut out = format!(
        "project: {}\nscanned: {} | outdated: {} | security findings: {}\n",
        report.project,
        report.total,
        report.outdated.len(),
        report.security.len()
    );
    for o in &report.outdated {
        let bump = o
            .bump
            .map(|b| format!(" [{}]", b.as_str()))
            .unwrap_or_default();
        out.push_str(&format!(
            "  [{}] {}: {} -> {}{}\n",
            o.ecosystem, o.name, o.current, o.latest, bump
        ));
    }
    for f in &report.security {
        out.push_str(&format!(
            "  SECURITY [{}] {} {}\n",
            f.ecosystem, f.name, f.current
        ));
        for v in &f.vulns {
            let sev = v.severity.as_deref().unwrap_or("");
            out.push_str(&format!("    - {} {}: {}\n", v.id, sev, v.summary));
        }
    }
    out
}
