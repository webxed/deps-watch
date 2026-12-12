//! Orchestration: scan manifests, query registries / OSV / changelogs, with
//! stage-by-stage progress on stderr (CI-friendly).

use crate::changelog;
use crate::manifest;
use crate::model::{Bump, Outdated, SecurityFinding};
use crate::registry;
use crate::security;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

/// Per-worker changelog results: `(outdated index, changelog)`.
type ChangelogSlots = Vec<Mutex<Vec<(usize, Option<String>)>>>;

/// Stage progress callback `(stage, done, total)`, safe to call from the scan's
/// worker threads.
pub type ProgressHook = dyn Fn(&str, usize, usize) + Send + Sync;

/// Runtime options for a scan.
#[derive(Default)]
pub struct Options {
    pub changelogs: bool,
    pub security: bool,
    pub transitive: bool,
    pub quiet: bool,
    pub deadline: Option<Instant>,
    /// Count source references per dependency (`--usage`).
    pub usage: bool,
    /// Consolidated audit (`--audit`): advisories, yanked/deprecated, licenses.
    pub audit: bool,
    /// `--production-only`: drop confirmed dev-only packages from the report
    /// and the `--fail-on-*` gates (unknown-role packages are kept).
    pub production_only: bool,
    /// Honour `.github/dependabot.yml` (`--respect-dependabot`): keep only
    /// manifests in its directories, drop updates its `ignore` rules suppress,
    /// and keep only `allow`ed updates actionable.
    pub respect_dependabot: bool,
    /// License identifiers to deny in the audit (`--deny-license`).
    pub deny_license: Vec<String>,
    /// License allow-list (`--allow-license`): anything not matching is flagged.
    pub allow_license: Vec<String>,
    /// EPSS enrichment (`--epss`): attach FIRST.org exploitation estimates.
    pub epss: bool,
    /// Per-request network timeout for this scan only (`None` = process default).
    /// Applied per worker thread, so concurrent scans never share it.
    pub timeout_secs: Option<u64>,
    /// Cooperative cancellation (MCP `notifications/cancelled`): checked before
    /// every network item; when set, the scan returns its partial result early.
    pub cancel: Option<Arc<AtomicBool>>,
    /// Stage progress hook `(stage, done, total)` for MCP `notifications/progress`.
    pub progress: Option<Arc<ProgressHook>>,
}

impl Options {
    /// OSV advisories are needed whenever they are requested directly
    /// (`--security`) or as part of the consolidated audit (`--audit`).
    /// Enforcing the implication here keeps library callers honest, not just
    /// the CLI.
    pub fn security_enabled(&self) -> bool {
        self.security || self.audit
    }
}

/// What the security stage actually established for each scanned target.
///
/// The `security` list only names packages that have advisories, so before this
/// summary a package that was never checked looked the same as a clean one.
/// `safe + vulnerable + unknown + skipped == targets`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SecuritySummary {
    pub targets: usize,
    pub safe: usize,
    pub vulnerable: usize,
    pub unknown: usize,
    pub skipped: usize,
    pub truncated: bool,
    /// Targets by production/development role. `--production-only` keeps only
    /// production and unknown targets, so `development` is 0 in that mode.
    pub production: usize,
    pub development: usize,
    pub role_unknown: usize,
}

impl SecuritySummary {
    /// Targets that were not conclusively checked: the lookup failed or the
    /// deadline skipped it. These must never be read as "safe".
    pub fn unchecked(&self) -> usize {
        self.unknown + self.skipped
    }
}

/// Result of scanning one project.
/// A registry lookup that failed, so the dependency is missing from `outdated`
/// (and from the security targets built from registry data). `errors` counts
/// these; this list says which ones and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupError {
    pub ecosystem: String,
    pub name: String,
    pub reason: String,
    /// `error` (lookup failed), `unknown` (published but no version) or
    /// `skipped` (a local dependency, never queried).
    pub status: String,
    /// `local` when the spec points at the filesystem (`file:`, `link:`,
    /// `workspace:`, `portal:` or a path) and no registry was queried. Absent
    /// for real registry lookups.
    pub source: Option<String>,
}

#[derive(Clone)]
pub struct Report {
    pub project: String,
    pub total: usize,
    pub outdated: Vec<Outdated>,
    pub security: Vec<SecurityFinding>,
    pub errors: usize,
    /// One entry per failed registry lookup (`errors` is its length), so a
    /// partial scan says which packages are missing instead of only a count.
    pub lookup_errors: Vec<LookupError>,
    pub security_errors: usize,
    /// Per-target breakdown of the security stage (`None` when it did not run).
    pub security_summary: Option<SecuritySummary>,
    pub timed_out: bool,
    /// Declared deps with zero source references (`--usage` only).
    pub unused: Vec<crate::model::UnusedDep>,
    /// False when the usage scan could not read the whole tree, so `unused` is
    /// a hint rather than a verdict. Always true when `--usage` is off.
    pub usage_complete: bool,
    /// Consolidated audit (`--audit`), `None` when the flag is off.
    pub audit: Option<crate::audit::Report>,
    /// Dependabot policy actually applied (`--respect-dependabot`), `None`
    /// when the flag is off or no config was found.
    pub dependabot: Option<crate::dependabot::Applied>,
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

fn cancelled(cancel: Option<&Arc<AtomicBool>>) -> bool {
    cancel
        .map(|flag| flag.load(Ordering::Relaxed))
        .unwrap_or(false)
}

/// Registry-work priority for one dependency: higher runs first.
///
/// A dependency with a known advisory (found by the security pass that runs
/// before registry metadata) outranks a direct one, which outranks an indirect
/// declaration. Workers consume each host queue front-to-back, so a `--max-time`
/// cut then keeps the version findings that matter instead of the ones that
/// happen to sort first by name.
fn dep_priority(
    dep: &crate::model::Dep,
    vulnerable: &std::collections::HashSet<(&'static str, String, String)>,
) -> u8 {
    let key = (dep.ecosystem, dep.name.to_lowercase(), dep.current.clone());
    if vulnerable.contains(&key) {
        2
    } else if dep.indirect {
        0
    } else {
        1
    }
}

/// Priority-ordered, host-grouped registry work queue shared by the worker pool.
///
/// Each host keeps its own deque in priority order, so a worker that stays on one
/// host preserves host affinity while draining it. Unlike a static split, a
/// worker whose host runs dry takes the next item from the busiest host that
/// still has work — work-stealing — so a slow registry cannot leave its
/// neighbours idle. Within a host, items are ordered by `priority` (highest
/// first, declaration order preserved on ties) and a deadline truncates the
/// least important lookups first.
struct WorkQueue {
    /// One priority-ordered deque of dependency indices per host.
    hosts: Vec<std::collections::VecDeque<usize>>,
    /// Dependencies popped by a worker but not yet finished, across all workers.
    in_flight: usize,
}

impl WorkQueue {
    fn new(deps: &[crate::model::Dep], priority: &[u8]) -> Self {
        let mut buckets: Vec<(&'static str, Vec<usize>)> = Vec::new();
        for (i, d) in deps.iter().enumerate() {
            match buckets.iter_mut().find(|(eco, _)| *eco == d.ecosystem) {
                Some((_, list)) => list.push(i),
                None => buckets.push((d.ecosystem, vec![i])),
            }
        }
        for (_, list) in &mut buckets {
            // Stable sort: highest priority first, ties in declaration order. A
            // missing priority (tests pass `&[]`) is treated as zero.
            list.sort_by(|a, b| {
                let pa = priority.get(*a).copied().unwrap_or(0);
                let pb = priority.get(*b).copied().unwrap_or(0);
                pb.cmp(&pa)
            });
        }
        // Largest host first so the initial per-worker seeding spreads the pool
        // across distinct registries (`sort_by_key` is stable).
        buckets.sort_by_key(|a| std::cmp::Reverse(a.1.len()));
        Self {
            hosts: buckets.into_iter().map(|(_, v)| v.into()).collect(),
            in_flight: 0,
        }
    }

    /// Pop the next dependency, preferring `current`'s host and otherwise
    /// stealing from the busiest host that still has work. Returns
    /// `(host index, dependency index)`.
    fn pop(&mut self, current: Option<usize>) -> Option<(usize, usize)> {
        if let Some(h) = current
            && let Some(di) = self.hosts.get_mut(h).and_then(|q| q.pop_front())
        {
            return Some((h, di));
        }
        let h = self
            .hosts
            .iter()
            .enumerate()
            .filter(|(_, q)| !q.is_empty())
            .max_by_key(|(_, q)| q.len())
            .map(|(i, _)| i)?;
        let di = self.hosts[h].pop_front().unwrap();
        Some((h, di))
    }
}

/// Reference counts for one dependency.
///
/// `None` means "not checked" (flag off, or the ecosystem is not matchable),
/// while `Some(Usage::default())` means "checked and never referenced".
fn usage_for(
    map: &std::collections::HashMap<(String, String), crate::usage::Usage>,
    enabled: bool,
    dep: &crate::model::Dep,
) -> Option<crate::usage::Usage> {
    if !enabled || !crate::usage::supported(dep.ecosystem) {
        return None;
    }
    Some(
        map.get(&(dep.ecosystem.to_string(), dep.name.clone()))
            .cloned()
            .unwrap_or_default(),
    )
}

/// Direct deps plus (optionally) the whole lockfile graph, de-duplicated.
fn security_targets(
    deps: &[crate::model::Dep],
    graph: &[manifest::TransDep],
) -> Vec<(&'static str, String, String, bool, Option<bool>)> {
    let mut out: Vec<(&'static str, String, String, bool, Option<bool>)> = Vec::new();
    let mut seen: std::collections::HashMap<(&'static str, String, String), usize> =
        std::collections::HashMap::new();
    for d in deps {
        if d.current.is_empty() {
            continue;
        }
        let key = (d.ecosystem, d.name.to_lowercase(), d.current.clone());
        if let Some(&i) = seen.get(&key) {
            out[i].4 = crate::model::merge_dev(out[i].4, d.dev);
        } else {
            seen.insert(key, out.len());
            out.push((d.ecosystem, d.name.clone(), d.current.clone(), false, d.dev));
        }
    }
    for t in graph {
        let key = (t.ecosystem, t.name.to_lowercase(), t.version.clone());
        if let Some(&i) = seen.get(&key) {
            out[i].4 = crate::model::merge_dev(out[i].4, t.dev);
        } else {
            seen.insert(key, out.len());
            out.push((t.ecosystem, t.name.clone(), t.version.clone(), true, t.dev));
        }
    }
    out
}

/// Collapse findings that describe the same package version into one, merging
/// their dependency paths and advisories. The scan queries each
/// `(ecosystem, name, version)` only once, so this is a safety net for reports
/// assembled from several sources: it keeps the first finding's risk and
/// provenance and appends any distinct paths and advisories.
fn dedup_findings(findings: &mut Vec<SecurityFinding>) {
    let mut index: std::collections::HashMap<(&'static str, String, String), usize> =
        std::collections::HashMap::new();
    let mut merged: Vec<SecurityFinding> = Vec::with_capacity(findings.len());
    for mut f in findings.drain(..) {
        if f.path.is_empty() {
            f.path = f.paths.first().cloned().unwrap_or_default();
        }
        if f.paths.is_empty() && !f.path.is_empty() {
            f.paths.push(f.path.clone());
        }
        let key = (f.ecosystem, f.name.to_lowercase(), f.current.clone());
        match index.get(&key) {
            Some(&i) => {
                let existing = &mut merged[i];
                for path in f.paths {
                    if !existing.paths.contains(&path) {
                        existing.paths.push(path);
                    }
                }
                if existing.path.is_empty() {
                    existing.path = existing.paths.first().cloned().unwrap_or_default();
                }
                for vuln in f.vulns {
                    if !existing.vulns.iter().any(|v| v.id == vuln.id) {
                        existing.vulns.push(vuln);
                    }
                }
            }
            None => {
                index.insert(key, merged.len());
                merged.push(f);
            }
        }
    }
    *findings = merged;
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
    let dependabot_cfg = if opts.respect_dependabot {
        let cfg = crate::dependabot::Config::load(project);
        if let Some(cfg) = &cfg {
            for w in &cfg.warnings {
                log(w.clone());
            }
            if cfg.is_empty() {
                log("dependabot.yml: no updates entries, nothing to apply".to_string());
            }
        }
        cfg
    } else {
        None
    };

    // Filter declarations, not merged records: a policy for `/app` must not
    // decide the fate of a root manifest, and a production declaration of a
    // package has to survive when a development one is dropped.
    let mut declarations = 0usize;
    let mut outside = 0usize;
    let deps = manifest::scan_with(project, |d| {
        declarations += 1;
        if opts.production_only && d.dev == Some(true) {
            return false;
        }
        if let Some(cfg) = &dependabot_cfg
            && !cfg.is_empty()
            && !cfg.keep_dep(d.ecosystem, project, &d.file)
        {
            outside += 1;
            return false;
        }
        true
    });
    if let Some(cfg) = &dependabot_cfg
        && !cfg.is_empty()
    {
        log(format!(
            "dependabot.yml: {declarations} declaration(s), {outside} outside configured directories, {} deps kept",
            deps.len()
        ));
    }
    let total = deps.len();
    // Directory of each kept declaration, used to scope Dependabot rules to the
    // manifest they came from (the report record keeps only the coordinates).
    let dep_files: std::collections::HashMap<(&'static str, String, String), &str> = deps
        .iter()
        .map(|d| {
            (
                (d.ecosystem, d.name.to_lowercase(), d.current.clone()),
                d.file.as_str(),
            )
        })
        .collect();
    log(format!(
        "      found {total} direct deps in {:.2}s",
        t.elapsed().as_secs_f64()
    ));

    // Usage map (no network): which deps are actually referenced in the code.
    let usage_scan = if opts.usage {
        let t = Instant::now();
        let scan = crate::usage::scan(project, &deps);
        let checkable = deps
            .iter()
            .filter(|d| crate::usage::supported(d.ecosystem))
            .count();
        let referenced = scan.map.len();
        let unused = checkable.saturating_sub(referenced);
        log(format!(
            "      usage: {referenced} referenced, {unused} not referenced ({:.2}s)",
            t.elapsed().as_secs_f64()
        ));
        if !scan.complete {
            log(format!(
                "      WARNING: usage scan incomplete ({} file(s) unreadable, budget exhausted);                             `unused` is NOT authoritative",
                scan.skipped
            ));
        }
        scan
    } else {
        crate::usage::Scan {
            map: std::collections::HashMap::new(),
            complete: true,
            skipped: 0,
        }
    };
    let usage_map = &usage_scan.map;
    let usage_complete = usage_scan.complete;
    let usage_ref = usage_map;
    let want_usage = opts.usage;
    // Declared deps that no source file references: removal candidates.
    let unused_deps: Vec<crate::model::UnusedDep> = deps
        .iter()
        .filter(|d| crate::usage::supported(d.ecosystem))
        .filter(|d| !usage_map.contains_key(&(d.ecosystem.to_string(), d.name.clone())))
        .map(|d| crate::model::UnusedDep {
            ecosystem: d.ecosystem,
            name: d.name.clone(),
            current: d.current.clone(),
        })
        .collect();

    // The lockfile graph feeds both the security stage and the audit; parse it
    // once. `cargo_all_paths` is every best-effort direct→transitive chain
    // (Cargo only), so one advisory can name all the ways it is pulled in.
    let (mut graph, dep_paths) = if opts.transitive && opts.security_enabled() {
        let graph = match &dependabot_cfg {
            Some(cfg) if !cfg.is_empty() => {
                manifest::transitive_with(project, |t| cfg.keep_dep(t.ecosystem, project, &t.file))
            }
            _ => manifest::transitive(project),
        };
        (graph, manifest::cargo_all_paths(project))
    } else {
        (Vec::new(), std::collections::HashMap::new())
    };
    if opts.production_only {
        graph.retain(|t| t.dev != Some(true));
    }

    // Package origin and checksum for Cargo findings (its lockfile records
    // both). Other ecosystems stay `None` for now.
    let dep_prov = if opts.security_enabled() {
        manifest::cargo_provenance(project)
    } else {
        std::collections::HashMap::new()
    };

    let truncated = std::sync::atomic::AtomicBool::new(false);

    // Stage 2: security advisories (`--audit` implies `--security`).
    //
    // Advisories run before registry metadata so that a `--max-time` cut keeps
    // the highest-value findings: a cut during metadata still leaves the
    // security results — and the deps they implicate — intact.
    let t = Instant::now();
    let sec_errors = AtomicUsize::new(0);
    let security_on = opts.security_enabled() && !cancelled(opts.cancel.as_ref());
    let (security_findings, mut sec_summary) = if security_on {
        log("[2/4] checking security advisories (OSV.dev, batched)...".into());
        let targets = security_targets(&deps, &graph);
        let total_sec = targets.len();
        if let Some(progress) = &opts.progress {
            progress("security", 0, total_sec);
        }
        let mut summary = SecuritySummary {
            targets: total_sec,
            ..SecuritySummary::default()
        };
        for t in &targets {
            match t.4 {
                Some(false) => summary.production += 1,
                Some(true) => summary.development += 1,
                None => summary.role_unknown += 1,
            }
        }
        // The batched layer wants OSV-style (ecosystem, name, version); the
        // `indirect` flag is kept aside for the finding we build below.
        let query: Vec<(&'static str, String, String)> = targets
            .iter()
            .map(|t| (t.0, t.1.clone(), t.2.clone()))
            .collect();
        let mut findings: Vec<SecurityFinding> = Vec::new();
        for (i, (outcome, (eco, name, ver, indirect, dev))) in
            security::query_many(&query, opts.timeout_secs, opts.deadline)
                .into_iter()
                .zip(targets)
                .enumerate()
        {
            let k = i + 1;
            match outcome {
                security::Outcome::Vulns(vulns) if !vulns.is_empty() => {
                    summary.vulnerable += 1;
                    if !quiet {
                        let tag = if indirect { " (transitive)" } else { "" };
                        eprintln!(
                            "  [{k}/{total_sec}] [{eco}] {name} {ver}: {} advisories{tag}",
                            vulns.len()
                        );
                    }
                    let usage = if indirect {
                        None
                    } else {
                        deps.iter()
                            .find(|d| d.ecosystem == eco && d.name == name)
                            .and_then(|d| usage_for(usage_ref, want_usage, d))
                    };
                    let paths = if indirect && eco == "cargo" {
                        dep_paths
                            .get(&(name.to_lowercase(), ver.clone()))
                            .cloned()
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    // The stored single path stays the primary (first) one, so
                    // existing consumers of `path` keep their answer.
                    let path = paths.first().cloned().unwrap_or_default();
                    let provenance = if eco == "cargo" {
                        dep_prov.get(&(name.to_lowercase(), ver.clone())).map(
                            |(source, checksum)| crate::model::Provenance {
                                source: Some(source.clone()),
                                checksum: checksum.clone(),
                                changed: None,
                            },
                        )
                    } else {
                        None
                    };
                    let mut finding = SecurityFinding {
                        ecosystem: eco,
                        name,
                        current: ver,
                        indirect,
                        dev,
                        vulns,
                        usage,
                        path,
                        paths,
                        risk: crate::model::Risk::default(),
                        provenance,
                    };
                    finding.risk = crate::risk::assess(&finding);
                    findings.push(finding);
                }
                security::Outcome::Vulns(_) => {
                    summary.safe += 1;
                }
                security::Outcome::Error(e) => {
                    summary.unknown += 1;
                    sec_errors.fetch_add(1, Ordering::Relaxed);
                    if !quiet {
                        eprintln!("  [{k}/{total_sec}] [{eco}] {name} {ver}: ERROR {e}");
                    }
                }
                security::Outcome::Skipped => {
                    summary.skipped += 1;
                    truncated.store(true, Ordering::Relaxed);
                }
            }
        }
        dedup_findings(&mut findings);
        if opts.epss && !findings.is_empty() {
            let started = Instant::now();
            let failed = crate::epss::enrich(&mut findings, opts.timeout_secs);
            if failed > 0 {
                sec_errors.fetch_add(failed, Ordering::Relaxed);
            }
            if !quiet {
                let scored = findings
                    .iter()
                    .flat_map(|f| f.vulns.iter())
                    .filter(|v| v.epss.is_some())
                    .count();
                eprintln!(
                    "      epss: {scored} advisory CVE(s) scored in {:.2}s",
                    started.elapsed().as_secs_f64()
                );
            }
        }
        findings.sort_by(|a, b| a.name.cmp(&b.name).then(a.ecosystem.cmp(b.ecosystem)));
        log(format!(
            "      done: {} findings, {} errors in {:.2}s",
            findings.len(),
            sec_errors.load(Ordering::Relaxed),
            t.elapsed().as_secs_f64()
        ));
        if let Some(progress) = &opts.progress {
            progress("security", total_sec, total_sec);
        }
        (findings, Some(summary))
    } else {
        (vec![], None)
    };

    // Registry-work priority: a dependency with a known advisory goes first,
    // then a direct one, then the rest. On a deadline this keeps the version
    // findings that matter instead of the first ones alphabetically.
    let vulnerable: std::collections::HashSet<(&'static str, String, String)> = security_findings
        .iter()
        .map(|f| (f.ecosystem, f.name.to_lowercase(), f.current.clone()))
        .collect();
    let priority: Vec<u8> = deps.iter().map(|d| dep_priority(d, &vulnerable)).collect();

    let n = workers();
    let deps_ref = &deps;
    // Priority-ordered, host-grouped work queue shared by the pool. Each worker
    // drains one host at a time (host affinity) and steals from the busiest host
    // that still has work when its own runs dry, so one slow registry cannot
    // leave its neighbours idle.
    let work = WorkQueue::new(&deps, &priority);
    let host_count = work.hosts.len();
    for q in &work.hosts {
        if !q.is_empty() {
            crate::metrics::note_batch(q.len());
        }
    }
    let queue = Mutex::new(work);
    let queue_ref = &queue;

    // Stage 3: registry lookups.
    let t = Instant::now();
    log(format!(
        "[3/4] querying registries ({total} deps, {n} workers)..."
    ));
    let done = AtomicUsize::new(0);
    let errors = AtomicUsize::new(0);
    let lookup_errors: Mutex<Vec<LookupError>> = Mutex::new(Vec::new());
    let done_ref = &done;
    let errors_ref = &errors;
    let lookup_ref = &lookup_errors;
    let truncated_ref = &truncated;
    // Workers that run out of queue wait on this condvar until the last in-flight
    // request finishes; the wait time is accumulated as idle time.
    let drained = std::sync::Condvar::new();
    let drained_ref = &drained;
    let idle_micros = AtomicU64::new(0);
    let idle_ref = &idle_micros;
    let mut outdated = {
        let slots: Vec<Mutex<Vec<Outdated>>> = (0..n).map(|_| Mutex::new(Vec::new())).collect();
        std::thread::scope(|s| {
            for (ti, slot) in slots.iter().enumerate() {
                // Seed each worker on its own host so distinct registries start
                // in parallel; extra workers start empty and steal immediately.
                let seed = if ti < host_count { Some(ti) } else { None };
                s.spawn(move || {
                    crate::http::set_thread_timeout(opts.timeout_secs);
                    let mut cur = seed;
                    loop {
                        if cancelled(opts.cancel.as_ref()) {
                            break;
                        }
                        // Take the next dependency, waiting for an in-flight request
                        // when the queue is briefly empty. That wait is the idle time
                        // reported as `idle_worker_micros`.
                        let next = {
                            let mut guard = queue_ref.lock().unwrap();
                            loop {
                                if let Some((host, di)) = guard.pop(cur) {
                                    cur = Some(host);
                                    guard.in_flight += 1;
                                    break Some(di);
                                }
                                if guard.in_flight == 0 {
                                    break None;
                                }
                                let waiting = Instant::now();
                                let held = drained_ref.wait(guard).unwrap();
                                idle_ref.fetch_add(
                                    waiting.elapsed().as_micros() as u64,
                                    Ordering::Relaxed,
                                );
                                guard = held;
                            }
                        };
                        let Some(i) = next else {
                            break;
                        };
                        let d = &deps_ref[i];
                        if past_deadline(opts.deadline) {
                            truncated_ref.store(true, Ordering::Relaxed);
                            let mut guard = queue_ref.lock().unwrap();
                            guard.in_flight -= 1;
                            if guard.in_flight == 0 {
                                drained_ref.notify_all();
                            }
                            break;
                        }
                        let k = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        if let Some(progress) = &opts.progress {
                            progress("lookups", k, total);
                        }
                        match registry::query(d.ecosystem, &d.name) {
                            Ok((latest, repo, cached)) => {
                                let tag = if cached { " [cached]" } else { "" };
                                // Only a genuine increase is an update: a different
                                // but older `latest` (a prerelease pin, or a
                                // classifier-style version) must not suggest a
                                // downgrade.
                                if registry::version_gt(&latest, &d.current) {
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
                                        dev: d.dev,
                                        alias: d.alias.clone(),
                                        bump: classify(&d.current, &latest),
                                        changelog: None,
                                        usage: usage_for(usage_ref, want_usage, d),
                                    });
                                } else if !quiet {
                                    eprintln!(
                                        "  [{k}/{total}] [{}] {}: {} (up to date){tag}",
                                        d.ecosystem, d.name, d.current
                                    );
                                }
                            }
                            Err(e) => {
                                let status = if e == registry::NOT_PUBLISHED {
                                    "unknown"
                                } else {
                                    "error"
                                };
                                if status == "error" {
                                    errors_ref.fetch_add(1, Ordering::Relaxed);
                                }
                                lookup_ref.lock().unwrap().push(LookupError {
                                    ecosystem: d.ecosystem.to_string(),
                                    name: d.name.clone(),
                                    reason: e.clone(),
                                    status: status.to_string(),
                                    source: None,
                                });
                                if !quiet {
                                    let label = if status == "error" {
                                        "ERROR"
                                    } else {
                                        "NOT PUBLISHED"
                                    };
                                    eprintln!(
                                        "  [{k}/{total}] [{}] {}: {label} {e}",
                                        d.ecosystem, d.name
                                    );
                                }
                            }
                        }
                        let mut guard = queue_ref.lock().unwrap();
                        guard.in_flight -= 1;
                        if guard.in_flight == 0 {
                            drained_ref.notify_all();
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
    crate::metrics::note_idle_micros(idle_micros.load(Ordering::Relaxed));
    let mut lookup_errors = lookup_errors.into_inner().unwrap();
    // Local npm specs (file:, link:, workspace:, portal:, paths) are never
    // queried; list them as skipped so the report still names them.
    for name in manifest::local_deps(project) {
        lookup_errors.push(LookupError {
            ecosystem: "npm".to_string(),
            name,
            reason: "local dependency (not queried)".to_string(),
            status: "skipped".to_string(),
            source: Some("local".to_string()),
        });
    }
    lookup_errors.sort_by(|a, b| {
        a.ecosystem
            .cmp(&b.ecosystem)
            .then_with(|| a.name.cmp(&b.name))
    });
    log(format!(
        "      done: {} outdated, {} errors in {:.2}s",
        outdated.len(),
        errors.load(Ordering::Relaxed),
        t.elapsed().as_secs_f64()
    ));

    // Stage 4: changelogs for outdated deps.
    let t = Instant::now();
    if opts.changelogs && !outdated.is_empty() && !cancelled(opts.cancel.as_ref()) {
        let total_od = outdated.len();
        log(format!(
            "[4/4] fetching changelogs for {total_od} outdated deps..."
        ));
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
                        if cancelled(opts.cancel.as_ref()) {
                            break;
                        }
                        if past_deadline(opts.deadline) {
                            truncated_ref.store(true, Ordering::Relaxed);
                            continue;
                        }
                        let k = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
                        if let Some(progress) = &opts.progress {
                            progress("changelogs", k, total_od);
                        }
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

    // Stage 5: consolidated audit. `--audit` implies `--security` (the CLI
    // sets it), so the advisories are already in `security_findings`.
    let audit = if opts.audit && !cancelled(opts.cancel.as_ref()) {
        let t = Instant::now();
        let targets = crate::audit::metadata_targets(&deps, &graph);
        log(format!(
            "[audit] {} metadata lookup(s) for yanked/deprecated/license...",
            targets.len()
        ));
        let audit = crate::audit::run(
            &targets,
            &security_findings,
            &opts.deny_license,
            &opts.allow_license,
            opts.timeout_secs,
            opts.deadline,
        );
        log(format!(
            "      done: {} finding(s), {} license(s) checked, {} error(s){} in {:.2}s",
            audit.findings.len(),
            audit.licenses.len(),
            audit.errors,
            if audit.truncated { ", truncated" } else { "" },
            t.elapsed().as_secs_f64()
        ));
        Some(audit)
    } else {
        None
    };

    let timed_out = truncated.load(Ordering::Relaxed);
    if let Some(summary) = &mut sec_summary {
        summary.truncated = timed_out;
    }
    log(format!(
        "== done in {:.2}s | deps {total} | outdated {} | security {} | errors {} ==",
        started.elapsed().as_secs_f64(),
        outdated.len(),
        security_findings.len(),
        errors.load(Ordering::Relaxed)
    ));

    let dependabot = if let Some(cfg) = &dependabot_cfg {
        let mut ignored = Vec::new();
        let mut applied: std::collections::HashSet<(usize, usize)> =
            std::collections::HashSet::new();
        outdated.retain(|o| {
            let file = dep_files
                .get(&(o.ecosystem, o.name.to_lowercase(), o.current.clone()))
                .copied()
                .unwrap_or("");
            match cfg.ignore_reason(
                o.ecosystem,
                project,
                file,
                &o.name,
                o.bump.map(|b| b.as_str()),
                &o.latest,
            ) {
                Some(m) => {
                    if let Some(rule) = m.rule {
                        applied.insert(rule);
                    }
                    ignored.push(crate::dependabot::Ignored {
                        ecosystem: o.ecosystem.to_string(),
                        package: o.name.clone(),
                        reason: m.reason,
                    });
                    false
                }
                None => true,
            }
        });
        Some(crate::dependabot::Applied {
            directories: cfg.directory_count(),
            ignore_rules: cfg.rule_count(),
            applied_rules: applied.len(),
            not_applicable: cfg.not_applicable.clone(),
            ignored,
        })
    } else {
        None
    };

    Report {
        project: project.display().to_string(),
        total,
        outdated,
        security: security_findings,
        errors: errors.load(Ordering::Relaxed),
        lookup_errors,
        security_errors: sec_errors.load(Ordering::Relaxed),
        security_summary: sec_summary,
        timed_out,
        unused: if opts.usage { unused_deps } else { Vec::new() },
        usage_complete: !opts.usage || usage_complete,
        audit,
        dependabot,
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

/// Rebuild a [`Report`] from its JSON form (used by the incremental state file).
///
/// Returns `None` when the document does not have the expected shape, so a
/// stale or hand-edited state file degrades to a full scan instead of a crash.
pub fn report_from_json(v: &serde_json::Value) -> Option<Report> {
    let eco = |s: &serde_json::Value| -> Option<&'static str> {
        Some(match s.as_str()? {
            "cargo" => "cargo",
            "pypi" => "pypi",
            "pub" => "pub",
            "npm" => "npm",
            "go" => "go",
            "composer" => "composer",
            "nuget" => "nuget",
            "ruby" => "ruby",
            "maven" => "maven",
            _ => return None,
        })
    };
    let outdated = v
        .get("outdated")?
        .as_array()?
        .iter()
        .map(|o| {
            let bump = match o.get("bump").and_then(|b| b.as_str()) {
                Some("major") => Some(Bump::Major),
                Some("minor") => Some(Bump::Minor),
                Some("patch") => Some(Bump::Patch),
                _ => None,
            };
            let usage = o
                .get("usage")
                .filter(|u| !u.is_null())
                .map(|u| crate::usage::Usage {
                    references: u.get("references").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                    files: u
                        .get("files")
                        .and_then(|f| f.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            Some(Outdated {
                ecosystem: eco(o.get("ecosystem")?)?,
                name: o.get("name")?.as_str()?.to_string(),
                current: o.get("current")?.as_str()?.to_string(),
                latest: o.get("latest")?.as_str()?.to_string(),
                repo: o.get("repo").and_then(|r| r.as_str()).map(String::from),
                bump,
                changelog: o
                    .get("changelog")
                    .and_then(|c| c.as_str())
                    .map(String::from),
                usage,
                dev: o.get("dev").and_then(|x| x.as_bool()),
                alias: o.get("alias").and_then(|x| x.as_str()).map(String::from),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let security = v
        .get("security")?
        .as_array()?
        .iter()
        .map(|f| {
            let vulns = f
                .get("vulns")?
                .as_array()?
                .iter()
                .map(|x| {
                    Some(crate::model::Vuln {
                        id: x.get("id")?.as_str()?.to_string(),
                        summary: x.get("summary")?.as_str()?.to_string(),
                        aliases: x
                            .get("aliases")
                            .and_then(|a| a.as_array())
                            .map(|a| {
                                a.iter()
                                    .filter_map(|y| y.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        severity: x.get("severity").and_then(|s| s.as_str()).map(String::from),
                        fixed: x.get("fixed").and_then(|s| s.as_str()).map(String::from),
                        published: x
                            .get("published")
                            .and_then(|s| s.as_str())
                            .map(String::from),
                        cvss: x.get("cvss").and_then(|s| s.as_f64()),
                        epss: None,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let usage = f
                .get("usage")
                .filter(|u| !u.is_null())
                .map(|u| crate::usage::Usage {
                    references: u.get("references").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                    files: u
                        .get("files")
                        .and_then(|a| a.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|y| y.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                });
            let path: Vec<String> = f
                .get("path")
                .and_then(|p| p.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            // Older reports predate `paths`; fall back to the single `path`.
            let paths = f
                .get("paths")
                .and_then(|p| p.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| {
                            x.as_array().map(|inner| {
                                inner
                                    .iter()
                                    .filter_map(|y| y.as_str().map(String::from))
                                    .collect::<Vec<_>>()
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_else(|| {
                    if path.is_empty() {
                        Vec::new()
                    } else {
                        vec![path.clone()]
                    }
                });
            let risk = f
                .get("risk")
                .map(|r| crate::model::Risk {
                    score: r.get("score").and_then(|x| x.as_u64()).unwrap_or(0) as u8,
                    level: match r.get("level").and_then(|x| x.as_str()) {
                        Some("critical") => "critical",
                        Some("high") => "high",
                        Some("medium") => "medium",
                        _ => "low",
                    },
                    factors: r
                        .get("factors")
                        .and_then(|a| a.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|y| y.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .unwrap_or_default();
            let provenance =
                f.get("provenance")
                    .filter(|p| !p.is_null())
                    .map(|p| crate::model::Provenance {
                        source: p.get("source").and_then(|x| x.as_str()).map(String::from),
                        checksum: p.get("checksum").and_then(|x| x.as_str()).map(String::from),
                        changed: p.get("changed").and_then(|x| x.as_bool()),
                    });
            Some(SecurityFinding {
                ecosystem: eco(f.get("ecosystem")?)?,
                name: f.get("name")?.as_str()?.to_string(),
                current: f.get("current")?.as_str()?.to_string(),
                indirect: f.get("indirect").and_then(|i| i.as_bool()).unwrap_or(false),
                vulns,
                usage,
                path,
                paths,
                risk,
                provenance,
                dev: f.get("dev").and_then(|x| x.as_bool()),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let unused = v
        .get("unused")?
        .as_array()?
        .iter()
        .map(|u| {
            Some(crate::model::UnusedDep {
                ecosystem: eco(u.get("ecosystem")?)?,
                name: u.get("name")?.as_str()?.to_string(),
                current: u.get("current")?.as_str()?.to_string(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let audit = v
        .get("audit")
        .filter(|a| !a.is_null())
        .and_then(crate::audit::from_json);
    let security_summary =
        v.get("security_summary")
            .filter(|s| !s.is_null())
            .map(|s| SecuritySummary {
                targets: s.get("targets").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                safe: s.get("safe").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                vulnerable: s.get("vulnerable").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                unknown: s.get("unknown").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                skipped: s.get("skipped").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                truncated: s
                    .get("truncated")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false),
                production: s.get("production").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                development: s.get("development").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                role_unknown: s.get("role_unknown").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
            });
    Some(Report {
        project: v.get("project")?.as_str()?.to_string(),
        total: v.get("total")?.as_u64()? as usize,
        outdated,
        security,
        errors: v.get("errors")?.as_u64()? as usize,
        lookup_errors: v
            .get("lookup_errors")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|e| {
                        Some(LookupError {
                            ecosystem: e.get("ecosystem")?.as_str()?.to_string(),
                            name: e.get("name")?.as_str()?.to_string(),
                            reason: e.get("reason")?.as_str()?.to_string(),
                            status: e
                                .get("status")
                                .and_then(|s| s.as_str())
                                .unwrap_or("error")
                                .to_string(),
                            source: e.get("source").and_then(|s| s.as_str()).map(String::from),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        security_errors: v.get("security_errors")?.as_u64()? as usize,
        security_summary,
        timed_out: v
            .get("timed_out")
            .and_then(|t| t.as_bool())
            .unwrap_or(false),
        unused,
        usage_complete: v
            .get("usage_complete")
            .and_then(|t| t.as_bool())
            .unwrap_or(true),
        audit,
        dependabot: v.get("dependabot").filter(|d| !d.is_null()).map(|d| {
            crate::dependabot::Applied {
                directories: d.get("directories").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                ignore_rules: d.get("ignore_rules").and_then(|x| x.as_u64()).unwrap_or(0) as usize,
                applied_rules: d.get("applied_rules").and_then(|x| x.as_u64()).unwrap_or(0)
                    as usize,
                not_applicable: d
                    .get("not_applicable")
                    .and_then(|x| x.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default(),
                ignored: d
                    .get("ignored")
                    .and_then(|x| x.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|i| {
                                Some(crate::dependabot::Ignored {
                                    ecosystem: i
                                        .get("ecosystem")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                    package: i.get("package")?.as_str()?.to_string(),
                                    reason: i.get("reason")?.as_str()?.to_string(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        }),
    })
}

/// Machine-readable report (the shape agents consume).
pub fn to_json(report: &Report) -> serde_json::Value {
    let mut value = serde_json::json!({
        "project": report.project,
        "total": report.total,
        "errors": report.errors,
        "lookup_errors": report.lookup_errors.iter().map(|e| {
            let mut item = serde_json::json!({
                "ecosystem": e.ecosystem,
                "name": e.name,
                "reason": e.reason,
                "status": e.status,
            });
            if let Some(source) = &e.source {
                item["source"] = serde_json::json!(source);
            }
            item
        }).collect::<Vec<_>>(),
        "security_errors": report.security_errors,
        "security_summary": report.security_summary.as_ref().map(|s| serde_json::json!({
            "targets": s.targets,
            "safe": s.safe,
            "vulnerable": s.vulnerable,
            "unknown": s.unknown,
            "skipped": s.skipped,
            "truncated": s.truncated,
            "production": s.production,
            "development": s.development,
            "role_unknown": s.role_unknown,
        })),
        "timed_out": report.timed_out,
        "offline": crate::offline::enabled(),
        "outdated": report.outdated.iter().map(|o| serde_json::json!({
            "ecosystem": o.ecosystem,
            "name": o.name,
            "purl": crate::model::purl(o.ecosystem, &o.name, &o.current),
             "current": o.current,
            "latest": o.latest,
            "bump": o.bump.map(|b| b.as_str()),
            "repo": o.repo.as_deref(),
            "dev": o.dev,
            "alias": o.alias.as_deref(),
            "changelog": o.changelog.as_deref(),
            "usage": o.usage.as_ref().map(|u| serde_json::json!({
                "references": u.references,
                "files": u.files,
                "unused": u.is_unused(),
            })),
            "impact": o.usage.as_ref().filter(|u| !u.is_unused()).map(|u| {
                let i = crate::usage::Impact::new(u, o.bump == Some(Bump::Major));
                serde_json::json!({
                    "files": i.files,
                    "modules": i.modules,
                    "risk": i.risk,
                })
            }),
        })).collect::<Vec<_>>(),
        "usage_complete": report.usage_complete,
        "audit": report.audit.as_ref().map(crate::audit::to_json),
        "unused": report.unused.iter().map(|u| serde_json::json!({
            "ecosystem": u.ecosystem,
            "name": u.name,
            "current": u.current,
        })).collect::<Vec<_>>(),
        "security": report.security.iter().map(|f| serde_json::json!({
            "ecosystem": f.ecosystem,
            "name": f.name,
            "purl": crate::model::purl(f.ecosystem, &f.name, &f.current),
            "current": f.current,
            "indirect": f.indirect,
            "dev": f.dev,
            "usage": f.usage.as_ref().map(|u| serde_json::json!({
                "references": u.references,
                "files": u.files,
            })),
            "path": f.path,
            "paths": f.paths,
            "risk": {
                "score": f.risk.score,
                "level": f.risk.level,
                "factors": f.risk.factors,
            },
            "provenance": f.provenance.as_ref().map(|p| serde_json::json!({
                "source": p.source,
                "checksum": p.checksum,
                "changed": p.changed,
            })),
            "vulns": f.vulns.iter().map(|v| serde_json::json!({
                "fingerprint": crate::delta::vuln_fingerprint(f.ecosystem, &f.name, v),
                "id": v.id,
                "summary": v.summary,
                "aliases": v.aliases,
                "severity": v.severity.as_deref(),
                "severity_normalized": crate::security::normalize_severity(v.severity.as_deref(), v.cvss),
                "cvss": v.cvss,
                "epss": v.epss.map(|e| serde_json::json!({
                    "score": e.score,
                    "percentile": e.percentile,
                })),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    });
    if let Some(d) = &report.dependabot {
        value["dependabot"] = serde_json::json!({
            "applied": true,
            "directories": d.directories,
            "ignore_rules": d.ignore_rules,
            "applied_rules": d.applied_rules,
            "not_applicable": d.not_applicable,
            "ignored": d.ignored.iter().map(|i| serde_json::json!({
                "ecosystem": i.ecosystem,
                "package": i.package,
                "reason": i.reason,
            })).collect::<Vec<_>>(),
        });
    }
    value
}

/// Human-readable summary.
pub fn to_text(report: &Report) -> String {
    let checked_usage =
        report.outdated.iter().any(|o| o.usage.is_some()) || !report.unused.is_empty();
    let unused = report.unused.len();
    let partial = !report.usage_complete;
    let mut out = format!(
        "project: {}\nscanned: {} | outdated: {} | security findings: {} | errors: {} | security errors: {}{}{}\n",
        report.project,
        report.total,
        report.outdated.len(),
        report.security.len(),
        report.errors,
        report.security_errors,
        if checked_usage {
            format!(" | unused: {unused}")
        } else {
            String::new()
        },
        if report.timed_out { " | TIMED OUT" } else { "" }
    );
    // Без манифестов отчёт «0 зависимостей» неотличим от «всё чисто» — говорим об этом явно.
    if report.total == 0 && report.audit.is_none() {
        out.push_str(
            "note: no supported manifests found under the scanned path - nothing to check\n",
        );
    }
    if let Some(d) = &report.dependabot {
        out.push_str(&format!(
            "  dependabot.yml: {} directories, {} ignore rule(s), {} matched, {} update(s) suppressed",
            d.directories,
            d.ignore_rules,
            d.applied_rules,
            d.ignored.len()
        ));
        if !d.not_applicable.is_empty() {
            out.push_str(&format!(
                ", not applicable: {}",
                d.not_applicable.join(", ")
            ));
        }
        out.push('\n');
    }
    // A failed lookup removes the package from every later stage, so name the
    // packages instead of leaving only the `errors` count. Three kinds are
    // listed: real failures, names the registry does not publish, and local
    // dependencies that were never queried.
    if !report.lookup_errors.is_empty() {
        for (status, heading) in [
            (
                "error",
                "failed lookups (absent from `outdated` and security targets):",
            ),
            ("unknown", "not published in this registry (no version):"),
            ("skipped", "local dependencies (not queried):"),
        ] {
            let items: Vec<&LookupError> = report
                .lookup_errors
                .iter()
                .filter(|e| e.status == status)
                .collect();
            if items.is_empty() {
                continue;
            }
            out.push_str(&format!("{heading}\n"));
            for e in items {
                out.push_str(&format!("  [{}] {}: {}\n", e.ecosystem, e.name, e.reason));
            }
        }
    }
    // Human-oriented breakdown so the shape of the problem is visible at a glance.
    if !report.outdated.is_empty() {
        let mut by_bump: BTreeMap<&str, usize> = BTreeMap::new();
        let mut by_eco: BTreeMap<&str, usize> = BTreeMap::new();
        for o in &report.outdated {
            if let Some(b) = o.bump {
                *by_bump.entry(b.as_str()).or_default() += 1;
            }
            *by_eco.entry(o.ecosystem).or_default() += 1;
        }
        if !by_bump.is_empty() {
            let parts: Vec<String> = by_bump.iter().map(|(k, v)| format!("{k} {v}")).collect();
            out.push_str(&format!("  by bump: {}\n", parts.join(" · ")));
        }
        let parts: Vec<String> = by_eco.iter().map(|(k, v)| format!("{k} {v}")).collect();
        out.push_str(&format!("  outdated by ecosystem: {}\n", parts.join(" · ")));
    }
    if !report.security.is_empty() {
        let mut by_sev: BTreeMap<&str, usize> = BTreeMap::new();
        for f in &report.security {
            for v in &f.vulns {
                let sev = v.severity.as_deref().unwrap_or("unknown");
                *by_sev.entry(sev).or_default() += 1;
            }
        }
        let parts: Vec<String> = by_sev.iter().map(|(k, v)| format!("{k} {v}")).collect();
        out.push_str(&format!(
            "  advisories by severity: {}\n",
            parts.join(" · ")
        ));
    }
    if let Some(s) = &report.security_summary {
        let mut line = format!(
            "  security checks: {} target(s) — {} safe, {} vulnerable, {} unknown, {} skipped · {} prod, {} dev, {} unknown role",
            s.targets,
            s.safe,
            s.vulnerable,
            s.unknown,
            s.skipped,
            s.production,
            s.development,
            s.role_unknown
        );
        if s.truncated {
            line.push_str(" (truncated)");
        }
        out.push_str(&line);
        out.push('\n');
    }
    for o in &report.outdated {
        let bump = o
            .bump
            .map(|b| format!(" [{}]", b.as_str()))
            .unwrap_or_default();
        let usage = match &o.usage {
            Some(u) if u.is_unused() => " (unused)".to_string(),
            Some(u) => {
                // Impact: how far a bump ripples (files, modules, risk).
                let impact = crate::usage::Impact::new(u, o.bump == Some(Bump::Major));
                if impact.risk == "high" {
                    format!(
                        " (used in {} file(s), risk: high — {} module(s))",
                        u.files.len(),
                        impact.modules.len()
                    )
                } else {
                    format!(" (used in {} file(s))", u.files.len())
                }
            }
            None => String::new(),
        };
        out.push_str(&format!(
            "  [{}] {}{}: {} -> {}{}{}\n",
            o.ecosystem,
            o.name,
            o.alias
                .as_deref()
                .map(|a| format!(" (alias {a})"))
                .unwrap_or_default(),
            o.current,
            o.latest,
            bump,
            usage
        ));
    }
    for u in &report.unused {
        out.push_str(&format!(
            "  NOT REFERENCED [{}] {} {}\n",
            u.ecosystem, u.name, u.current
        ));
    }
    if partial {
        out.push_str(
            "  WARNING: usage scan was incomplete, so \"not referenced\" is not proof of \"unused\"\n",
        );
    }
    for f in &report.security {
        let tag = if f.indirect { " (transitive)" } else { "" };
        let usage = match &f.usage {
            Some(u) if u.is_unused() => " (unused)".to_string(),
            Some(u) => format!(" (used in {} file(s))", u.files.len()),
            None => String::new(),
        };
        let via = if f.path.len() > 1 {
            format!(" via {}", f.path[..f.path.len() - 1].join(" → "))
        } else {
            String::new()
        };
        let source = match &f.provenance {
            Some(p) if p.changed == Some(true) => " (source changed)",
            _ => "",
        };
        out.push_str(&format!(
            "  SECURITY [{}] {} {}{}{}{} risk {} {}{}\n",
            f.ecosystem, f.name, f.current, tag, usage, via, f.risk.level, f.risk.score, source
        ));
        for v in &f.vulns {
            let sev = v.severity.as_deref().unwrap_or("");
            out.push_str(&format!("    - {} {}: {}\n", v.id, sev, v.summary));
        }
    }
    if let Some(audit) = &report.audit {
        out.push_str(&format!(
            "  AUDIT: {} advisories · {} unmaintained · {} yanked · {} deprecated · {} license findings ({} license(s) checked, {} error(s){})\n",
            audit.count(crate::audit::Kind::Advisory),
            audit.count(crate::audit::Kind::Unmaintained),
            audit.count(crate::audit::Kind::Yanked),
            audit.count(crate::audit::Kind::Deprecated),
            audit.count(crate::audit::Kind::License),
            audit.licenses.len(),
            audit.errors,
            if audit.truncated { ", truncated" } else { "" }
        ));
        // Advisory-derived findings mirror `report.security`; the unmaintained
        // detail is shown only when security did not surface that advisory
        // (for example a hand-edited state or an old baseline).
        let security_ids: std::collections::HashSet<(&str, &str, &str)> = report
            .security
            .iter()
            .flat_map(|f| {
                f.vulns
                    .iter()
                    .map(move |v| (f.ecosystem, f.name.as_str(), v.id.as_str()))
            })
            .collect();
        for finding in &audit.findings {
            if finding.kind == crate::audit::Kind::Advisory {
                continue;
            }
            if finding.kind == crate::audit::Kind::Unmaintained {
                let already_shown = finding.id.as_deref().is_some_and(|id| {
                    security_ids.contains(&(finding.ecosystem, finding.name.as_str(), id))
                });
                if already_shown {
                    continue;
                }
            }
            let tag = if finding.indirect {
                " (transitive)"
            } else {
                ""
            };
            out.push_str(&format!(
                "  AUDIT [{}] {} {}{}: {} — {}\n",
                finding.ecosystem,
                finding.name,
                finding.version,
                tag,
                finding.kind.as_str(),
                finding.detail
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Vuln;

    #[test]
    fn security_targets_merge_dev_roles() {
        let dep = |name: &str, dev: Option<bool>| crate::model::Dep {
            ecosystem: "npm",
            name: name.to_string(),
            current: "1.0.0".to_string(),
            file: "package.json".to_string(),
            indirect: false,
            dev,
            alias: None,
        };
        let deps = vec![
            dep("a", Some(true)),
            dep("b", Some(true)),
            dep("c", Some(false)),
        ];
        let graph = vec![
            crate::manifest::TransDep {
                ecosystem: "npm",
                name: "a".to_string(),
                version: "1.0.0".to_string(),
                dev: None,
                file: "package-lock.json".to_string(),
            },
            crate::manifest::TransDep {
                ecosystem: "npm",
                name: "b".to_string(),
                version: "1.0.0".to_string(),
                dev: Some(false),
                file: "package-lock.json".to_string(),
            },
        ];
        let targets = security_targets(&deps, &graph);
        let role = |name: &str| targets.iter().find(|t| t.1 == name).unwrap().4;
        assert_eq!(role("a"), None, "dev plus unknown stays unknown");
        assert_eq!(role("b"), Some(false), "a production path wins");
        assert_eq!(role("c"), Some(false));
    }

    fn test_dep(ecosystem: &'static str, name: &str, indirect: bool) -> crate::model::Dep {
        crate::model::Dep {
            indirect,
            ..dep(ecosystem, name)
        }
    }

    #[test]
    fn dep_priority_prefers_vulnerable_then_direct() {
        let mut vulnerable = std::collections::HashSet::new();
        vulnerable.insert(("cargo", "vuln".to_string(), "1.0.0".to_string()));
        assert_eq!(
            dep_priority(&test_dep("cargo", "vuln", true), &vulnerable),
            2,
            "a known advisory outranks everything, even for an indirect dep"
        );
        assert_eq!(
            dep_priority(&test_dep("cargo", "plain", false), &vulnerable),
            1,
            "a direct dep without an advisory comes next"
        );
        assert_eq!(
            dep_priority(&test_dep("go", "sub", true), &vulnerable),
            0,
            "an indirect, non-vulnerable dep comes last"
        );
    }

    #[test]
    fn audit_implies_security_for_the_scan() {
        assert!(!Options::default().security_enabled());
        assert!(
            Options {
                security: true,
                ..Options::default()
            }
            .security_enabled()
        );
        assert!(
            Options {
                audit: true,
                ..Options::default()
            }
            .security_enabled(),
            "a library caller asking for the audit must still get OSV advisories"
        );
    }

    #[test]
    fn cancel_flag_is_read() {
        let flag = Arc::new(AtomicBool::new(false));
        assert!(!cancelled(Some(&flag)));
        flag.store(true, Ordering::Relaxed);
        assert!(cancelled(Some(&flag)));
        assert!(!cancelled(None));
    }

    #[test]
    fn audit_text_does_not_repeat_maintenance_advisories() {
        let mut report = Report {
            project: ".".to_string(),
            total: 0,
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
        };
        report.audit = Some(crate::audit::Report {
            findings: vec![
                crate::audit::Finding {
                    ecosystem: "cargo",
                    name: "demo".to_string(),
                    version: "1.0.0".to_string(),
                    kind: crate::audit::Kind::Unmaintained,
                    id: Some("RUSTSEC-1".to_string()),
                    detail: "`demo` is unmaintained".to_string(),
                    severity: None,
                    indirect: false,
                },
                crate::audit::Finding {
                    ecosystem: "cargo",
                    name: "demo".to_string(),
                    version: "1.0.0".to_string(),
                    kind: crate::audit::Kind::Yanked,
                    id: None,
                    detail: "version is yanked from the registry".to_string(),
                    severity: None,
                    indirect: false,
                },
            ],
            licenses: Vec::new(),
            errors: 0,
            truncated: false,
        });
        let text = to_text(&report);
        assert!(text.contains("1 unmaintained"), "count is kept: {text}");
        assert!(text.contains("yanked"), "registry detail is listed: {text}");
        assert!(
            text.contains("AUDIT [cargo] demo 1.0.0: unmaintained"),
            "without a SECURITY line the audit carries the detail: {text}"
        );

        // With the same advisory in security, the AUDIT detail disappears.
        report.security = vec![crate::model::SecurityFinding {
            ecosystem: "cargo",
            name: "demo".to_string(),
            current: "1.0.0".to_string(),
            indirect: false,
            dev: None,
            usage: None,
            path: Vec::new(),
            paths: Vec::new(),
            risk: crate::model::Risk::default(),
            provenance: None,
            vulns: vec![Vuln {
                id: "RUSTSEC-1".to_string(),
                summary: "`demo` is unmaintained".to_string(),
                aliases: vec![],
                severity: None,
                fixed: None,
                published: None,
                cvss: None,
                epss: None,
            }],
        }];
        let text = to_text(&report);
        assert!(text.contains("SECURITY [cargo] demo 1.0.0"), "{text}");
        assert!(
            !text.contains("AUDIT [cargo] demo 1.0.0: unmaintained"),
            "the SECURITY line owns the detail: {text}"
        );
    }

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
                dev: None,
                alias: None,
                repo: None,
                bump: Some(Bump::Major),
                changelog: None,
                usage: Some(crate::usage::Usage {
                    references: 3,
                    files: vec!["src/a.rs".to_string()],
                }),
            }],
            security: vec![SecurityFinding {
                ecosystem: "cargo",
                name: "y".to_string(),
                current: "1.0.0".to_string(),
                indirect: true,
                dev: None,
                usage: None,
                path: Vec::new(),
                paths: Vec::new(),
                risk: crate::model::Risk::default(),
                provenance: None,
                vulns: vec![Vuln {
                    id: "RUSTSEC-1".to_string(),
                    summary: "bad".to_string(),
                    aliases: vec![],
                    severity: Some("HIGH".to_string()),
                    fixed: None,
                    published: None,
                    cvss: None,
                    epss: None,
                }],
            }],
            errors: 0,
            lookup_errors: Vec::new(),
            security_errors: 1,
            security_summary: None,
            timed_out: false,
            unused: vec![crate::model::UnusedDep {
                ecosystem: "cargo",
                name: "gone".to_string(),
                current: "0.1.0".to_string(),
            }],
            usage_complete: true,
            audit: None,
            dependabot: None,
        };
        let j = to_json(&report);
        assert_eq!(j["total"], 2);
        assert_eq!(j["security_errors"], 1);
        assert_eq!(j["outdated"][0]["bump"], "major");
        assert_eq!(j["outdated"][0]["usage"]["references"], 3);
        assert_eq!(j["outdated"][0]["usage"]["unused"], false);
        assert_eq!(j["outdated"][0]["impact"]["files"], 1);
        // Breaking bump but a single file: medium, not high.
        assert_eq!(j["outdated"][0]["impact"]["risk"], "medium");
        assert_eq!(j["security"][0]["indirect"], true);
        assert_eq!(j["security"][0]["usage"], serde_json::Value::Null);
        assert_eq!(j["security"][0]["vulns"][0]["id"], "RUSTSEC-1");
        assert_eq!(
            j["security"][0]["vulns"][0]["fingerprint"], "cargo:y:RUSTSEC-1",
            "the stable finding id ships with every advisory"
        );

        let t = to_text(&report);
        assert!(t.contains("security errors: 1"));
        assert!(t.contains("(transitive)"));
        assert!(t.contains("[cargo] x: 1.0.0 -> 2.0.0 [major]"));
        assert!(t.contains("(used in 1 file(s))"));
        assert!(t.contains("| unused: 1"));
        assert!(t.contains("NOT REFERENCED [cargo] gone 0.1.0"));
        assert_eq!(j["unused"][0]["name"], "gone");
    }

    #[test]
    fn advisory_usage_context_is_rendered_and_roundtrips() {
        let finding = |name: &str, usage: Option<crate::usage::Usage>| SecurityFinding {
            ecosystem: "cargo",
            name: name.to_string(),
            current: "1.0.0".to_string(),
            indirect: false,
            dev: None,
            usage,
            path: Vec::new(),
            paths: Vec::new(),
            risk: crate::model::Risk::default(),
            provenance: None,
            vulns: vec![Vuln {
                id: "RUSTSEC-1".to_string(),
                summary: "bad".to_string(),
                aliases: vec![],
                severity: Some("HIGH".to_string()),
                fixed: None,
                published: None,
                cvss: None,
                epss: None,
            }],
        };
        let mut report = Report {
            project: ".".to_string(),
            total: 2,
            outdated: Vec::new(),
            security: vec![
                finding(
                    "used",
                    Some(crate::usage::Usage {
                        references: 3,
                        files: vec!["src/a.rs".to_string()],
                    }),
                ),
                finding("dead", Some(crate::usage::Usage::default())),
            ],
            errors: 0,
            lookup_errors: Vec::new(),
            security_errors: 0,
            security_summary: None,
            timed_out: false,
            unused: Vec::new(),
            usage_complete: true,
            audit: None,
            dependabot: None,
        };
        report.security[0].path = vec!["reqwest".to_string(), "h2".to_string()];
        report.security[0].risk = crate::risk::assess(&report.security[0]);
        report.security[0].provenance = Some(crate::model::Provenance {
            source: Some("crates.io".to_string()),
            checksum: Some("abc123".to_string()),
            changed: Some(true),
        });
        let j = to_json(&report);
        assert_eq!(j["security"][0]["path"][0], "reqwest");
        assert_eq!(j["security"][0]["path"][1], "h2");
        assert_eq!(j["security"][0]["risk"]["level"], "high");
        assert_eq!(j["security"][0]["risk"]["score"], 65);
        assert_eq!(j["security"][0]["provenance"]["source"], "crates.io");
        assert_eq!(j["security"][0]["provenance"]["checksum"], "abc123");
        assert_eq!(j["security"][0]["provenance"]["changed"], true);
        assert!(
            j["security"][0]["risk"]["factors"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f.as_str().unwrap_or("").contains("production code"))
        );
        assert_eq!(j["security"][0]["usage"]["references"], 3);
        assert_eq!(j["security"][0]["usage"]["files"][0], "src/a.rs");
        assert_eq!(j["security"][1]["usage"]["references"], 0);

        let back = report_from_json(&j).unwrap();
        assert_eq!(
            back.security[0].usage.as_ref().unwrap().files,
            vec!["src/a.rs".to_string()]
        );
        assert!(back.security[1].usage.as_ref().unwrap().is_unused());
        assert_eq!(
            back.security[0].path,
            vec!["reqwest".to_string(), "h2".to_string()]
        );
        assert_eq!(back.security[0].risk, report.security[0].risk);
        assert_eq!(back.security[0].provenance, report.security[0].provenance);

        let t = to_text(&report);
        assert!(
            t.contains("SECURITY [cargo] used 1.0.0 (used in 1 file(s))"),
            "{t}"
        );
        assert!(t.contains("SECURITY [cargo] dead 1.0.0 (unused)"), "{t}");
        assert!(t.contains(" via reqwest"), "{t}");
        assert!(t.contains("risk high 65"), "{t}");
        assert!(t.contains(" (source changed)"), "{t}");
    }

    #[test]
    fn security_summary_is_explicit_in_json_and_text() {
        let report = Report {
            project: ".".to_string(),
            total: 0,
            outdated: Vec::new(),
            security: Vec::new(),
            errors: 0,
            lookup_errors: Vec::new(),
            security_errors: 1,
            security_summary: Some(SecuritySummary {
                targets: 5,
                safe: 2,
                vulnerable: 1,
                unknown: 1,
                skipped: 1,
                truncated: false,
                production: 0,
                development: 0,
                role_unknown: 5,
            }),
            timed_out: false,
            unused: Vec::new(),
            usage_complete: true,
            audit: None,
            dependabot: None,
        };
        let summary = report.security_summary.as_ref().unwrap();
        assert_eq!(summary.unchecked(), 2);

        let j = to_json(&report);
        let s = &j["security_summary"];
        assert_eq!(s["targets"], 5);
        assert_eq!(s["safe"], 2);
        assert_eq!(s["vulnerable"], 1);
        assert_eq!(s["unknown"], 1);
        assert_eq!(s["skipped"], 1);
        assert_eq!(s["truncated"], false);

        let back = report_from_json(&j).expect("report round-trips");
        assert_eq!(back.security_summary, report.security_summary);

        let t = to_text(&report);
        assert!(t.contains("5 target(s)"), "summary line: {t}");
        assert!(t.contains("2 safe"), "summary line: {t}");
        assert!(t.contains("1 unknown"), "summary line: {t}");
        assert!(t.contains("1 skipped"), "summary line: {t}");
    }

    #[test]
    fn empty_project_says_why_nothing_was_scanned() {
        let report = Report {
            project: ".".to_string(),
            total: 0,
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
        };
        let text = to_text(&report);
        assert!(
            text.contains("no supported manifests found"),
            "an empty scan must explain itself: {text}"
        );
    }

    fn dep(ecosystem: &'static str, name: &str) -> crate::model::Dep {
        crate::model::Dep {
            ecosystem,
            name: name.to_string(),
            current: "1.0.0".to_string(),
            file: "Cargo.toml".to_string(),
            indirect: false,
            dev: None,
            alias: None,
        }
    }

    #[test]
    fn queue_covers_every_dep_once() {
        let deps: Vec<_> = (0..50).map(|i| dep("cargo", &format!("c{i}"))).collect();
        let mut q = WorkQueue::new(&deps, &[]);
        let mut seen: Vec<usize> = std::iter::from_fn(|| q.pop(None).map(|(_, di)| di)).collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..50).collect::<Vec<_>>());
    }

    #[test]
    fn queue_drains_seed_host_before_stealing() {
        let mut deps = Vec::new();
        for eco in ["cargo", "npm", "pypi", "composer"] {
            for i in 0..5 {
                deps.push(dep(eco, &format!("{eco}{i}")));
            }
        }
        let mut q = WorkQueue::new(&deps, &[]);
        // Equal host sizes keep the insertion order (stable sort).
        assert_eq!(q.hosts.len(), 4);
        let mut cur = Some(0);
        for _ in 0..5 {
            let (host, _) = q.pop(cur).unwrap();
            assert_eq!(
                host, 0,
                "worker must stay on its own host while it has work"
            );
            cur = Some(host);
        }
        assert!(q.hosts[0].is_empty());
        // The seed host is drained; the next pull steals from another host.
        let (host, _) = q.pop(cur).unwrap();
        assert_ne!(host, 0, "an idle worker must steal from another host");
    }

    #[test]
    fn queue_orders_by_priority_within_host() {
        let deps = vec![
            test_dep("cargo", "a", false), // 0 -> 1
            test_dep("cargo", "b", false), // 1 -> 2
            test_dep("cargo", "c", true),  // 2 -> 0
            test_dep("cargo", "d", false), // 3 -> 2
        ];
        let priority = [1u8, 2, 0, 2];
        let mut q = WorkQueue::new(&deps, &priority);
        let order: Vec<usize> = std::iter::from_fn(|| q.pop(None).map(|(_, di)| di)).collect();
        assert_eq!(order, vec![1, 3, 0, 2]);
        let prios: Vec<u8> = order.iter().map(|&i| priority[i]).collect();
        assert!(
            prios.windows(2).all(|w| w[0] >= w[1]),
            "queue must be priority-ordered: {prios:?}"
        );
    }

    #[test]
    fn queue_steals_from_the_busiest_host() {
        let mut deps = vec![dep("cargo", "only")];
        deps.extend((0..5).map(|i| dep("npm", &format!("n{i}"))));
        let mut q = WorkQueue::new(&deps, &[]);
        // Hosts are sorted largest-first, so host 0 is the 5-dep npm host.
        let (host, _) = q.pop(None).unwrap();
        assert_eq!(host, 0);
        assert_eq!(q.hosts[0].len(), 4);
    }

    #[test]
    fn empty_queue_yields_no_work() {
        let mut q = WorkQueue::new(&[], &[]);
        assert!(q.pop(None).is_none());
    }

    #[test]
    fn dedup_findings_merges_paths_and_advisories() {
        let make = |path: Vec<String>, id: &str| SecurityFinding {
            ecosystem: "cargo",
            name: "h2".to_string(),
            current: "0.3.0".to_string(),
            indirect: true,
            dev: None,
            usage: None,
            path: path.clone(),
            paths: vec![path],
            risk: crate::model::Risk::default(),
            provenance: None,
            vulns: vec![Vuln {
                id: id.to_string(),
                summary: "s".to_string(),
                aliases: vec![],
                severity: None,
                fixed: None,
                published: None,
                cvss: None,
                epss: None,
            }],
        };
        let mut findings = vec![
            make(vec!["reqwest".to_string(), "h2".to_string()], "A"),
            make(vec!["hyper".to_string(), "h2".to_string()], "B"),
        ];
        dedup_findings(&mut findings);
        assert_eq!(findings.len(), 1);
        let f = &findings[0];
        assert_eq!(f.path, vec!["reqwest".to_string(), "h2".to_string()]);
        assert_eq!(f.paths.len(), 2);
        assert_eq!(f.vulns.len(), 2);
    }

    #[test]
    fn all_paths_survive_json_and_old_reports_recover_path() {
        let report = Report {
            project: ".".to_string(),
            total: 1,
            outdated: Vec::new(),
            security: vec![SecurityFinding {
                ecosystem: "cargo",
                name: "h2".to_string(),
                current: "0.3.0".to_string(),
                indirect: true,
                dev: None,
                usage: None,
                path: vec!["reqwest".to_string(), "h2".to_string()],
                paths: vec![
                    vec!["reqwest".to_string(), "h2".to_string()],
                    vec!["hyper".to_string(), "h2".to_string()],
                ],
                risk: crate::model::Risk::default(),
                provenance: None,
                vulns: vec![Vuln {
                    id: "RUSTSEC-1".to_string(),
                    summary: "bad".to_string(),
                    aliases: vec![],
                    severity: None,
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
        };
        let json = to_json(&report);
        assert_eq!(json["security"][0]["paths"].as_array().unwrap().len(), 2);
        let back = report_from_json(&json).expect("round-trips");
        assert_eq!(back.security[0].paths, report.security[0].paths);
        assert_eq!(back.security[0].path, report.security[0].path);

        // A report from before `paths` existed still loads, with the single
        // path promoted to the list.
        let mut old = json.clone();
        old["security"][0].as_object_mut().unwrap().remove("paths");
        let old_back = report_from_json(&old).expect("old report loads");
        assert_eq!(
            old_back.security[0].paths,
            vec![report.security[0].path.clone()]
        );
    }
}
