//! Prometheus / OpenMetrics text exposition for a scan report.
//!
//! The output is the plain text format understood by Prometheus, Pushgateway
//! and VictoriaMetrics (`/api/v1/import/prometheus`). Everything is a gauge: a
//! report is a single snapshot, not a counter that grows across runs.

use crate::scan::Report;
use std::collections::BTreeMap;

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

    out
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
                vulns: vec![Vuln {
                    id: "GHSA-a".to_string(),
                    summary: "bad".to_string(),
                    aliases: vec![],
                    severity: Some("HIGH".to_string()),
                }],
            }],
            errors: 1,
            security_errors: 2,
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
}
