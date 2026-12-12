//! Metrics exposition for a scan report.
//!
//! [`exposition`] renders the Prometheus / OpenMetrics text format understood
//! by Prometheus, Pushgateway and VictoriaMetrics
//! (`/api/v1/import/prometheus`). [`otel`] renders the same series as OTLP/HTTP
//! JSON (`ExportMetricsServiceRequest`). Report fields are gauges: a report is a
//! single snapshot. The lookup counters below are process-wide and cumulative,
//! so they are exported as counters / monotonic sums.

use crate::scan::Report;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

/// Process-wide lookup counters. They are cumulative for the life of the
/// process, which is exactly what a Prometheus `_total` counter means.
#[derive(Default)]
pub struct Lookups {
    /// HTTP requests actually issued.
    pub requests: AtomicU64,
    /// Replies answered `304 Not Modified` (a conditional request hit).
    pub revalidated: AtomicU64,
    /// Bodies served from the on-disk HTTP cache.
    pub body_cache_hits: AtomicU64,
    /// Callers that shared another caller's in-flight lookup.
    pub coalesced: AtomicU64,
    /// Registry lookups answered from the TTL cache.
    pub registry_cache_hits: AtomicU64,
    /// Lookups answered from the negative cache (known missing).
    pub negative_cache_hits: AtomicU64,
    /// Lookups answered from a cached parsed view instead of re-parsing.
    pub structural_cache_hits: AtomicU64,
    /// Response body bytes received.
    pub body_bytes: AtomicU64,
    /// Non-empty worker batches the registry stage was planned into.
    pub batches: AtomicU64,
    /// Dependencies distributed across those batches.
    pub batched: AtomicU64,
    /// Worker microseconds spent idle waiting for in-flight registry requests.
    pub idle_worker_micros: AtomicU64,
}

pub static LOOKUPS: LazyLock<Lookups> = LazyLock::new(Lookups::default);

/// Per-host request count and time spent waiting for replies (microseconds).
#[derive(Default, Clone, Copy)]
pub struct HostStat {
    pub requests: u64,
    pub micros: u64,
}

static HOST_STATS: LazyLock<Mutex<BTreeMap<String, HostStat>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn bump(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

/// Record one issued request to `host` and how long its reply took.
pub fn note_request(host: &str, micros: u64) {
    bump(&LOOKUPS.requests);
    let mut table = HOST_STATS.lock().unwrap();
    let stat = table.entry(host.to_string()).or_default();
    stat.requests = stat.requests.saturating_add(1);
    stat.micros = stat.micros.saturating_add(micros);
}

pub fn note_not_modified() {
    bump(&LOOKUPS.revalidated);
}

pub fn note_body_hit() {
    bump(&LOOKUPS.body_cache_hits);
}

pub fn note_coalesced() {
    bump(&LOOKUPS.coalesced);
}

pub fn note_registry_cache_hit() {
    bump(&LOOKUPS.registry_cache_hits);
}

/// Record a lookup answered from the negative cache without touching the network.
pub fn note_negative_cache_hit() {
    bump(&LOOKUPS.negative_cache_hits);
}

/// Record one lookup answered from a cached parsed view (no re-parse).
pub fn note_structural_cache_hit() {
    bump(&LOOKUPS.structural_cache_hits);
}

pub fn note_body_bytes(bytes: usize) {
    LOOKUPS
        .body_bytes
        .fetch_add(bytes as u64, Ordering::Relaxed);
}

pub fn note_batch(members: usize) {
    bump(&LOOKUPS.batches);
    LOOKUPS.batched.fetch_add(members as u64, Ordering::Relaxed);
}

/// Record microseconds workers spent idle waiting for in-flight registry
/// requests (the straggler tail after the shared queue drained).
pub fn note_idle_micros(micros: u64) {
    LOOKUPS
        .idle_worker_micros
        .fetch_add(micros, Ordering::Relaxed);
}

/// Escape a Prometheus label value (backslash, quote, newline).
fn escape_label(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            other => out.push(other),
        }
    }
    out
}

/// Bucket an advisory severity into a stable label value.
fn severity_bucket(value: Option<&str>) -> &'static str {
    match value.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("critical") => "critical",
        Some("high") => "high",
        Some("medium" | "moderate") => "moderate",
        Some("low") => "low",
        Some(other) if !other.is_empty() => "other",
        _ => "unknown",
    }
}

fn header(out: &mut String, name: &str, help: &str) {
    out.push_str(&format!("# HELP {name} {help}\n# TYPE {name} gauge\n"));
}

fn counter_header(out: &mut String, name: &str, help: &str) {
    out.push_str(&format!("# HELP {name} {help}\n# TYPE {name} counter\n"));
}

fn sample(out: &mut String, name: &str, labels: &[(&str, &str)], value: &str) {
    if labels.is_empty() {
        out.push_str(&format!("{name} {value}\n"));
        return;
    }
    out.push_str(name);
    out.push('{');
    for (index, (key, val)) in labels.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&format!("{key}=\"{}\"", escape_label(val)));
    }
    out.push_str(&format!("}} {value}\n"));
}

/// Render the report as Prometheus text exposition.
///
/// `project` becomes the `project` label; callers pass a basename so metric
/// cardinality stays bounded and labels never carry versions or advisory ids.
pub fn exposition(report: &Report, project: &str, duration_secs: f64) -> String {
    let mut out = String::new();

    header(
        &mut out,
        "deps_watch_dependencies_total",
        "Direct dependencies scanned.",
    );
    sample(
        &mut out,
        "deps_watch_dependencies_total",
        &[("project", project)],
        &report.total.to_string(),
    );

    header(
        &mut out,
        "deps_watch_outdated_total",
        "Direct dependencies with a newer version.",
    );
    sample(
        &mut out,
        "deps_watch_outdated_total",
        &[("project", project)],
        &report.outdated.len().to_string(),
    );

    let mut by_bump: BTreeMap<(String, String), usize> = BTreeMap::new();
    for dep in &report.outdated {
        let bump = dep.bump.map(|b| b.as_str()).unwrap_or("unknown");
        *by_bump
            .entry((dep.ecosystem.to_string(), bump.to_string()))
            .or_default() += 1;
    }
    if !by_bump.is_empty() {
        header(
            &mut out,
            "deps_watch_outdated_by_bump_total",
            "Outdated dependencies by ecosystem and bump kind.",
        );
        for ((ecosystem, bump), value) in &by_bump {
            sample(
                &mut out,
                "deps_watch_outdated_by_bump_total",
                &[
                    ("project", project),
                    ("ecosystem", ecosystem.as_str()),
                    ("bump", bump.as_str()),
                ],
                &value.to_string(),
            );
        }
    }

    let mut advisories: BTreeMap<(String, &'static str), usize> = BTreeMap::new();
    for finding in &report.security {
        for vuln in &finding.vulns {
            *advisories
                .entry((
                    finding.ecosystem.to_string(),
                    severity_bucket(vuln.severity.as_deref()),
                ))
                .or_default() += 1;
        }
    }
    if !advisories.is_empty() {
        header(
            &mut out,
            "deps_watch_advisories_total",
            "Security advisories by ecosystem and severity.",
        );
        for ((ecosystem, severity), value) in &advisories {
            sample(
                &mut out,
                "deps_watch_advisories_total",
                &[
                    ("project", project),
                    ("ecosystem", ecosystem.as_str()),
                    ("severity", *severity),
                ],
                &value.to_string(),
            );
        }
    }

    if let Some(audit) = &report.audit {
        let mut kinds: BTreeMap<(String, &'static str), usize> = BTreeMap::new();
        for finding in &audit.findings {
            *kinds
                .entry((finding.ecosystem.to_string(), finding.kind.as_str()))
                .or_default() += 1;
        }
        if !kinds.is_empty() {
            header(
                &mut out,
                "deps_watch_audit_findings_total",
                "Consolidated audit findings by ecosystem and kind.",
            );
            for ((ecosystem, kind), value) in &kinds {
                sample(
                    &mut out,
                    "deps_watch_audit_findings_total",
                    &[
                        ("project", project),
                        ("ecosystem", ecosystem.as_str()),
                        ("kind", *kind),
                    ],
                    &value.to_string(),
                );
            }
        }
    }

    header(
        &mut out,
        "deps_watch_scan_errors_total",
        "Lookup failures by kind.",
    );
    sample(
        &mut out,
        "deps_watch_scan_errors_total",
        &[("project", project), ("kind", "registry")],
        &report.errors.to_string(),
    );
    sample(
        &mut out,
        "deps_watch_scan_errors_total",
        &[("project", project), ("kind", "security")],
        &report.security_errors.to_string(),
    );

    header(
        &mut out,
        "deps_watch_scan_timed_out",
        "1 when the scan hit its deadline.",
    );
    sample(
        &mut out,
        "deps_watch_scan_timed_out",
        &[("project", project)],
        if report.timed_out { "1" } else { "0" },
    );

    header(
        &mut out,
        "deps_watch_scan_duration_seconds",
        "Wall-clock scan duration in seconds.",
    );
    sample(
        &mut out,
        "deps_watch_scan_duration_seconds",
        &[("project", project)],
        &format!("{duration_secs}"),
    );

    exposition_lookup_counters(&mut out);

    out
}

/// Append the process-wide lookup counters. They carry no `project` label:
/// they describe the network work this process did, not one report.
fn exposition_lookup_counters(out: &mut String) {
    fn val(counter: &AtomicU64) -> String {
        counter.load(Ordering::Relaxed).to_string()
    }

    counter_header(
        out,
        "deps_watch_http_requests_total",
        "HTTP requests issued, including revalidations.",
    );
    sample(
        out,
        "deps_watch_http_requests_total",
        &[],
        &val(&LOOKUPS.requests),
    );

    counter_header(
        out,
        "deps_watch_http_revalidated_total",
        "Replies answered `304 Not Modified`.",
    );
    sample(
        out,
        "deps_watch_http_revalidated_total",
        &[],
        &val(&LOOKUPS.revalidated),
    );

    counter_header(
        out,
        "deps_watch_http_body_cache_hits_total",
        "Bodies served from the on-disk HTTP cache.",
    );
    sample(
        out,
        "deps_watch_http_body_cache_hits_total",
        &[],
        &val(&LOOKUPS.body_cache_hits),
    );

    counter_header(
        out,
        "deps_watch_lookup_coalesced_total",
        "Callers that shared another caller's in-flight lookup.",
    );
    sample(
        out,
        "deps_watch_lookup_coalesced_total",
        &[],
        &val(&LOOKUPS.coalesced),
    );

    counter_header(
        out,
        "deps_watch_lookup_registry_cache_hits_total",
        "Registry lookups answered from the TTL cache.",
    );
    sample(
        out,
        "deps_watch_lookup_registry_cache_hits_total",
        &[],
        &val(&LOOKUPS.registry_cache_hits),
    );

    counter_header(
        out,
        "deps_watch_lookup_negative_cache_hits_total",
        "Lookups answered from the negative (known-missing) cache.",
    );
    sample(
        out,
        "deps_watch_lookup_negative_cache_hits_total",
        &[],
        &val(&LOOKUPS.negative_cache_hits),
    );

    counter_header(
        out,
        "deps_watch_lookup_structural_cache_hits_total",
        "Lookups answered from a cached parsed view (no re-parse).",
    );
    sample(
        out,
        "deps_watch_lookup_structural_cache_hits_total",
        &[],
        &val(&LOOKUPS.structural_cache_hits),
    );

    counter_header(
        out,
        "deps_watch_http_body_bytes_total",
        "Response body bytes received.",
    );
    sample(
        out,
        "deps_watch_http_body_bytes_total",
        &[],
        &val(&LOOKUPS.body_bytes),
    );

    counter_header(
        out,
        "deps_watch_scan_batches_total",
        "Non-empty host work groups the registry stage was split into.",
    );
    sample(
        out,
        "deps_watch_scan_batches_total",
        &[],
        &val(&LOOKUPS.batches),
    );

    counter_header(
        out,
        "deps_watch_scan_batched_dependencies_total",
        "Dependencies distributed across those host work groups.",
    );
    sample(
        out,
        "deps_watch_scan_batched_dependencies_total",
        &[],
        &val(&LOOKUPS.batched),
    );

    counter_header(
        out,
        "deps_watch_idle_worker_micros_total",
        "Worker microseconds spent idle waiting for in-flight registry requests.",
    );
    sample(
        out,
        "deps_watch_idle_worker_micros_total",
        &[],
        &val(&LOOKUPS.idle_worker_micros),
    );

    let hosts: Vec<(String, HostStat)> = HOST_STATS
        .lock()
        .unwrap()
        .iter()
        .map(|(host, stat)| (host.clone(), *stat))
        .collect();
    if hosts.is_empty() {
        return;
    }
    counter_header(
        out,
        "deps_watch_http_requests_by_host_total",
        "HTTP requests by host.",
    );
    counter_header(
        out,
        "deps_watch_http_request_micros_by_host_total",
        "Microseconds spent waiting for replies, by host.",
    );
    for (host, stat) in hosts {
        sample(
            out,
            "deps_watch_http_requests_by_host_total",
            &[("host", host.as_str())],
            &stat.requests.to_string(),
        );
        sample(
            out,
            "deps_watch_http_request_micros_by_host_total",
            &[("host", host.as_str())],
            &stat.micros.to_string(),
        );
    }
}

fn otel_attributes(pairs: &[(&str, &str)]) -> Vec<serde_json::Value> {
    pairs
        .iter()
        .map(|(key, value)| {
            serde_json::json!({
                "key": *key,
                "value": { "stringValue": *value },
            })
        })
        .collect()
}

fn otel_point(pairs: &[(&str, &str)], value: String) -> serde_json::Value {
    serde_json::json!({
        "asInt": value,
        "attributes": otel_attributes(pairs),
    })
}

fn otel_double_point(pairs: &[(&str, &str)], value: f64) -> serde_json::Value {
    serde_json::json!({
        "asDouble": value,
        "attributes": otel_attributes(pairs),
    })
}

fn otel_gauge(name: &str, help: &str, points: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "description": help,
        "unit": "1",
        "gauge": { "dataPoints": points },
    })
}

fn otel_sum(name: &str, help: &str, points: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({
        "name": name,
        "description": help,
        "unit": "1",
        "sum": {
            "dataPoints": points,
            "aggregationTemporality": 2,
            "isMonotonic": true,
        },
    })
}

/// Render the report's series as an OTLP/HTTP JSON payload.
///
/// The metric names, labels and values match [`exposition`] so an OTLP backend
/// sees the same series as a Prometheus scrape. Report fields become gauges;
/// the process-wide lookup counters become cumulative monotonic sums.
pub fn otel(report: &Report, project: &str, duration_secs: f64) -> String {
    let mut metrics: Vec<serde_json::Value> = Vec::new();

    metrics.push(otel_gauge(
        "deps_watch_dependencies_total",
        "Direct dependencies scanned.",
        vec![otel_point(
            &[("project", project)],
            report.total.to_string(),
        )],
    ));

    metrics.push(otel_gauge(
        "deps_watch_outdated_total",
        "Direct dependencies with a newer version.",
        vec![otel_point(
            &[("project", project)],
            report.outdated.len().to_string(),
        )],
    ));

    let mut by_bump: BTreeMap<(String, String), usize> = BTreeMap::new();
    for dep in &report.outdated {
        let bump = dep.bump.map(|b| b.as_str()).unwrap_or("unknown");
        *by_bump
            .entry((dep.ecosystem.to_string(), bump.to_string()))
            .or_default() += 1;
    }
    if !by_bump.is_empty() {
        let points = by_bump
            .iter()
            .map(|((ecosystem, bump), value)| {
                otel_point(
                    &[
                        ("project", project),
                        ("ecosystem", ecosystem.as_str()),
                        ("bump", bump.as_str()),
                    ],
                    value.to_string(),
                )
            })
            .collect();
        metrics.push(otel_gauge(
            "deps_watch_outdated_by_bump_total",
            "Outdated dependencies by ecosystem and bump kind.",
            points,
        ));
    }

    let mut advisories: BTreeMap<(String, &'static str), usize> = BTreeMap::new();
    for finding in &report.security {
        for vuln in &finding.vulns {
            *advisories
                .entry((
                    finding.ecosystem.to_string(),
                    severity_bucket(vuln.severity.as_deref()),
                ))
                .or_default() += 1;
        }
    }
    if !advisories.is_empty() {
        let points = advisories
            .iter()
            .map(|((ecosystem, severity), value)| {
                otel_point(
                    &[
                        ("project", project),
                        ("ecosystem", ecosystem.as_str()),
                        ("severity", *severity),
                    ],
                    value.to_string(),
                )
            })
            .collect();
        metrics.push(otel_gauge(
            "deps_watch_advisories_total",
            "Security advisories by ecosystem and severity.",
            points,
        ));
    }

    if let Some(audit) = &report.audit {
        let mut kinds: BTreeMap<(String, &'static str), usize> = BTreeMap::new();
        for finding in &audit.findings {
            *kinds
                .entry((finding.ecosystem.to_string(), finding.kind.as_str()))
                .or_default() += 1;
        }
        if !kinds.is_empty() {
            let points = kinds
                .iter()
                .map(|((ecosystem, kind), value)| {
                    otel_point(
                        &[
                            ("project", project),
                            ("ecosystem", ecosystem.as_str()),
                            ("kind", *kind),
                        ],
                        value.to_string(),
                    )
                })
                .collect();
            metrics.push(otel_gauge(
                "deps_watch_audit_findings_total",
                "Consolidated audit findings by ecosystem and kind.",
                points,
            ));
        }
    }

    metrics.push(otel_gauge(
        "deps_watch_scan_errors_total",
        "Lookup failures by kind.",
        vec![
            otel_point(
                &[("project", project), ("kind", "registry")],
                report.errors.to_string(),
            ),
            otel_point(
                &[("project", project), ("kind", "security")],
                report.security_errors.to_string(),
            ),
        ],
    ));

    metrics.push(otel_gauge(
        "deps_watch_scan_timed_out",
        "1 when the scan hit its deadline.",
        vec![otel_point(
            &[("project", project)],
            if report.timed_out { "1" } else { "0" }.to_string(),
        )],
    ));

    metrics.push(serde_json::json!({
        "name": "deps_watch_scan_duration_seconds",
        "description": "Wall-clock scan duration in seconds.",
        "unit": "s",
        "gauge": {
            "dataPoints": [otel_double_point(&[("project", project)], duration_secs)],
        },
    }));

    let val = |counter: &AtomicU64| counter.load(Ordering::Relaxed).to_string();
    metrics.push(otel_sum(
        "deps_watch_http_requests_total",
        "HTTP requests issued, including revalidations.",
        vec![otel_point(&[], val(&LOOKUPS.requests))],
    ));
    metrics.push(otel_sum(
        "deps_watch_http_revalidated_total",
        "Replies answered `304 Not Modified`.",
        vec![otel_point(&[], val(&LOOKUPS.revalidated))],
    ));
    metrics.push(otel_sum(
        "deps_watch_http_body_cache_hits_total",
        "Bodies served from the on-disk HTTP cache.",
        vec![otel_point(&[], val(&LOOKUPS.body_cache_hits))],
    ));
    metrics.push(otel_sum(
        "deps_watch_lookup_coalesced_total",
        "Callers that shared another caller's in-flight lookup.",
        vec![otel_point(&[], val(&LOOKUPS.coalesced))],
    ));
    metrics.push(otel_sum(
        "deps_watch_lookup_registry_cache_hits_total",
        "Registry lookups answered from the TTL cache.",
        vec![otel_point(&[], val(&LOOKUPS.registry_cache_hits))],
    ));
    metrics.push(otel_sum(
        "deps_watch_lookup_negative_cache_hits_total",
        "Lookups answered from the negative (known-missing) cache.",
        vec![otel_point(&[], val(&LOOKUPS.negative_cache_hits))],
    ));
    metrics.push(otel_sum(
        "deps_watch_lookup_structural_cache_hits_total",
        "Lookups answered from a cached parsed view (no re-parse).",
        vec![otel_point(&[], val(&LOOKUPS.structural_cache_hits))],
    ));
    metrics.push(otel_sum(
        "deps_watch_http_body_bytes_total",
        "Response body bytes received.",
        vec![otel_point(&[], val(&LOOKUPS.body_bytes))],
    ));
    metrics.push(otel_sum(
        "deps_watch_scan_batches_total",
        "Non-empty host work groups the registry stage was split into.",
        vec![otel_point(&[], val(&LOOKUPS.batches))],
    ));
    metrics.push(otel_sum(
        "deps_watch_scan_batched_dependencies_total",
        "Dependencies distributed across those host work groups.",
        vec![otel_point(&[], val(&LOOKUPS.batched))],
    ));
    metrics.push(otel_sum(
        "deps_watch_idle_worker_micros_total",
        "Worker microseconds spent idle waiting for in-flight registry requests.",
        vec![otel_point(&[], val(&LOOKUPS.idle_worker_micros))],
    ));

    let hosts: Vec<(String, HostStat)> = HOST_STATS
        .lock()
        .unwrap()
        .iter()
        .map(|(host, stat)| (host.clone(), *stat))
        .collect();
    if !hosts.is_empty() {
        let requests = hosts
            .iter()
            .map(|(host, stat)| otel_point(&[("host", host.as_str())], stat.requests.to_string()))
            .collect();
        metrics.push(otel_sum(
            "deps_watch_http_requests_by_host_total",
            "HTTP requests by host.",
            requests,
        ));
        let micros = hosts
            .iter()
            .map(|(host, stat)| otel_point(&[("host", host.as_str())], stat.micros.to_string()))
            .collect();
        metrics.push(otel_sum(
            "deps_watch_http_request_micros_by_host_total",
            "Microseconds spent waiting for replies, by host.",
            micros,
        ));
    }

    let payload = serde_json::json!({
        "resourceMetrics": [{
            "resource": {
                "attributes": [{
                    "key": "service.name",
                    "value": { "stringValue": "deps-watch" },
                }],
            },
            "scopeMetrics": [{
                "scope": {
                    "name": "deps-watch",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "metrics": metrics,
            }],
        }],
    });
    serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::{Finding, Kind};
    use crate::model::{Bump, Outdated, SecurityFinding, Vuln};

    fn report() -> Report {
        Report {
            project: "demo".to_string(),
            total: 3,
            outdated: vec![
                Outdated {
                    ecosystem: "cargo",
                    name: "a".to_string(),
                    current: "1.0.0".to_string(),
                    latest: "2.0.0".to_string(),
                    dev: None,
                    alias: None,
                    repo: None,
                    bump: Some(Bump::Major),
                    changelog: None,
                    usage: None,
                },
                Outdated {
                    ecosystem: "cargo",
                    name: "b".to_string(),
                    current: "1.0.0".to_string(),
                    latest: "1.0.1".to_string(),
                    dev: None,
                    alias: None,
                    repo: None,
                    bump: Some(Bump::Patch),
                    changelog: None,
                    usage: None,
                },
            ],
            security: vec![SecurityFinding {
                ecosystem: "cargo",
                name: "a".to_string(),
                current: "1.0.0".to_string(),
                indirect: false,
                dev: None,
                usage: None,
                path: Vec::new(),
                paths: Vec::new(),
                risk: crate::model::Risk::default(),
                provenance: None,
                vulns: vec![Vuln {
                    id: "GHSA-a".to_string(),
                    summary: "bad".to_string(),
                    aliases: vec![],
                    severity: Some("HIGH".to_string()),
                    fixed: None,
                    published: None,
                    cvss: None,
                    epss: None,
                }],
            }],
            errors: 1,
            lookup_errors: Vec::new(),
            security_errors: 2,
            security_summary: None,
            timed_out: false,
            unused: vec![],
            usage_complete: true,
            audit: Some(crate::audit::Report {
                findings: vec![Finding {
                    ecosystem: "cargo",
                    name: "a".to_string(),
                    version: "1.0.0".to_string(),
                    kind: Kind::Yanked,
                    id: None,
                    detail: "yanked".to_string(),
                    severity: None,
                    indirect: false,
                }],
                licenses: vec![],
                errors: 0,
                truncated: false,
            }),
            dependabot: None,
        }
    }

    #[test]
    fn renders_core_families() {
        let text = exposition(&report(), "demo", 0.5);
        for needle in [
            "# HELP deps_watch_dependencies_total",
            "# TYPE deps_watch_outdated_total gauge",
            "deps_watch_outdated_by_bump_total{project=\"demo\",ecosystem=\"cargo\",bump=\"major\"} 1",
            "deps_watch_advisories_total{project=\"demo\",ecosystem=\"cargo\",severity=\"high\"} 1",
            "deps_watch_audit_findings_total{project=\"demo\",ecosystem=\"cargo\",kind=\"yanked\"} 1",
            "deps_watch_scan_errors_total{project=\"demo\",kind=\"registry\"} 1",
            "deps_watch_scan_errors_total{project=\"demo\",kind=\"security\"} 2",
            "deps_watch_scan_timed_out{project=\"demo\"} 0",
            "deps_watch_scan_duration_seconds{project=\"demo\"} 0.5",
        ] {
            assert!(text.contains(needle), "missing `{needle}` in:\n{text}");
        }
    }

    #[test]
    fn omits_absent_families_and_escapes_labels() {
        let mut report = report();
        report.outdated.clear();
        report.security.clear();
        report.audit = None;
        let text = exposition(&report, "a\"b\\c\nd", 1.0);
        assert!(!text.contains("deps_watch_outdated_by_bump_total"));
        assert!(!text.contains("deps_watch_advisories_total"));
        assert!(!text.contains("deps_watch_audit_findings_total"));
        assert!(
            text.contains("deps_watch_dependencies_total{project=\"a\\\"b\\\\c\\nd\"} 3"),
            "label not escaped:\n{text}"
        );
    }

    #[test]
    fn lookup_counters_reach_the_exposition() {
        note_request("metrics-test.invalid", 1_500);
        note_not_modified();
        note_body_hit();
        note_coalesced();
        note_registry_cache_hit();
        note_body_bytes(2_048);
        note_batch(3);
        note_idle_micros(7);
        note_structural_cache_hit();

        let text = exposition(&report(), "demo", 0.5);
        for needle in [
            "# TYPE deps_watch_http_requests_total counter",
            "deps_watch_http_requests_by_host_total{host=\"metrics-test.invalid\"} 1",
            "# TYPE deps_watch_http_request_micros_by_host_total counter",
            "# TYPE deps_watch_http_revalidated_total counter",
            "# TYPE deps_watch_http_body_cache_hits_total counter",
            "# TYPE deps_watch_lookup_coalesced_total counter",
            "# TYPE deps_watch_lookup_registry_cache_hits_total counter",
            "# TYPE deps_watch_lookup_negative_cache_hits_total counter",
            "# TYPE deps_watch_lookup_structural_cache_hits_total counter",
            "# TYPE deps_watch_http_body_bytes_total counter",
            "# TYPE deps_watch_scan_batches_total counter",
            "# TYPE deps_watch_scan_batched_dependencies_total counter",
            "# TYPE deps_watch_idle_worker_micros_total counter",
        ] {
            assert!(text.contains(needle), "missing `{needle}` in:\n{text}");
        }
    }

    fn find_metric<'a>(metrics: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
        metrics
            .as_array()
            .expect("metrics array")
            .iter()
            .find(|metric| metric["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("metric `{name}` not found"))
    }

    #[test]
    fn otel_renders_valid_json_with_matching_series() {
        let text = otel(&report(), "demo", 0.5);
        assert!(
            !text.contains('@'),
            "unexpected `@` in OTel payload:\n{text}"
        );
        let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        let metrics = &value["resourceMetrics"][0]["scopeMetrics"][0]["metrics"];

        let service =
            &value["resourceMetrics"][0]["resource"]["attributes"][0]["value"]["stringValue"];
        assert_eq!(service.as_str(), Some("deps-watch"));

        let dependencies = find_metric(metrics, "deps_watch_dependencies_total");
        let point = &dependencies["gauge"]["dataPoints"][0];
        assert_eq!(point["asInt"].as_str(), Some("3"));
        assert_eq!(
            point["attributes"][0]["value"]["stringValue"].as_str(),
            Some("demo")
        );

        let duration = find_metric(metrics, "deps_watch_scan_duration_seconds");
        assert_eq!(
            duration["gauge"]["dataPoints"][0]["asDouble"].as_f64(),
            Some(0.5)
        );

        let advisories = find_metric(metrics, "deps_watch_advisories_total");
        assert_eq!(
            advisories["gauge"]["dataPoints"][0]["asInt"].as_str(),
            Some("1")
        );
    }

    #[test]
    fn otel_lookup_counters_are_monotonic_sums() {
        note_request("otel-test.invalid", 1_000);
        let text = otel(&report(), "demo", 0.5);
        let value: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        let metrics = &value["resourceMetrics"][0]["scopeMetrics"][0]["metrics"];

        let requests = find_metric(metrics, "deps_watch_http_requests_total");
        let sum = &requests["sum"];
        assert_eq!(sum["aggregationTemporality"].as_i64(), Some(2));
        assert_eq!(sum["isMonotonic"].as_bool(), Some(true));
        assert!(sum["dataPoints"][0]["asInt"].is_string());

        let host = find_metric(metrics, "deps_watch_http_requests_by_host_total");
        assert_eq!(host["sum"]["isMonotonic"].as_bool(), Some(true));
    }
}
