//! `watch`: run a scan on an interval and announce what changed.
//!
//! Each iteration scans the project and emits one JSON object, either as a
//! first-run `snapshot` of the current findings or as a `delta` against the
//! previous iteration (new and fixed advisories, added and removed outdated
//! dependencies). Events go to stdout, to an append-only JSONL file, and/or to
//! an `https://` webhook as a JSON `POST`.
//!
//! The loop is synchronous and sleeps between iterations, matching the rest of
//! the tool (no async runtime). `--once` and `--max-runs` bound it so a run is
//! finite and testable.

use crate::delta;
use crate::scan::{self, Options, Report};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How a `watch` loop is configured, independent of the scan options.
#[derive(Debug, Clone)]
pub struct Watch {
    pub project: PathBuf,
    /// Sleep between iterations.
    pub interval: Duration,
    /// Stop after this many iterations; `None` runs until interrupted.
    pub max_runs: Option<usize>,
    /// Append events here instead of (or as well as) stdout.
    pub jsonl: Option<PathBuf>,
    /// `https://` endpoint that receives each event as a JSON `POST`.
    pub webhook: Option<String>,
    /// Suppress the one-line human summary on stderr.
    pub quiet: bool,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// First-iteration summary: what the scan found, with no baseline to diff.
pub fn snapshot_event(report: &Report) -> serde_json::Value {
    serde_json::json!({
        "type": "snapshot",
        "ts": now_secs(),
        "project": report.project,
        "security": {
            "findings": report.security.len(),
            "advisories": report.security.iter().map(|f| f.vulns.len()).sum::<usize>(),
        },
        "outdated": report.outdated.len(),
        "errors": report.errors + report.security_errors,
    })
}

fn outdated_key(o: &crate::model::Outdated) -> (String, String) {
    (o.ecosystem.to_string(), o.name.clone())
}

fn outdated_json(o: &crate::model::Outdated) -> serde_json::Value {
    serde_json::json!({
        "ecosystem": o.ecosystem,
        "name": o.name,
        "current": o.current,
        "latest": o.latest,
    })
}

/// Delta against the previous iteration.
pub fn delta_event(baseline: &Report, current: &Report) -> serde_json::Value {
    let security = delta::diff(baseline, current);

    let base_keys: std::collections::HashMap<(String, String), &crate::model::Outdated> = baseline
        .outdated
        .iter()
        .map(|o| (outdated_key(o), o))
        .collect();
    let cur_keys: std::collections::HashMap<(String, String), &crate::model::Outdated> = current
        .outdated
        .iter()
        .map(|o| (outdated_key(o), o))
        .collect();

    let added: Vec<_> = current
        .outdated
        .iter()
        .filter(|o| !base_keys.contains_key(&outdated_key(o)))
        .map(outdated_json)
        .collect();
    let removed: Vec<_> = baseline
        .outdated
        .iter()
        .filter(|o| !cur_keys.contains_key(&outdated_key(o)))
        .map(outdated_json)
        .collect();

    serde_json::json!({
        "type": "delta",
        "ts": now_secs(),
        "project": current.project,
        "security": security.to_json(),
        "outdated": {
            "added": added,
            "removed": removed,
        },
    })
}

/// One-line human summary for stderr.
fn summary_line(event: &serde_json::Value) -> String {
    match event["type"].as_str() {
        Some("snapshot") => format!(
            "snapshot: {} security finding(s), {} outdated",
            event["security"]["findings"].as_u64().unwrap_or(0),
            event["outdated"].as_u64().unwrap_or(0)
        ),
        _ => {
            let new = event["security"]["new"]
                .as_array()
                .map(|a| a.len())
                .unwrap_or(0);
            let fixed = event["security"]["fixed"]
                .as_array()
                .map(|a| a.len())
                .unwrap_or(0);
            let added = event["outdated"]["added"]
                .as_array()
                .map(|a| a.len())
                .unwrap_or(0);
            let removed = event["outdated"]["removed"]
                .as_array()
                .map(|a| a.len())
                .unwrap_or(0);
            format!(
                "delta: {new} new / {fixed} fixed advisory, {added} added / {removed} removed outdated"
            )
        }
    }
}

/// Split an `https://host/path` webhook URL into `(host, path)`.
fn split_https_url(url: &str) -> Result<(String, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or("webhook URL must start with https://")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if host.is_empty() || host.contains(':') {
        return Err("webhook URL needs a host with no explicit port".to_string());
    }
    Ok((host.to_string(), path.to_string()))
}

/// Run the watch loop, returning a process exit code.
///
/// A scan or webhook error is reported on stderr and does not end the loop; the
/// loop only stops at `max_runs` (or never, when unset).
pub fn run(watch: &Watch, opts: &Options) -> i32 {
    let mut out: Box<dyn Write> = match &watch.jsonl {
        Some(path) => match open_append(path) {
            Ok(file) => Box::new(file),
            Err(e) => {
                eprintln!("error: {}: {e}", path.display());
                return 2;
            }
        },
        None => Box::new(std::io::stdout()),
    };

    if let Some(url) = &watch.webhook
        && let Err(e) = split_https_url(url)
    {
        eprintln!("error: {e}");
        return 2;
    }

    let mut baseline: Option<Report> = None;
    let mut runs = 0usize;
    loop {
        let current = scan::run(&watch.project, opts);
        let event = match &baseline {
            Some(base) => delta_event(base, &current),
            None => snapshot_event(&current),
        };

        let line = serde_json::to_string(&event).unwrap_or_default();
        if let Err(e) = writeln!(out, "{line}").and_then(|()| out.flush()) {
            eprintln!("error: writing event: {e}");
            return 2;
        }
        if !watch.quiet {
            eprintln!("{}", summary_line(&event));
        }
        if let Some(url) = &watch.webhook {
            post_event(url, &line);
        }

        baseline = Some(current);
        runs += 1;
        if watch.max_runs.is_some_and(|max| runs >= max) {
            break;
        }
        std::thread::sleep(watch.interval);
    }
    0
}

fn open_append(path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
}

fn post_event(url: &str, body: &str) {
    let (host, path) = match split_https_url(url) {
        Ok(parts) => parts,
        Err(e) => {
            eprintln!("warning: webhook: {e}");
            return;
        }
    };
    match crate::http::https_post(&host, &path, "application/json", body) {
        Ok(_) => {}
        Err(e) => eprintln!("warning: webhook POST failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Outdated, SecurityFinding, Vuln};

    fn finding(id: &str) -> SecurityFinding {
        SecurityFinding {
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
                id: id.to_string(),
                summary: "bad".to_string(),
                aliases: vec![],
                severity: Some("HIGH".to_string()),
                fixed: None,
                published: None,
                cvss: None,
                epss: None,
            }],
        }
    }

    fn report(security: Vec<SecurityFinding>, outdated: Vec<Outdated>) -> Report {
        Report {
            project: "demo".to_string(),
            total: 0,
            outdated,
            security,
            errors: 0,
            lookup_errors: Vec::new(),
            security_errors: 0,
            security_summary: None,
            timed_out: false,
            unused: vec![],
            usage_complete: true,
            audit: None,
            dependabot: None,
        }
    }

    fn outdated(name: &str) -> Outdated {
        Outdated {
            ecosystem: "cargo",
            name: name.to_string(),
            current: "1.0.0".to_string(),
            latest: "1.1.0".to_string(),
            dev: None,
            alias: None,
            repo: None,
            bump: Some(crate::model::Bump::Minor),
            changelog: None,
            usage: None,
        }
    }

    #[test]
    fn snapshot_counts_findings_and_outdated() {
        let event = snapshot_event(&report(vec![finding("GHSA-a")], vec![outdated("a")]));
        assert_eq!(event["type"], "snapshot");
        assert_eq!(event["security"]["findings"], 1);
        assert_eq!(event["security"]["advisories"], 1);
        assert_eq!(event["outdated"], 1);
    }

    #[test]
    fn delta_reports_new_and_fixed_advisories() {
        let base = report(vec![finding("GHSA-a"), finding("GHSA-b")], vec![]);
        let cur = report(
            vec![finding("GHSA-b"), finding("GHSA-c")],
            vec![outdated("x")],
        );
        let event = delta_event(&base, &cur);
        assert_eq!(event["type"], "delta");
        assert_eq!(event["security"]["new"].as_array().unwrap().len(), 1);
        assert_eq!(event["security"]["fixed"].as_array().unwrap().len(), 1);
        assert_eq!(event["outdated"]["added"].as_array().unwrap().len(), 1);
        assert_eq!(event["outdated"]["removed"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn split_https_url_keeps_path() {
        let (host, path) = split_https_url("https://example.com/hooks/1").unwrap();
        assert_eq!(host, "example.com");
        assert_eq!(path, "/hooks/1");
        let (host, path) = split_https_url("https://example.com").unwrap();
        assert_eq!((host.as_str(), path.as_str()), ("example.com", "/"));
        assert!(split_https_url("http://example.com").is_err());
    }
}
