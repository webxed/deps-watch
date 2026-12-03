//! Orchestration: scan manifests, query registries / OSV / changelogs, with
//! stage-by-stage progress on stderr (CI-friendly).

use crate::changelog;
use crate::manifest;
use crate::model::{Bump, Outdated, SecurityFinding};
use crate::registry;
use crate::security;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

/// Per-worker changelog results: `(outdated index, changelog)`.
type ChangelogSlots = Vec<Mutex<Vec<(usize, Option<String>)>>>;

/// Runtime options for a scan.
#[derive(Default)]
pub struct Options {
    pub changelogs: bool,
    pub security: bool,
    pub transitive: bool,
    pub quiet: bool,
    pub deadline: Option<Instant>,
    /// Per-request network timeout for this scan only (`None` = process default).
    /// Applied per worker thread, so concurrent scans never share it.
    pub timeout_secs: Option<u64>,
}

/// Result of scanning one project.
pub struct Report {
    pub project: String,
    pub total: usize,
    pub outdated: Vec<Outdated>,
    pub security: Vec<SecurityFinding>,
    pub errors: usize,
    pub security_errors: usize,
    pub timed_out: bool,
}

fn workers() -> usize {
    std::thread::available_parallelism()
        .map(|x| x.get())
        .unwrap_or(4)
        .clamp(1, 8)
}

fn past_deadline(deadline: Option<Instant>) -> bool {
    deadline.map(|d| Instant::now() >= d).unwrap_or(false)
}

/// Direct deps plus (optionally) the whole lockfile graph, de-duplicated.
fn security_targets(
    deps: &[crate::model::Dep],
    project: &Path,
    transitive: bool,
) -> Vec<(&'static str, String, String, bool)> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for d in deps {
        if d.current.is_empty() {
            continue;
        }
        let key = (d.ecosystem, d.name.to_lowercase(), d.current.clone());
        if seen.insert(key) {
            out.push((d.ecosystem, d.name.clone(), d.current.clone(), false));
        }
    }
    if transitive {
        for t in manifest::transitive(project) {
            let key = (t.ecosystem, t.name.to_lowercase(), t.version.clone());
            if seen.insert(key) {
                out.push((t.ecosystem, t.name, t.version, true));
            }
        }
    }
    out
}

/// Scan `project`, compare each dependency with its registry's latest version,
/// optionally check security advisories, optionally fetch changelogs.
pub fn run(project: &Path, opts: &Options) -> Report {
    let started = Instant::now();
    let quiet = opts.quiet;
    let log = |s: String| {
        if !quiet {
            eprintln!("{s}");
        }
    };

    log(format!("deps-watch {}", env!("CARGO_PKG_VERSION")));
    log(format!("project: {}", project.display()));

    // Stage 1: manifests.
    let t = Instant::now();
    log("[1/4] scanning manifests...".into());
    let deps = manifest::scan(project);
    let total = deps.len();
    log(format!(
        "      found {total} direct deps in {:.2}s",
        t.elapsed().as_secs_f64()
    ));

    let n = workers();
    let deps_ref = &deps;

    // Stage 2: registry lookups.
    let t = Instant::now();
    log(format!("[2/4] querying registries ({total} deps, {n} workers)..."));
    let done = AtomicUsize::new(0);
    let errors = AtomicUsize::new(0);
    let truncated = std::sync::atomic::AtomicBool::new(false);
    let done_ref = &done;
    let errors_ref = &errors;
    let truncated_ref = &truncated;
    let mut outdated = {
        let slots: Vec<Mutex<Vec<Outdated>>> = (0..n).map(|_| Mutex::new(Vec::new())).collect();
        std::thread::scope(|s| {
            for (ti, slot) in slots.iter().enumerate() {
                s.spawn(move || {
                    crate::http::set_thread_timeout(opts.timeout_secs);
                    for (i, d) in deps_ref.iter().enumerate() {
                        if i % n != ti {
                            continue;
                        }
                        if past_deadline(opts.deadline) {
                            truncated_ref.store(true, Ordering::Relaxed);
                            continue;
                        }
                        let k = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        match registry::query(d.ecosystem, &d.name) {
                            Ok((latest, repo, cached)) => {
                                let tag = if cached { " [cached]" } else { "" };
                                if latest == d.current {
                                    if !quiet {
                                        eprintln!(
                                            "  [{k}/{total}] [{}] {}: {} (up to date){tag}",
                                            d.ecosystem, d.name, d.current
                                        );
                                    }
                                } else {
                                    if !quiet {
                                        eprintln!(
                                            "  [{k}/{total}] [{}] {}: {} -> {}{tag}",
                                            d.ecosystem, d.name, d.current, latest
                                        );
                                    }
                                    slot.lock().unwrap().push(Outdated {
                                        ecosystem: d.ecosystem,
                                        name: d.name.clone(),
                                        current: d.current.clone(),
                                        latest: latest.clone(),
                                        repo,
                                        bump: classify(&d.current, &latest),
                                        changelog: None,
                                    });
                                }
                            }
                            Err(e) => {
                                errors_ref.fetch_add(1, Ordering::Relaxed);
                                if !quiet {
                                    eprintln!(
                                        "  [{k}/{total}] [{}] {}: ERROR {e}",
                                        d.ecosystem, d.name
                                    );
                                }
                            }
                        }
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
    log(format!(
        "      done: {} outdated, {} errors in {:.2}s",
        outdated.len(),
        errors.load(Ordering::Relaxed),
        t.elapsed().as_secs_f64()
    ));

    // Stage 3: security advisories.
    let t = Instant::now();
    let sec_errors = AtomicUsize::new(0);
    let security_findings = if opts.security {
        log("[3/4] checking security advisories (OSV.dev)...".into());
        let targets = security_targets(&deps, project, opts.transitive);
        let total_sec = targets.len();
        let targets_ref = &targets;
        let done = AtomicUsize::new(0);
        let done_ref = &done;
        let sec_errors_ref = &sec_errors;
        let slots: Vec<Mutex<Vec<SecurityFinding>>> =
            (0..n).map(|_| Mutex::new(Vec::new())).collect();
        std::thread::scope(|s| {
            for (ti, slot) in slots.iter().enumerate() {
                s.spawn(move || {
                    crate::http::set_thread_timeout(opts.timeout_secs);
                    for (i, t) in targets_ref.iter().enumerate() {
                        if i % n != ti {
                            continue;
                        }
                        if past_deadline(opts.deadline) {
                            truncated_ref.store(true, Ordering::Relaxed);
                            continue;
                        }
                        let (eco, name, ver, indirect) = t;
                        let k = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        let vulns = match security::query(eco, name, ver) {
                            Ok(v) => v,
                            Err(e) => {
                                sec_errors_ref.fetch_add(1, Ordering::Relaxed);
                                if !quiet {
                                    eprintln!(
                                        "  [{k}/{total_sec}] [{eco}] {name} {ver}: ERROR {e}"
                                    );
                                }
                                continue;
                            }
                        };
                        if !vulns.is_empty() {
                            if !quiet {
                                let tag = if *indirect { " (transitive)" } else { "" };
                                eprintln!(
                                    "  [{k}/{total_sec}] [{eco}] {name} {ver}: {} advisories{tag}",
                                    vulns.len()
                                );
                            }
                            slot.lock().unwrap().push(SecurityFinding {
                                ecosystem: eco,
                                name: name.clone(),
                                current: ver.clone(),
                                indirect: *indirect,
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
        log(format!(
            "      done: {} findings, {} errors in {:.2}s",
            v.len(),
            sec_errors.load(Ordering::Relaxed),
            t.elapsed().as_secs_f64()
        ));
        v
    } else {
        vec![]
    };

    // Stage 4: changelogs for outdated deps.
    let t = Instant::now();
    if opts.changelogs && !outdated.is_empty() {
        let total_od = outdated.len();
        log(format!("[4/4] fetching changelogs for {total_od} outdated deps..."));
        let done = AtomicUsize::new(0);
        let done_ref = &done;
        let od_ref = &outdated;
        let slots: ChangelogSlots = (0..n).map(|_| Mutex::new(Vec::new())).collect();
        std::thread::scope(|s| {
            for (ti, slot) in slots.iter().enumerate() {
                s.spawn(move || {
                    crate::http::set_thread_timeout(opts.timeout_secs);
                    for (i, o) in od_ref.iter().enumerate() {
                        if i % n != ti {
                            continue;
                        }
                        if past_deadline(opts.deadline) {
                            truncated_ref.store(true, Ordering::Relaxed);
                            continue;
                        }
                        let k = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        let cl = o.repo.as_deref().and_then(changelog::fetch);
                        if !quiet {
                            let src = if cl.is_some() { "changelog" } else { "none" };
                            eprintln!("  [{k}/{total_od}] {}: {src}", o.name);
                        }
                        slot.lock().unwrap().push((i, cl));
                    }
                });
            }
        });
        let results: Vec<(usize, Option<String>)> = slots
            .into_iter()
            .flat_map(|m| m.into_inner().unwrap())
            .collect();
        for (i, cl) in results {
            outdated[i].changelog = cl;
        }
        log(format!("      done in {:.2}s", t.elapsed().as_secs_f64()));
    }

    let timed_out = truncated.load(Ordering::Relaxed);
    log(format!(
        "== done in {:.2}s | deps {total} | outdated {} | security {} | errors {} ==",
        started.elapsed().as_secs_f64(),
        outdated.len(),
        security_findings.len(),
        errors.load(Ordering::Relaxed)
    ));

    Report {
        project: project.display().to_string(),
        total,
        outdated,
        security: security_findings,
        errors: errors.load(Ordering::Relaxed),
        security_errors: sec_errors.load(Ordering::Relaxed),
        timed_out,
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
        "errors": report.errors,
        "security_errors": report.security_errors,
        "timed_out": report.timed_out,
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
            "indirect": f.indirect,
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
        "project: {}\nscanned: {} | outdated: {} | security findings: {} | errors: {} | security errors: {}{}\n",
        report.project,
        report.total,
        report.outdated.len(),
        report.security.len(),
        report.errors,
        report.security_errors,
        if report.timed_out { " | TIMED OUT" } else { "" }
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
        let tag = if f.indirect { " (transitive)" } else { "" };
        out.push_str(&format!(
            "  SECURITY [{}] {} {}{}\n",
            f.ecosystem, f.name, f.current, tag
        ));
        for v in &f.vulns {
            let sev = v.severity.as_deref().unwrap_or("");
            out.push_str(&format!("    - {} {}: {}\n", v.id, sev, v.summary));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Vuln;

    #[test]
    fn classify_bumps() {
        assert_eq!(classify("1.0.0", "2.0.0"), Some(Bump::Major));
        assert_eq!(classify("1.0.0", "1.1.0"), Some(Bump::Minor));
        assert_eq!(classify("1.0.0", "1.0.1"), Some(Bump::Patch));
        assert_eq!(classify("1.0.0", "1.0.0"), None);
        assert_eq!(classify("1.0.0", "0.9.0"), None);
    }

    #[test]
    fn classify_pre_1_0_minor_is_major() {
        assert_eq!(classify("0.1.0", "0.2.0"), Some(Bump::Major));
        assert_eq!(classify("0.1.0", "0.1.1"), Some(Bump::Patch));
    }

    #[test]
    fn norm_pads_short_versions() {
        assert_eq!(norm("0.1"), "0.1.0");
        assert_eq!(norm("v2"), "2.0.0");
        assert_eq!(norm("1.2.3"), "1.2.3");
    }

    #[test]
    fn report_json_and_text() {
        let report = Report {
            project: "/p".to_string(),
            total: 2,
            outdated: vec![Outdated {
                ecosystem: "cargo",
                name: "x".to_string(),
                current: "1.0.0".to_string(),
                latest: "2.0.0".to_string(),
                repo: None,
                bump: Some(Bump::Major),
                changelog: None,
            }],
            security: vec![SecurityFinding {
                ecosystem: "cargo",
                name: "y".to_string(),
                current: "1.0.0".to_string(),
                indirect: true,
                vulns: vec![Vuln {
                    id: "RUSTSEC-1".to_string(),
                    summary: "bad".to_string(),
                    aliases: vec![],
                    severity: Some("HIGH".to_string()),
                }],
            }],
            errors: 0,
            security_errors: 1,
            timed_out: false,
        };
        let j = to_json(&report);
        assert_eq!(j["total"], 2);
        assert_eq!(j["security_errors"], 1);
        assert_eq!(j["outdated"][0]["bump"], "major");
        assert_eq!(j["security"][0]["indirect"], true);
        assert_eq!(j["security"][0]["vulns"][0]["id"], "RUSTSEC-1");

        let t = to_text(&report);
        assert!(t.contains("security errors: 1"));
        assert!(t.contains("(transitive)"));
        assert!(t.contains("[cargo] x: 1.0.0 -> 2.0.0 [major]"));
    }
}
