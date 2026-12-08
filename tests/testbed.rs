//! Offline coverage checks for the pinned testbed corpus.
//!
//! The corpus is not committed. Materialize it first:
//!
//! ```text
//! testbed/fetch.sh            # or testbed\fetch.ps1
//! cargo test --test testbed -- --ignored --nocapture
//! ```
//!
//! Every fetched project must parse to at least its declared minimum of
//! dependencies and, when it declares any, expose its declared ecosystem. The
//! test is ignored by default so a clean checkout needs neither network access
//! nor the corpus.
//!
//! Environment:
//! - `TESTBED_DIR`    corpus location (default `testbed/corpus`)
//! - `TESTBED_STRICT` `1` requires every pinned project to be present
//! - `TESTBED_ONLINE` `1` also runs registry lookups through `scan::run`
//! - `TESTBED_AUDIT`  `1` runs the live `--audit` checks (network; heavier)
//! - `TESTBED_UPGRADE` `1` builds a live upgrade package per adapter (network)

use deps_watch::audit::{Kind, Report as AuditReport};
use deps_watch::export;
use deps_watch::manifest;
use deps_watch::scan::{self, Options};
use deps_watch::upgrade::Spec;
use std::collections::{BTreeSet, HashSet};
use std::env;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ALL_ECOSYSTEMS: [&str; 9] = [
    "cargo", "pypi", "npm", "go", "composer", "nuget", "ruby", "maven", "pub",
];

#[derive(Debug)]
struct Project {
    slug: String,
    ecosystem: String,
    subdir: String,
    source: String,
    min_deps: usize,
}

fn projects() -> Vec<Project> {
    include_str!("../testbed/projects.tsv")
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let fields: Vec<&str> = line.split('|').collect();
            assert!(fields.len() >= 8, "malformed projects.tsv line: {line}");
            Some(Project {
                slug: fields[0].to_string(),
                ecosystem: fields[3].to_string(),
                subdir: fields[4].to_string(),
                source: fields[5].to_string(),
                min_deps: fields[6].parse().unwrap_or_else(|_| {
                    panic!("malformed min_deps in projects.tsv for {}", fields[0])
                }),
            })
        })
        .collect()
}

fn corpus_root() -> PathBuf {
    env::var_os("TESTBED_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("testbed/corpus"))
}

fn project_dir(root: &Path, project: &Project) -> PathBuf {
    if project.subdir == "." {
        root.join(&project.slug)
    } else {
        root.join(&project.slug).join(&project.subdir)
    }
}

fn flag(name: &str) -> bool {
    env::var(name).is_ok_and(|v| v == "1")
}

#[test]
#[ignore = "needs the fetched testbed corpus"]
fn pinned_corpus_covers_declared_ecosystems() {
    let root = corpus_root();
    let projects = projects();
    assert!(!projects.is_empty(), "testbed/projects.tsv is empty");

    let strict = flag("TESTBED_STRICT");
    if !root.is_dir() {
        eprintln!(
            "testbed corpus not found at {}; run testbed/fetch.sh (or fetch.ps1)",
            root.display()
        );
        eprintln!("projects pinned: {}", projects.len());
        return;
    }

    let mut scanned = 0usize;
    let mut missing: Vec<String> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    let mut ecosystems: BTreeSet<&'static str> = BTreeSet::new();

    eprintln!(
        "{:<18} {:<9} {:<8} {:>6} {:>4}",
        "project", "ecosystem", "source", "deps", "ecos"
    );
    for project in &projects {
        let dir = project_dir(&root, project);
        if !dir.is_dir() {
            missing.push(project.slug.clone());
            continue;
        }
        let deps = manifest::scan(&dir);
        if deps.len() < project.min_deps {
            failures.push(format!(
                "{}: parsed {} dependency(ies), expected at least {}",
                project.slug,
                deps.len(),
                project.min_deps
            ));
            continue;
        }
        let found: BTreeSet<&'static str> = deps.iter().map(|d| d.ecosystem).collect();
        if project.min_deps > 0 && !found.contains(project.ecosystem.as_str()) {
            failures.push(format!(
                "{}: expected ecosystem `{}`, parsed {:?}",
                project.slug, project.ecosystem, found
            ));
            continue;
        }
        ecosystems.extend(found.iter().copied());
        scanned += 1;
        eprintln!(
            "{:<18} {:<9} {:<8} {:>6} {:>4}",
            project.slug,
            project.ecosystem,
            project.source,
            deps.len(),
            found.len()
        );
    }

    assert!(
        failures.is_empty(),
        "{} project(s) failed:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    assert!(
        scanned > 0,
        "corpus at {} holds no pinned project; run testbed/fetch.sh",
        root.display()
    );

    if !missing.is_empty() {
        eprintln!("\nnot fetched: {}", missing.join(", "));
        eprintln!("run testbed/fetch.sh to add them");
        assert!(
            !strict,
            "TESTBED_STRICT=1 but {} project(s) are missing: {}",
            missing.len(),
            missing.join(", ")
        );
    }

    if strict {
        for eco in ALL_ECOSYSTEMS {
            assert!(
                ecosystems.contains(eco),
                "ecosystem `{eco}` is not represented in the strict corpus"
            );
        }
    }

    eprintln!(
        "\nscanned {} project(s), {} ecosystem(s): {}",
        scanned,
        ecosystems.len(),
        ecosystems.iter().copied().collect::<Vec<_>>().join(", ")
    );

    if flag("TESTBED_ONLINE") {
        assert_online_coverage(&root, &projects);
    }
}

fn assert_online_coverage(root: &Path, projects: &[Project]) {
    for project in projects {
        let dir = project_dir(root, project);
        if !dir.is_dir() {
            continue;
        }
        let options = Options {
            quiet: true,
            deadline: Some(Instant::now() + Duration::from_secs(90)),
            ..Default::default()
        };
        let report = scan::run(&dir, &options);
        assert!(
            report.total >= project.min_deps,
            "{}: registry scan returned {} dependencies, expected at least {}",
            project.slug,
            report.total,
            project.min_deps
        );
        eprintln!(
            "online {:<18} total={} outdated={} errors={} timed_out={}",
            project.slug,
            report.total,
            report.outdated.len(),
            report.errors,
            report.timed_out
        );
    }
}

// ---------------------------------------------------------------------------
// Live audit checks (`TESTBED_AUDIT=1`).
//
// These hit the real registries: OSV for advisories and crates.io / npm / PyPI
// for per-version metadata (license, yanked, deprecated). They are gated apart
// from `TESTBED_ONLINE` so a plain online run stays cheap. Assertions are
// deterministic properties of the audit model, not specific live data, so the
// tests stay green as advisories and versions come and go.
// ---------------------------------------------------------------------------

const AUDIT_METADATA_ECOSYSTEMS: [&str; 3] = ["cargo", "npm", "pypi"];

fn audit_live_enabled() -> bool {
    flag("TESTBED_AUDIT")
}

/// The corpus must be present whenever live audit checks are enabled: a missing
/// corpus is an error, not a silent skip, so an opt-in run cannot pass green
/// without checking anything.
fn audit_live_corpus() -> (PathBuf, Vec<Project>) {
    let root = corpus_root();
    assert!(
        root.is_dir(),
        "TESTBED_AUDIT=1 but the testbed corpus is missing at {}; run testbed/fetch.sh (or fetch.ps1)",
        root.display()
    );
    (root, projects())
}

/// Mirror of `audit::looks_like_version`, kept local so the test does not need a
/// private crate item. Both sides must agree on what counts as a concrete
/// version, otherwise the expected license-slot count drifts.
fn concrete_version(value: &str) -> bool {
    let value = value.trim();
    let value = value
        .strip_prefix('v')
        .or_else(|| value.strip_prefix('V'))
        .unwrap_or(value);
    value.chars().next().is_some_and(|c| c.is_ascii_digit())
        && value
            .split(['-', '+'])
            .next()
            .unwrap_or(value)
            .split('.')
            .all(|part| {
                !part.is_empty()
                    && part.chars().all(|c| c.is_ascii_alphanumeric())
                    && part.chars().any(|c| c.is_ascii_digit())
            })
}

/// Mirror of `audit::is_unmaintained`: the summary markers that split a
/// maintenance notice out of the advisory bucket.
fn unmaintained_summary(summary: &str) -> bool {
    let summary = summary.to_ascii_lowercase();
    ["unmaintained", "no longer maintained", "not maintained"]
        .iter()
        .any(|marker| summary.contains(marker))
}

/// Mirror of `audit::license_denied`: exact token match or SPDX suffix match.
fn license_token_denied(license: &str, denied: &str) -> bool {
    let denied = denied.trim().to_ascii_lowercase();
    if denied.is_empty() {
        return false;
    }
    license
        .to_ascii_lowercase()
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '+')))
        .filter(|token| !token.is_empty())
        .any(|token| {
            token == denied
                || token
                    .strip_prefix(denied.as_str())
                    .is_some_and(|rest| rest.starts_with('-'))
        })
}

/// Metadata-eligible `(ecosystem, name_lower, version)` keys for a project,
/// optionally folding in the lockfile graph. Mirrors the de-duplicating key of
/// `audit::metadata_targets`, so the count of license slots is predictable.
fn metadata_keys(dir: &Path, transitive: bool) -> BTreeSet<(String, String, String)> {
    let mut keys = BTreeSet::new();
    for dep in manifest::scan(dir) {
        if AUDIT_METADATA_ECOSYSTEMS.contains(&dep.ecosystem) && concrete_version(&dep.current) {
            keys.insert((
                dep.ecosystem.to_string(),
                dep.name.to_ascii_lowercase(),
                dep.current.clone(),
            ));
        }
    }
    if transitive {
        for dep in manifest::transitive(dir) {
            if AUDIT_METADATA_ECOSYSTEMS.contains(&dep.ecosystem) && concrete_version(&dep.version)
            {
                keys.insert((
                    dep.ecosystem.to_string(),
                    dep.name.to_ascii_lowercase(),
                    dep.version.clone(),
                ));
            }
        }
    }
    keys
}

/// The corpus project with the fewest metadata-eligible direct deps, optionally
/// restricted to one ecosystem. Smallest wins so the live run stays quick.
fn smallest_by_eligible<'a>(
    root: &Path,
    projects: &'a [Project],
    only: Option<&str>,
) -> Option<(usize, &'a Project, PathBuf)> {
    let mut best: Option<(usize, &'a Project, PathBuf)> = None;
    for project in projects {
        if only.is_some_and(|ecosystem| project.ecosystem != ecosystem) {
            continue;
        }
        let dir = project_dir(root, project);
        if !dir.is_dir() {
            continue;
        }
        let eligible = metadata_keys(&dir, false).len();
        if eligible == 0 {
            continue;
        }
        if best.as_ref().is_none_or(|(n, ..)| eligible < *n) {
            best = Some((eligible, project, dir));
        }
    }
    best
}

/// Deterministic invariants that must hold for any `--audit` report:
/// advisory findings point back to a security finding, the maintenance split
/// agrees with the summary, only advisory kinds carry an id, and license entries
/// are unique and metadata-only.
fn assert_audit_invariants(report: &scan::Report, label: &str) {
    let audit = report
        .audit
        .as_ref()
        .unwrap_or_else(|| panic!("{label}: --audit produced no audit block"));

    for finding in &audit.findings {
        match finding.kind {
            Kind::Advisory | Kind::Unmaintained => {
                let id = finding
                    .id
                    .as_deref()
                    .unwrap_or_else(|| panic!("{label}: advisory finding without id: {finding:?}"));
                let matched = report.security.iter().find_map(|s| {
                    if s.ecosystem == finding.ecosystem
                        && s.name == finding.name
                        && s.current == finding.version
                    {
                        s.vulns.iter().find(|v| v.id.as_str() == id)
                    } else {
                        None
                    }
                });
                let vuln = matched.unwrap_or_else(|| {
                    panic!(
                        "{label}: audit {:?} finding {} {} {} {} has no security source",
                        finding.kind, finding.ecosystem, finding.name, finding.version, id,
                    )
                });
                assert_eq!(
                    unmaintained_summary(&vuln.summary),
                    finding.kind == Kind::Unmaintained,
                    "{label}: {:?} does not match summary {:?}",
                    finding.kind,
                    vuln.summary,
                );
            }
            Kind::Yanked | Kind::Deprecated | Kind::License => {
                assert!(
                    finding.id.is_none(),
                    "{label}: registry finding must not carry an advisory id: {finding:?}"
                );
            }
        }
    }

    let mut seen = HashSet::new();
    for license in &audit.licenses {
        assert!(
            AUDIT_METADATA_ECOSYSTEMS.contains(&license.ecosystem),
            "{label}: license for a non-metadata ecosystem: {license:?}"
        );
        assert!(
            concrete_version(&license.version),
            "{label}: license for a non-concrete version: {license:?}"
        );
        let key = (
            license.ecosystem.to_string(),
            license.name.to_ascii_lowercase(),
            license.version.clone(),
        );
        assert!(
            seen.insert(key),
            "{label}: duplicate license entry: {license:?}"
        );
    }
}

#[test]
#[ignore = "needs the fetched testbed corpus and network"]
fn audit_live_reports_metadata_and_licenses() {
    if !audit_live_enabled() {
        eprintln!("set TESTBED_AUDIT=1 to run live audit checks");
        return;
    }
    let (root, projects) = audit_live_corpus();

    let mut ran = 0usize;
    for ecosystem in AUDIT_METADATA_ECOSYSTEMS {
        let Some((eligible, project, dir)) =
            smallest_by_eligible(&root, &projects, Some(ecosystem))
        else {
            assert!(
                !flag("TESTBED_STRICT"),
                "{ecosystem}: TESTBED_STRICT=1 but no corpus project has metadata-eligible deps"
            );
            eprintln!("{ecosystem}: no corpus project with metadata-eligible deps; skipped");
            continue;
        };
        ran += 1;

        let options = Options {
            audit: true,
            quiet: true,
            timeout_secs: Some(20),
            deadline: Some(Instant::now() + Duration::from_secs(240)),
            ..Options::default()
        };
        let report = scan::run(&dir, &options);
        let label = format!("audit {} ({})", project.slug, ecosystem);
        assert_audit_invariants(&report, &label);

        let audit = report.audit.as_ref().expect("audit block");
        eprintln!(
            "{label}: {} advisory · {} unmaintained · {} yanked · {} deprecated · {} license · {} checked · {} errors{}",
            audit.count(Kind::Advisory),
            audit.count(Kind::Unmaintained),
            audit.count(Kind::Yanked),
            audit.count(Kind::Deprecated),
            audit.count(Kind::License),
            audit.licenses.len(),
            audit.errors,
            if audit.truncated { " [truncated]" } else { "" },
        );

        // A clean, complete run fetched metadata for exactly the eligible deps:
        // one license slot each, even when the registry has no license text.
        if audit.errors == 0 && !audit.truncated {
            assert_eq!(
                audit.licenses.len(),
                eligible,
                "{label}: expected one license slot per eligible dep"
            );
        }
        // Without a deny list the audit can never report a license finding.
        assert_eq!(
            audit.count(Kind::License),
            0,
            "{label}: no deny list was given"
        );
        // A live run must observe at least some successful lookups: a total
        // metadata outage would otherwise leave the checks above vacuous.
        if !audit.truncated {
            assert!(
                !audit.licenses.is_empty(),
                "{label}: every metadata lookup failed"
            );
        }
    }

    assert!(
        ran > 0,
        "TESTBED_AUDIT=1 but no ecosystem had a metadata-eligible corpus project"
    );
}

#[test]
#[ignore = "needs the fetched testbed corpus and network"]
fn audit_live_transitive_covers_lockfile_graph() {
    if !audit_live_enabled() {
        eprintln!("set TESTBED_AUDIT=1 to run live audit checks");
        return;
    }
    let (root, projects) = audit_live_corpus();

    // Pick the project where the lockfile graph adds the fewest extra targets.
    let mut best: Option<(usize, &Project, PathBuf, usize)> = None;
    for project in &projects {
        let dir = project_dir(&root, project);
        if !dir.is_dir() {
            continue;
        }
        let direct = metadata_keys(&dir, false).len();
        let total = metadata_keys(&dir, true).len();
        if total <= direct {
            continue;
        }
        if best.as_ref().is_none_or(|(n, ..)| total < *n) {
            best = Some((total, project, dir, direct));
        }
    }
    let Some((total, project, dir, direct)) = best else {
        panic!(
            "TESTBED_AUDIT=1 but no corpus project exposes a lockfile graph with metadata targets"
        );
    };

    let options = Options {
        audit: true,
        transitive: true,
        quiet: true,
        timeout_secs: Some(20),
        deadline: Some(Instant::now() + Duration::from_secs(240)),
        ..Options::default()
    };
    let report = scan::run(&dir, &options);
    let label = format!("audit --transitive {}", project.slug);
    assert_audit_invariants(&report, &label);

    let audit = report.audit.as_ref().expect("audit block");
    let indirect = audit.findings.iter().filter(|f| f.indirect).count();
    eprintln!(
        "{label}: {} direct + {} graph targets · {} licenses · {} indirect finding(s){}",
        direct,
        total - direct,
        audit.licenses.len(),
        indirect,
        if audit.truncated { " [truncated]" } else { "" },
    );

    // An indirect license slot must come from the lockfile graph, never shadow a
    // direct declaration (direct deps win the de-dup in `metadata_targets`).
    let direct_keys = metadata_keys(&dir, false);
    for license in audit.licenses.iter().filter(|l| l.indirect) {
        let key = (
            license.ecosystem.to_string(),
            license.name.to_ascii_lowercase(),
            license.version.clone(),
        );
        assert!(
            !direct_keys.contains(&key),
            "{label}: indirect license duplicates a direct dep: {license:?}"
        );
    }

    if audit.errors == 0 && !audit.truncated {
        assert_eq!(
            audit.licenses.len(),
            total,
            "{label}: expected one license slot per graph target"
        );
        for (ecosystem, name, version) in &direct_keys {
            let found = audit.licenses.iter().any(|l| {
                l.ecosystem == ecosystem.as_str()
                    && l.name.to_ascii_lowercase() == *name
                    && l.version == *version
                    && !l.indirect
            });
            assert!(
                found,
                "{label}: direct dep {ecosystem}/{name}/{version} lost its license slot"
            );
        }
    }
}

/// Licenses that cover essentially every permissive and copyleft declaration,
/// so a real project is guaranteed to have at least one denied dependency.
const COMMON_LICENSES: [&str; 10] = [
    "MIT",
    "Apache-2.0",
    "ISC",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "MPL-2.0",
    "Unlicense",
    "GPL-3.0",
    "LGPL-3.0",
    "AGPL-3.0",
];

fn common_deny_list() -> Vec<String> {
    COMMON_LICENSES.iter().map(|s| s.to_string()).collect()
}

/// Corpus projects with at least one metadata-eligible direct dep, smallest
/// first, so a live probe tries the cheapest candidates before the big ones.
fn candidates_by_eligible<'a>(
    root: &Path,
    projects: &'a [Project],
) -> Vec<(usize, &'a Project, PathBuf)> {
    let mut candidates = Vec::new();
    for project in projects {
        let dir = project_dir(root, project);
        if !dir.is_dir() {
            continue;
        }
        let eligible = metadata_keys(&dir, false).len();
        if eligible > 0 {
            candidates.push((eligible, project, dir));
        }
    }
    candidates.sort_by_key(|(eligible, ..)| *eligible);
    candidates
}

fn denied_license_count(audit: &AuditReport, deny: &[String]) -> usize {
    audit
        .licenses
        .iter()
        .filter(|l| {
            l.license
                .as_deref()
                .is_some_and(|text| deny.iter().any(|d| license_token_denied(text, d)))
        })
        .count()
}

/// Run a denied-license audit over the cheapest candidates until one returns a
/// clean report with at least one real license finding. Returns the report, the
/// chosen project and its eligible-dep count.
fn audit_with_denied_license<'a>(
    candidates: &[(usize, &'a Project, PathBuf)],
    deny: &[String],
    attempts: usize,
    label: &str,
) -> Option<(scan::Report, &'a Project, usize)> {
    for (eligible, project, dir) in candidates.iter().take(attempts) {
        let report = scan::run(
            dir,
            &Options {
                audit: true,
                quiet: true,
                deny_license: deny.to_vec(),
                timeout_secs: Some(20),
                deadline: Some(Instant::now() + Duration::from_secs(180)),
                ..Options::default()
            },
        );
        let audit = report.audit.as_ref().expect("audit block");
        let denied = denied_license_count(audit, deny);
        eprintln!(
            "{label}: probe {} -> {} checked, {} errors, {} denied{}",
            project.slug,
            audit.licenses.len(),
            audit.errors,
            denied,
            if audit.truncated { " [truncated]" } else { "" },
        );
        if audit.errors == 0 && !audit.truncated && denied >= 1 {
            return Some((report, *project, *eligible));
        }
    }
    None
}

#[test]
#[ignore = "needs the fetched testbed corpus and network"]
fn audit_live_deny_license_flags_a_real_license() {
    if !audit_live_enabled() {
        eprintln!("set TESTBED_AUDIT=1 to run live audit checks");
        return;
    }
    let (root, projects) = audit_live_corpus();
    let candidates = candidates_by_eligible(&root, &projects);
    let deny = common_deny_list();
    let Some((report, project, eligible)) =
        audit_with_denied_license(&candidates, &deny, 6, "audit --deny-license")
    else {
        panic!(
            "TESTBED_AUDIT=1 but no corpus project exposed deniable licenses; fetch the corpus or widen COMMON_LICENSES"
        );
    };
    let label = format!("audit --deny-license {}", project.slug);
    assert_audit_invariants(&report, &label);
    let audit = report.audit.as_ref().expect("audit block");

    let expected = denied_license_count(audit, &deny);
    assert_eq!(
        audit.count(Kind::License),
        expected,
        "{label}: one finding per denied license slot"
    );
    assert_eq!(
        audit.licenses.len(),
        eligible,
        "{label}: license slot count"
    );
    for finding in audit.findings.iter().filter(|f| f.kind == Kind::License) {
        assert!(finding.id.is_none());
        assert!(
            finding.detail.contains("denied"),
            "{label}: unexpected license detail: {finding:?}"
        );
    }
    eprintln!(
        "{label}: {} license finding(s) over {} checked",
        audit.count(Kind::License),
        audit.licenses.len()
    );
}

#[test]
#[ignore = "needs the fetched testbed corpus and network"]
fn audit_live_exports_carry_audit_findings() {
    if !audit_live_enabled() {
        eprintln!("set TESTBED_AUDIT=1 to run live audit checks");
        return;
    }
    let (root, projects) = audit_live_corpus();
    let candidates = candidates_by_eligible(&root, &projects);
    let deny = common_deny_list();
    let Some((report, project, _eligible)) =
        audit_with_denied_license(&candidates, &deny, 6, "export")
    else {
        panic!(
            "TESTBED_AUDIT=1 but no corpus project exposed deniable licenses for the export check"
        );
    };
    let label = format!("export {}", project.slug);
    assert_audit_invariants(&report, &label);
    let audit = report.audit.as_ref().expect("audit block");

    let sarif = export::sarif(&report, "testbed");
    let results = sarif["runs"][0]["results"]
        .as_array()
        .expect("SARIF results array");
    let audit_results = results
        .iter()
        .filter(|r| {
            r["ruleId"]
                .as_str()
                .is_some_and(|id| id.starts_with("audit:"))
        })
        .count();
    let expected = audit.findings.iter().filter(|f| f.id.is_none()).count();
    assert_eq!(
        audit_results, expected,
        "{label}: SARIF must carry every registry audit finding"
    );
    assert!(
        expected >= 1,
        "{label}: the denied-license run should export at least one audit finding"
    );

    let html = export::html(&report, "testbed", None, None, &BTreeSet::new());
    assert!(
        html.contains("<h2>Audit</h2>"),
        "{label}: HTML audit section missing"
    );
    assert!(
        html.contains("license finding(s)"),
        "{label}: HTML audit summary missing"
    );
    assert!(
        html.contains("is denied"),
        "{label}: HTML audit table missing the license finding row"
    );
    assert!(
        html.contains("<h3>Licenses</h3>"),
        "{label}: HTML license section missing"
    );

    eprintln!(
        "{label}: {} SARIF audit result(s) · {} audit finding(s) · {} license slot(s)",
        audit_results,
        audit.findings.len(),
        audit.licenses.len()
    );
}

// ---------------------------------------------------------------------------
// Live upgrade checks (`TESTBED_UPGRADE=1`).
//
// These hit the real release sources for every adapter and assert deterministic
// properties of the neutral package, not specific live versions: the current
// stable is non-empty, a one-release range builds a spec whose releases are
// non-empty and strictly increasing, and the spec renders a `SKILL.md`. Because
// nothing pins an exact version, the checks stay green as releases move.

/// Every adapter covered by the live upgrade smoke.
const UPGRADE_ECOSYSTEMS: [&str; 8] = [
    "rust", "python", "node", "go", "jdk", "dotnet", "php", "ruby",
];

fn upgrade_live_enabled() -> bool {
    flag("TESTBED_UPGRADE")
}

/// A version just below `stable`, used to keep the live range to one release.
///
/// Handles majors (`24`), major.minor (`3.14`, `4.0`) and full versions
/// (`1.85.0`): a `0` minor steps to `<major-1>.999`, so only the stable minor
/// stays in range.
fn one_below(stable: &str) -> Option<String> {
    let parts: Vec<&str> = stable.split('.').collect();
    match parts.as_slice() {
        [major] => major
            .parse::<u64>()
            .ok()?
            .checked_sub(1)
            .map(|m| m.to_string()),
        [major, minor, ..] => {
            let major = major.parse::<u64>().ok()?;
            let minor = minor.parse::<u64>().ok()?;
            if minor == 0 {
                Some(format!("{}.999", major.checked_sub(1)?))
            } else {
                Some(format!("{major}.{}", minor - 1))
            }
        }
        _ => None,
    }
}

/// Compare two version strings numerically, component by component.
fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn parts(s: &str) -> Vec<u64> {
        s.split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect()
    }
    parts(a).cmp(&parts(b))
}

/// Fetch the live stable version and build a one-release spec for `ecosystem`.
fn live_upgrade_build(ecosystem: &str) -> Result<(Spec, String), String> {
    use deps_watch::{
        upgrade_dotnet, upgrade_go, upgrade_jdk, upgrade_node, upgrade_php, upgrade_python,
        upgrade_ruby, upgrade_rust,
    };

    match ecosystem {
        "rust" => {
            let stable = upgrade_rust::current_stable(&upgrade_rust::Options::default())?;
            let from = one_below(&stable).ok_or("cannot derive a lower Rust version")?;
            let opts = upgrade_rust::Options {
                from: Some(from),
                quiet: true,
                ..Default::default()
            };
            Ok((upgrade_rust::build(&opts)?, stable))
        }
        "python" => {
            let stable = upgrade_python::current_stable(&upgrade_python::Options::default())?;
            let from = one_below(&stable).ok_or("cannot derive a lower Python version")?;
            let opts = upgrade_python::Options {
                from: Some(from),
                quiet: true,
                ..Default::default()
            };
            Ok((upgrade_python::build(&opts)?, stable))
        }
        "node" => {
            let stable = upgrade_node::current_stable(&upgrade_node::Options::default())?;
            let from = one_below(&stable).ok_or("cannot derive a lower Node.js major")?;
            let opts = upgrade_node::Options {
                from: Some(from),
                quiet: true,
                ..Default::default()
            };
            Ok((upgrade_node::build(&opts)?, stable))
        }
        "go" => {
            let stable = upgrade_go::current_stable(&upgrade_go::Options::default())?;
            let from = one_below(&stable).ok_or("cannot derive a lower Go version")?;
            let opts = upgrade_go::Options {
                from: Some(from),
                quiet: true,
                ..Default::default()
            };
            Ok((upgrade_go::build(&opts)?, stable))
        }
        "jdk" => {
            let stable = upgrade_jdk::current_stable(&upgrade_jdk::Options::default())?;
            let from = one_below(&stable).ok_or("cannot derive a lower JDK major")?;
            let opts = upgrade_jdk::Options {
                from: Some(from),
                quiet: true,
                ..Default::default()
            };
            Ok((upgrade_jdk::build(&opts)?, stable))
        }
        "dotnet" => {
            let stable = upgrade_dotnet::current_stable(&upgrade_dotnet::Options::default())?;
            let from = one_below(&stable).ok_or("cannot derive a lower .NET channel")?;
            let opts = upgrade_dotnet::Options {
                from: Some(from),
                quiet: true,
                ..Default::default()
            };
            Ok((upgrade_dotnet::build(&opts)?, stable))
        }
        "php" => {
            let stable = upgrade_php::current_stable(&upgrade_php::Options::default())?;
            let from = one_below(&stable).ok_or("cannot derive a lower PHP minor")?;
            let opts = upgrade_php::Options {
                from: Some(from),
                quiet: true,
                ..Default::default()
            };
            Ok((upgrade_php::build(&opts)?, stable))
        }
        "ruby" => {
            let stable = upgrade_ruby::current_stable(&upgrade_ruby::Options::default())?;
            let from = one_below(&stable).ok_or("cannot derive a lower Ruby minor")?;
            let opts = upgrade_ruby::Options {
                from: Some(from),
                quiet: true,
                ..Default::default()
            };
            Ok((upgrade_ruby::build(&opts)?, stable))
        }
        other => Err(format!("unknown upgrade ecosystem {other}")),
    }
}

/// The `ecosystem` an adapter writes into its spec. Most match the CLI key;
/// the JDK adapter calls its ecosystem `java`.
fn spec_ecosystem(adapter: &str) -> &str {
    match adapter {
        "jdk" => "java",
        "rust" => "rust",
        "python" => "python",
        "node" => "node",
        "go" => "go",
        "dotnet" => "dotnet",
        "php" => "php",
        "ruby" => "ruby",
        other => other,
    }
}

/// Assert the invariants every adapter's live spec must satisfy.
fn assert_upgrade_spec(ecosystem: &str, spec: &Spec, stable: &str) {
    assert!(
        !stable.trim().is_empty(),
        "{ecosystem}: current stable is empty"
    );
    assert_eq!(
        spec.ecosystem,
        spec_ecosystem(ecosystem),
        "{ecosystem}: spec ecosystem mismatch"
    );
    assert!(
        !spec.from.trim().is_empty() && !spec.to.trim().is_empty(),
        "{ecosystem}: spec has an empty range endpoint"
    );
    assert!(
        !spec.releases.is_empty(),
        "{ecosystem}: live build produced no releases"
    );
    for pair in spec.releases.windows(2) {
        assert_eq!(
            version_cmp(&pair[0].version, &pair[1].version),
            std::cmp::Ordering::Less,
            "{ecosystem}: releases are not strictly increasing ({} then {})",
            pair[0].version,
            pair[1].version
        );
    }
    let rendered = deps_watch::upgrade::render(spec)
        .unwrap_or_else(|e| panic!("{ecosystem}: live spec failed to render: {e}"));
    assert!(
        rendered.files.iter().any(|file| file.path == "SKILL.md"),
        "{ecosystem}: rendered package has no SKILL.md"
    );
}

#[test]
#[ignore = "needs network: live upgrade release sources"]
fn upgrade_live_adapters_build_packages() {
    if !upgrade_live_enabled() {
        eprintln!("TESTBED_UPGRADE not set; skipping live upgrade checks");
        return;
    }
    for ecosystem in UPGRADE_ECOSYSTEMS {
        let (spec, stable) = live_upgrade_build(ecosystem)
            .unwrap_or_else(|e| panic!("{ecosystem}: live upgrade failed: {e}"));
        assert_upgrade_spec(ecosystem, &spec, &stable);
        eprintln!(
            "{ecosystem}: stable {stable}, {} release(s) from {}",
            spec.releases.len(),
            spec.from
        );
    }
}
