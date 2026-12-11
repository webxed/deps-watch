//! SARIF 2.1.0, CycloneDX 1.5, Markdown and static HTML exporters.

use crate::audit::Kind;
use crate::delta::{self, Finding};
use crate::model::{Bump, Dep};
use crate::scan::Report;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// SARIF 2.1.0 document for the security findings in `report`.
pub fn sarif(report: &Report, project: &str) -> Value {
    let findings = delta::findings(report);
    let mut rules = Vec::with_capacity(findings.len());
    let mut results = Vec::with_capacity(findings.len());
    for finding in &findings {
        rules.push(rule(finding));
        results.push(result(finding, project));
    }
    // Registry audit findings (yanked/deprecated/licensed) are not OSV
    // advisories, so they do not collide with the security results above.
    if let Some(audit) = &report.audit {
        for finding in &audit.findings {
            if finding.id.is_some() {
                // Derived from an advisory already listed by `delta::findings`.
                continue;
            }
            rules.push(audit_rule(finding));
            results.push(audit_result(finding, project));
        }
    }
    json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "deps-watch",
                    "informationUri": "https://github.com/webxed/deps-watch",
                    "version": env!("CARGO_PKG_VERSION"),
                    "rules": rules
                }
            },
            "results": results
        }]
    })
}

fn rule(finding: &Finding) -> Value {
    json!({
        "id": finding.fingerprint,
        "name": finding.advisory,
        "shortDescription": { "text": format!("{} {}", finding.package, finding.advisory) },
        "help": { "text": finding.summary }
    })
}

fn result(finding: &Finding, project: &str) -> Value {
    json!({
        "ruleId": finding.fingerprint,
        "level": level(finding.severity.as_deref()),
        "message": {
            "text": format!(
                "[{}] {} {}: {}",
                finding.ecosystem, finding.package, finding.advisory, finding.summary
            )
        },
        "partialFingerprints": { "depsWatchFingerprint/v1": finding.fingerprint },
        "locations": [{
            "physicalLocation": {
                "artifactLocation": { "uri": project }
            }
        }]
    })
}

fn level(severity: Option<&str>) -> &'static str {
    match severity.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("critical" | "high") => "error",
        Some("medium" | "moderate") => "warning",
        _ => "note",
    }
}

fn audit_rule_id(finding: &crate::audit::Finding) -> String {
    format!(
        "audit:{}:{}:{}:{}",
        finding.kind.as_str(),
        finding.ecosystem,
        finding.name,
        finding.version
    )
}

fn audit_rule(finding: &crate::audit::Finding) -> Value {
    json!({
        "id": audit_rule_id(finding),
        "name": finding.kind.as_str(),
        "shortDescription": { "text": format!("{} {} {}", finding.ecosystem, finding.name, finding.version) },
        "help": { "text": finding.detail }
    })
}

fn audit_result(finding: &crate::audit::Finding, project: &str) -> Value {
    json!({
        "ruleId": audit_rule_id(finding),
        "level": "warning",
        "message": {
            "text": format!(
                "[{}] {} {}: {} — {}",
                finding.ecosystem,
                finding.name,
                finding.version,
                finding.kind.as_str(),
                finding.detail
            )
        },
        "partialFingerprints": { "depsWatchAudit/v1": audit_rule_id(finding) },
        "locations": [{
            "physicalLocation": {
                "artifactLocation": { "uri": project }
            }
        }]
    })
}

/// CycloneDX 1.5 SBOM for every declared dependency of `report.project`.
pub fn cyclonedx(report: &Report) -> Value {
    let deps = crate::manifest::scan(std::path::Path::new(&report.project));
    cyclonedx_from(&deps)
}

fn cyclonedx_from(deps: &[Dep]) -> Value {
    let mut components = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for dep in deps {
        if dep.current.is_empty() {
            continue;
        }
        if !seen.insert((dep.name.clone(), dep.current.clone())) {
            continue;
        }
        components.push(json!({
            "type": "library",
            "name": dep.name,
            "version": dep.current,
            "purl": purl(dep.ecosystem, &dep.name, &dep.current),
        }));
    }
    json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "tools": [{
                "name": "deps-watch",
                "version": env!("CARGO_PKG_VERSION")
            }]
        },
        "components": components
    })
}

fn purl(ecosystem: &str, name: &str, version: &str) -> String {
    let kind = match ecosystem {
        "cargo" => "cargo",
        "npm" => "npm",
        "pypi" => "pypi",
        "go" => "golang",
        "composer" => "composer",
        "nuget" => "nuget",
        "ruby" => "gem",
        "maven" => "maven",
        "pub" => "pub",
        _ => "generic",
    };
    format!("pkg:{kind}/{name}@{version}")
}

/// GitHub Actions workflow-command annotations for `report`.
///
/// Each finding becomes one `::level title=…::message` line, which the Actions
/// runner turns into an annotation: critical and high advisories are errors,
/// medium ones warnings, the rest notices, license denials are errors and other
/// audit findings warn, outdated dependencies are notices, and failed lookups
/// are errors. Waived advisory fingerprints are skipped, matching the markdown
/// and HTML summaries.
pub fn github(report: &Report, waived: &std::collections::BTreeSet<String>) -> String {
    let mut out = String::new();
    let mut annotate = |level_name: &str, title: &str, message: &str| {
        out.push_str(&format!(
            "::{level_name} title={}::{}\n",
            gh_escape(title, true),
            gh_escape(message, false)
        ));
    };
    for finding in &report.security {
        for vuln in &finding.vulns {
            if waived_hint(finding, vuln, waived) {
                continue;
            }
            let severity = vuln.severity.as_deref().unwrap_or("unknown");
            let level_name = match level(vuln.severity.as_deref()) {
                "error" => "error",
                "warning" => "warning",
                _ => "notice",
            };
            annotate(
                level_name,
                "deps-watch advisory",
                &format!(
                    "[{}] {} {}: {} ({}) — {}",
                    finding.ecosystem,
                    finding.name,
                    finding.current,
                    vuln.id,
                    severity,
                    vuln.summary
                ),
            );
        }
    }
    if let Some(audit) = &report.audit {
        for finding in &audit.findings {
            let level_name = if finding.kind == Kind::License {
                "error"
            } else {
                "warning"
            };
            annotate(
                level_name,
                "deps-watch audit",
                &format!(
                    "[{}] {} {}: {} — {}",
                    finding.ecosystem,
                    finding.name,
                    finding.version,
                    finding.kind.as_str(),
                    finding.detail
                ),
            );
        }
    }
    for item in &report.outdated {
        let bump = match item.bump {
            Some(Bump::Major) => " (major)",
            Some(Bump::Minor) => " (minor)",
            Some(Bump::Patch) => " (patch)",
            None => "",
        };
        annotate(
            "notice",
            "deps-watch update",
            &format!(
                "[{}] {} {} -> {}{}",
                item.ecosystem, item.name, item.current, item.latest, bump
            ),
        );
    }
    let lookup_errors = report.errors + report.security_errors;
    if lookup_errors > 0 {
        annotate(
            "error",
            "deps-watch lookups",
            &format!("{lookup_errors} lookup error(s)"),
        );
    }
    if report.timed_out {
        annotate(
            "error",
            "deps-watch",
            "scan timed out before every lookup finished",
        );
    }
    out
}

/// Like [`github`], but also announces the manifests changed in this pull
/// request as `notice` annotations, so a CI log names what triggered the scan.
///
/// `None` leaves the annotations untouched; an empty list emits nothing.
pub fn github_with_changed(
    report: &Report,
    waived: &std::collections::BTreeSet<String>,
    changed: Option<&[String]>,
) -> String {
    let mut out = github(report, waived);
    for path in changed.unwrap_or(&[]) {
        out.push_str(&format!(
            "::notice title=deps-watch changed manifest::{}\n",
            gh_escape(path, false)
        ));
    }
    out
}

/// Escape a value for a GitHub workflow command.
///
/// Message data escapes `%`, CR and LF; property values (`title=…`) also escape
/// `:` and `,`, which the runner reserves as separators.
fn gh_escape(value: &str, property: bool) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\r' => out.push_str("%0D"),
            '\n' => out.push_str("%0A"),
            ':' if property => out.push_str("%3A"),
            ',' if property => out.push_str("%2C"),
            other => out.push(other),
        }
    }
    out
}

/// JUnit XML report for CI dashboards.
///
/// One `<testsuite>` per category: an advisory or audit finding is a
/// `<failure>`, a waived advisory is `<skipped>`, a failed lookup is an
/// `<error>`, and an outdated dependency is a passing `<testcase>` whose
/// `<system-out>` records the available update. The document is escaped and
/// built by hand, so there is no XML dependency.
pub fn junit(
    report: &Report,
    project: &str,
    waived: &std::collections::BTreeSet<String>,
) -> String {
    struct Suite {
        name: &'static str,
        tests: usize,
        failures: usize,
        errors: usize,
        skipped: usize,
        body: String,
    }
    let mut suites: Vec<Suite> = Vec::new();

    if report
        .security
        .iter()
        .any(|finding| !finding.vulns.is_empty())
    {
        let mut suite = Suite {
            name: "security",
            tests: 0,
            failures: 0,
            errors: 0,
            skipped: 0,
            body: String::new(),
        };
        for finding in &report.security {
            for vuln in &finding.vulns {
                suite.tests += 1;
                let case = format!("{} {} {}", finding.name, finding.current, vuln.id);
                if waived_hint(finding, vuln, waived) {
                    suite.skipped += 1;
                    suite.body.push_str(&format!(
                        "    <testcase classname=\"security\" name=\"{}\"><skipped message=\"waived\"/></testcase>\n",
                        esc(&case)
                    ));
                } else {
                    suite.failures += 1;
                    let severity = vuln.severity.as_deref().unwrap_or("unknown");
                    suite.body.push_str(&format!(
                        "    <testcase classname=\"security\" name=\"{}\"><failure message=\"{}\" type=\"security\">{}</failure></testcase>\n",
                        esc(&case),
                        esc(&format!("[{severity}] {}", vuln.summary)),
                        esc(&format!(
                            "[{}] {} {}: {} — {}",
                            finding.ecosystem, finding.name, finding.current, vuln.id, vuln.summary
                        )),
                    ));
                }
            }
        }
        suites.push(suite);
    }

    if let Some(audit) = &report.audit
        && !audit.findings.is_empty()
    {
        let mut suite = Suite {
            name: "audit",
            tests: 0,
            failures: 0,
            errors: 0,
            skipped: 0,
            body: String::new(),
        };
        for finding in &audit.findings {
            suite.tests += 1;
            suite.failures += 1;
            suite.body.push_str(&format!(
                "    <testcase classname=\"audit\" name=\"{}\"><failure message=\"{}\" type=\"{}\">{}</failure></testcase>\n",
                esc(&format!(
                    "{} {} {}",
                    finding.name,
                    finding.version,
                    finding.kind.as_str()
                )),
                esc(&finding.detail),
                finding.kind.as_str(),
                esc(&format!(
                    "[{}] {} {}: {} — {}",
                    finding.ecosystem,
                    finding.name,
                    finding.version,
                    finding.kind.as_str(),
                    finding.detail
                )),
            ));
        }
        suites.push(suite);
    }

    if !report.outdated.is_empty() {
        let mut suite = Suite {
            name: "outdated",
            tests: 0,
            failures: 0,
            errors: 0,
            skipped: 0,
            body: String::new(),
        };
        for item in &report.outdated {
            suite.tests += 1;
            let bump = match item.bump {
                Some(Bump::Major) => "major",
                Some(Bump::Minor) => "minor",
                Some(Bump::Patch) => "patch",
                None => "update",
            };
            suite.body.push_str(&format!(
                "    <testcase classname=\"outdated\" name=\"{}\"><system-out>{}</system-out></testcase>\n",
                esc(&format!("{} {} {}", item.name, item.current, item.latest)),
                esc(&format!(
                    "[{}] {} {} -> {} ({bump})",
                    item.ecosystem, item.name, item.current, item.latest
                )),
            ));
        }
        suites.push(suite);
    }

    let lookup_errors = report.errors + report.security_errors;
    if lookup_errors > 0 || report.timed_out {
        let message = match (lookup_errors, report.timed_out) {
            (0, true) => "scan timed out before every lookup finished".to_string(),
            (count, true) => format!("{count} lookup error(s); scan timed out"),
            (count, false) => format!("{count} lookup error(s)"),
        };
        suites.push(Suite {
            name: "lookup",
            tests: 1,
            failures: 0,
            errors: 1,
            skipped: 0,
            body: format!(
                "    <testcase classname=\"lookup\" name=\"registry lookups\"><error message=\"{}\"/></testcase>\n",
                esc(&message)
            ),
        });
    }

    let tests: usize = suites.iter().map(|suite| suite.tests).sum();
    let failures: usize = suites.iter().map(|suite| suite.failures).sum();
    let errors: usize = suites.iter().map(|suite| suite.errors).sum();
    let skipped: usize = suites.iter().map(|suite| suite.skipped).sum();
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<testsuites name=\"{}\" tests=\"{tests}\" failures=\"{failures}\" errors=\"{errors}\" skipped=\"{skipped}\">\n",
        esc(&format!("deps-watch {project}"))
    ));
    for suite in &suites {
        out.push_str(&format!(
            "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" errors=\"{}\" skipped=\"{}\">\n",
            suite.name, suite.tests, suite.failures, suite.errors, suite.skipped
        ));
        out.push_str(&suite.body);
        out.push_str("  </testsuite>\n");
    }
    out.push_str("</testsuites>\n");
    out
}

/// Markdown report for a pull-request comment or a CI step summary.
///
/// The summary stays short and the details are collapsible, so a PR comment is
/// scannable. Rows are capped: a huge report links to the rest by count rather
/// than flooding the comment.
pub fn markdown(
    report: &Report,
    project: &str,
    delta: Option<&crate::delta::Delta>,
    aging: Option<&Value>,
    waived: &std::collections::BTreeSet<String>,
) -> String {
    const MAX_ROWS: usize = 50;

    let mut counts = [0usize; 3];
    for item in &report.outdated {
        match item.bump {
            Some(Bump::Major) => counts[0] += 1,
            Some(Bump::Minor) => counts[1] += 1,
            Some(Bump::Patch) => counts[2] += 1,
            None => {}
        }
    }
    let advisories: usize = report.security.iter().map(|f| f.vulns.len()).sum();

    let mut out = String::new();
    out.push_str(&format!("## deps-watch — `{}`\n\n", md_cell(project)));
    out.push_str("| Metric | Count |\n|---|---|\n");
    out.push_str(&format!("| dependencies | {} |\n", report.total));
    out.push_str(&format!(
        "| outdated | {} ({} major / {} minor / {} patch) |\n",
        report.outdated.len(),
        counts[0],
        counts[1],
        counts[2]
    ));
    if !report.security.is_empty() {
        out.push_str(&format!(
            "| security findings | {} advisory(ies) on {} package(s) |\n",
            advisories,
            report.security.len()
        ));
    }
    if let Some(audit) = &report.audit {
        out.push_str(&format!("| audit findings | {} |\n", audit.findings.len()));
    }
    if !waived.is_empty() {
        out.push_str(&format!("| waived | {} |\n", waived.len()));
    }
    if report.errors + report.security_errors > 0 {
        out.push_str(&format!(
            "| lookup errors | {} |\n",
            report.errors + report.security_errors
        ));
    }
    if report.timed_out {
        out.push_str("| timed out | yes |\n");
    }
    out.push('\n');

    if !report.outdated.is_empty() {
        out.push_str(&format!(
            "<details><summary>Outdated dependencies ({})</summary>\n\n",
            report.outdated.len()
        ));
        out.push_str("| Ecosystem | Package | Current | Latest | Bump |\n|---|---|---|---|---|\n");
        for item in report.outdated.iter().take(MAX_ROWS) {
            let name = match &item.alias {
                Some(alias) => format!("{} (alias {})", item.name, alias),
                None => item.name.clone(),
            };
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                md_cell(item.ecosystem),
                md_cell(&name),
                md_cell(&item.current),
                md_cell(&item.latest),
                item.bump.map_or("—", Bump::as_str)
            ));
        }
        if report.outdated.len() > MAX_ROWS {
            out.push_str(&format!(
                "\n…and {} more.\n",
                report.outdated.len() - MAX_ROWS
            ));
        }
        out.push_str("\n</details>\n\n");
    }

    if !report.security.is_empty() {
        out.push_str(&format!(
            "<details><summary>Security ({})</summary>\n\n",
            advisories
        ));
        out.push_str(
            "| Severity | Advisory | Package | Current | Summary |\n|---|---|---|---|---|\n",
        );
        let mut rows = 0;
        for finding in &report.security {
            for vuln in &finding.vulns {
                if rows == MAX_ROWS {
                    break;
                }
                rows += 1;
                let severity = vuln.severity.as_deref().unwrap_or("unknown");
                let id = if waived_hint(finding, vuln, waived) {
                    format!("{} (waived)", vuln.id)
                } else {
                    vuln.id.clone()
                };
                out.push_str(&format!(
                    "| {} | {} | {} | {} | {} |\n",
                    md_cell(severity),
                    md_cell(&id),
                    md_cell(&finding.name),
                    md_cell(&finding.current),
                    md_cell(&vuln.summary)
                ));
            }
        }
        if advisories > MAX_ROWS {
            out.push_str(&format!("\n…and {} more.\n", advisories - MAX_ROWS));
        }
        out.push_str("\n</details>\n\n");
    }

    if let Some(audit) = &report.audit
        && !audit.findings.is_empty()
    {
        out.push_str(&format!(
            "<details><summary>Audit ({})</summary>\n\n",
            audit.findings.len()
        ));
        out.push_str("| Kind | Package | Version | Detail |\n|---|---|---|---|\n");
        for finding in audit.findings.iter().take(MAX_ROWS) {
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                finding.kind.as_str(),
                md_cell(&finding.name),
                md_cell(&finding.version),
                md_cell(&finding.detail)
            ));
        }
        if audit.findings.len() > MAX_ROWS {
            out.push_str(&format!(
                "\n…and {} more.\n",
                audit.findings.len() - MAX_ROWS
            ));
        }
        out.push_str("\n</details>\n\n");
    }

    if let Some(delta) = delta {
        out.push_str(&format!(
            "<details><summary>Baseline delta ({} new, {} fixed, {} still open)</summary>\n\n",
            delta.new.len(),
            delta.fixed.len(),
            delta.still_open.len()
        ));
        if delta.new.is_empty() && delta.fixed.is_empty() {
            out.push_str("No changes against the baseline.\n");
        }
        if !delta.new.is_empty() {
            out.push_str("**New since the baseline**\n\n| Severity | Advisory | Package | Summary |\n|---|---|---|---|\n");
            for finding in delta.new.iter().take(MAX_ROWS) {
                out.push_str(&format!(
                    "| {} | {} | {} | {} |\n",
                    md_cell(finding.severity.as_deref().unwrap_or("unknown")),
                    md_cell(&finding.advisory),
                    md_cell(&finding.package),
                    md_cell(&finding.summary)
                ));
            }
            out.push('\n');
        }
        if !delta.fixed.is_empty() {
            out.push_str("**Fixed since the baseline**\n\n");
            for finding in delta.fixed.iter().take(MAX_ROWS) {
                out.push_str(&format!(
                    "- {} — {} ({})\n",
                    md_cell(&finding.package),
                    md_cell(&finding.advisory),
                    md_cell(finding.severity.as_deref().unwrap_or("unknown"))
                ));
            }
            out.push('\n');
        }
        out.push_str("</details>\n\n");
    }

    if let Some(aging) = aging
        && let Some(aged) = aging.get("aged").and_then(|value| value.as_array())
        && !aged.is_empty()
    {
        out.push_str(&format!(
            "<details><summary>Aging ({} overdue)</summary>\n\n",
            aged.len()
        ));
        out.push_str(
            "| Package | Advisory | Severity | Age (days) | Threshold |\n|---|---|---|---|---|\n",
        );
        for item in aged.iter().take(MAX_ROWS) {
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                md_cell(item["package"].as_str().unwrap_or("—")),
                md_cell(item["advisory"].as_str().unwrap_or("—")),
                md_cell(item["severity"].as_str().unwrap_or("—")),
                item["age_days"].as_u64().unwrap_or(0),
                item["threshold_days"].as_u64().unwrap_or(0)
            ));
        }
        if aged.len() > MAX_ROWS {
            out.push_str(&format!("\n…and {} more.\n", aged.len() - MAX_ROWS));
        }
        out.push_str("\n</details>\n\n");
    }

    out.push_str(&format!(
        "<sub>deps-watch {}</sub>\n",
        env!("CARGO_PKG_VERSION")
    ));
    out
}

/// Like [`markdown`], but names the manifests changed in this pull request.
///
/// The section is inserted before the version footer so a PR comment shows it
/// above the boilerplate. `None` leaves the report untouched; `Some([])` states
/// that no changed file was a manifest, which is itself useful in a PR.
pub fn markdown_with_changed(
    report: &Report,
    project: &str,
    delta: Option<&crate::delta::Delta>,
    aging: Option<&Value>,
    waived: &std::collections::BTreeSet<String>,
    changed: Option<&[String]>,
) -> String {
    let mut out = markdown(report, project, delta, aging, waived);
    let Some(changed) = changed else {
        return out;
    };
    let section = changed_manifests_markdown(changed);
    let footer = format!("<sub>deps-watch {}</sub>\n", env!("CARGO_PKG_VERSION"));
    match out.rfind(&footer) {
        Some(position) => {
            let tail = out.split_off(position);
            out.push_str(&section);
            out.push_str(&tail);
        }
        None => out.push_str(&section),
    }
    out
}

fn changed_manifests_markdown(changed: &[String]) -> String {
    let mut out = String::from("### Changed manifests\n\n");
    if changed.is_empty() {
        out.push_str("None of the changed files is a manifest.\n\n");
    } else {
        for path in changed {
            out.push_str(&format!("- `{path}`\n"));
        }
        out.push('\n');
    }
    out
}

/// Whether this advisory belongs to an active waiver (shown, not hidden).
fn waived_hint(
    finding: &crate::model::SecurityFinding,
    vuln: &crate::model::Vuln,
    waived: &std::collections::BTreeSet<String>,
) -> bool {
    waived.contains(&crate::delta::vuln_fingerprint(
        finding.ecosystem,
        &finding.name,
        vuln,
    ))
}

/// OpenVEX 0.2.0 document that records each advisory's status for `report`.
///
/// Every advisory becomes one statement, keyed by its canonical advisory id and
/// the package's purl. An advisory covered by an active waiver is reported as
/// `not_affected` (risk acceptance) with the waiver reason in `status_notes`;
/// every other advisory is `affected`, and a known fixed version becomes an
/// `action_statement` telling the reader what to upgrade to.
///
/// The supplied `timestamp` is copied verbatim into the document so callers can
/// make output reproducible (see [`vex_timestamp`]).
pub fn openvex(
    report: &Report,
    project: &str,
    waived: &std::collections::BTreeSet<String>,
    reasons: &std::collections::HashMap<String, String>,
    timestamp: &str,
) -> Value {
    let mut statements = Vec::new();
    for finding in &report.security {
        for vuln in &finding.vulns {
            let fingerprint =
                crate::delta::vuln_fingerprint(finding.ecosystem, &finding.name, vuln);
            let product = json!({
                "@id": purl(finding.ecosystem, &finding.name, &finding.current)
            });
            let mut statement = serde_json::Map::new();
            statement.insert(
                "vulnerability".to_string(),
                json!({ "name": crate::security::canonical_key_of(vuln) }),
            );
            statement.insert("products".to_string(), json!([product]));
            if waived.contains(&fingerprint) {
                statement.insert("status".to_string(), Value::from("not_affected"));
                statement.insert(
                    "justification".to_string(),
                    Value::from("vulnerable_code_not_in_execute_path"),
                );
                let note = reasons
                    .get(&fingerprint)
                    .map(|reason| format!("risk accepted: {reason}"))
                    .unwrap_or_else(|| "risk accepted".to_string());
                statement.insert("status_notes".to_string(), Value::from(note));
            } else {
                statement.insert("status".to_string(), Value::from("affected"));
                if let Some(fixed) = &vuln.fixed {
                    statement.insert(
                        "action_statement".to_string(),
                        Value::from(format!("Update {} to {fixed} or later", finding.name)),
                    );
                }
            }
            statements.push(Value::Object(statement));
        }
    }
    json!({
        "@context": "https://openvex.dev/ns/v0.2.0",
        "@id": format!("https://deps-watch.dev/vex/{project}"),
        "author": "deps-watch",
        "timestamp": timestamp,
        "version": 1,
        "tooling": concat!("deps-watch ", env!("CARGO_PKG_VERSION")),
        "statements": statements,
    })
}

/// Timestamp for a VEX document as RFC 3339 / ISO 8601 in UTC.
///
/// Honours `SOURCE_DATE_EPOCH` so the output can be reproducible build by build;
/// otherwise it is the current wall-clock time.
pub fn vex_timestamp() -> String {
    let secs = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0)
        });
    iso8601(secs)
}

/// Format Unix seconds as `YYYY-MM-DDThh:mm:ssZ`.
fn iso8601(epoch_secs: u64) -> String {
    let days = (epoch_secs / 86_400) as i64;
    let secs_of_day = epoch_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Days since 1970-01-01 to a civil `(year, month, day)`.
///
/// Howard Hinnant's `civil_from_days`, which is valid for any Gregorian date
/// this tool will ever see.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Escape a value for a Markdown table cell or a single line.
///
/// Escapes HTML and table metacharacters so external text (package names,
/// version ranges, advisory summaries) cannot break a table or inject markup,
/// then collapses runs of whitespace into a single space.
pub fn md_cell(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '|' => escaped.push_str("\\|"),
            '`' => escaped.push_str("\\`"),
            other => escaped.push(other),
        }
    }
    escaped.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Self-contained HTML report (no external assets).
pub fn html(
    report: &Report,
    project: &str,
    delta: Option<&crate::delta::Delta>,
    aging: Option<&Value>,
    waived: &std::collections::BTreeSet<String>,
) -> String {
    let mut out = String::new();
    out.push_str("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">");
    out.push_str(&format!(
        "<title>deps-watch report — {}</title>",
        esc(project)
    ));
    out.push_str("<style>body{font:14px/1.4 system-ui,sans-serif;margin:2rem;color:#1b1f23}");
    out.push_str("table{border-collapse:collapse;width:100%;margin:1rem 0}th,td{border:1px solid #d0d7de;padding:.35rem .6rem;text-align:left}");
    out.push_str(
        "th{background:#f6f8fa}h2{margin-top:2rem}code{background:#f6f8fa;padding:.1rem .25rem}",
    );
    out.push_str(".charts{display:flex;flex-wrap:wrap;gap:1.5rem;margin-top:.5rem}.chart{flex:1 1 320px;margin:0}.chart h3{margin:.2rem 0 .4rem;font-size:1rem}.chart-label{font:12px system-ui,sans-serif;fill:#1b1f23}.chart-value{font:12px system-ui,sans-serif;fill:#57606a}.chart-bar{fill:#2f81f7}</style></head><body>");
    out.push_str(&format!(
        "<h1>deps-watch report</h1><p><code>{}</code></p>",
        esc(project)
    ));
    out.push_str(&format!(
        "<p>{} dependencies · {} outdated · {} security finding(s) · {} error(s)</p>",
        report.total,
        report.outdated.len(),
        report.security.len(),
        report.errors + report.security_errors
    ));

    if let Some(delta) = delta {
        out.push_str(&format!(
            "<p>delta: <b>{}</b> new, {} fixed, {} still open</p>",
            delta.new.len(),
            delta.fixed.len(),
            delta.still_open.len()
        ));
    }

    out.push_str(&chart_section(report));

    out.push_str("<h2>Outdated</h2>");
    if report.outdated.is_empty() {
        out.push_str("<p>None.</p>");
    } else {
        out.push_str("<table><tr><th>Ecosystem</th><th>Package</th><th>Current</th><th>Latest</th><th>Bump</th></tr>");
        for dep in &report.outdated {
            let bump = dep.bump.map(|b| b.as_str()).unwrap_or("");
            out.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(dep.ecosystem),
                esc(&dep.name),
                esc(&dep.current),
                esc(&dep.latest),
                esc(bump)
            ));
        }
        out.push_str("</table>");
    }

    out.push_str("<h2>Security</h2>");
    if report.security.is_empty() {
        out.push_str("<p>None.</p>");
    } else {
        out.push_str("<table><tr><th>Ecosystem</th><th>Package</th><th>Advisory</th><th>Severity</th><th>Waived</th><th>Summary</th></tr>");
        for finding in &report.security {
            for vuln in &finding.vulns {
                let fingerprint =
                    crate::delta::vuln_fingerprint(finding.ecosystem, &finding.name, vuln);
                let waived_cell = if waived.contains(&fingerprint) {
                    "yes"
                } else {
                    ""
                };
                out.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    esc(finding.ecosystem),
                    esc(&finding.name),
                    esc(&vuln.id),
                    esc(vuln.severity.as_deref().unwrap_or("")),
                    waived_cell,
                    esc(&vuln.summary)
                ));
            }
        }
        out.push_str("</table>");
    }

    if let Some(audit) = &report.audit {
        out.push_str("<h2>Audit</h2>");
        out.push_str(&format!(
            "<p>{} advisory · {} unmaintained · {} yanked · {} deprecated · {} license finding(s) · {} license(s) checked · {} error(s){}</p>",
            audit.count(Kind::Advisory),
            audit.count(Kind::Unmaintained),
            audit.count(Kind::Yanked),
            audit.count(Kind::Deprecated),
            audit.count(Kind::License),
            audit.licenses.len(),
            audit.errors,
            if audit.truncated { " · TIMED OUT" } else { "" }
        ));
        let security_ids: BTreeSet<(&str, &str, &str)> = report
            .security
            .iter()
            .flat_map(|f| {
                f.vulns
                    .iter()
                    .map(move |v| (f.ecosystem, f.name.as_str(), v.id.as_str()))
            })
            .collect();
        let flagged: Vec<&crate::audit::Finding> = audit
            .findings
            .iter()
            .filter(|finding| match finding.kind {
                Kind::Advisory => false,
                Kind::Unmaintained => finding.id.as_deref().is_none_or(|id| {
                    !security_ids.contains(&(finding.ecosystem, finding.name.as_str(), id))
                }),
                _ => true,
            })
            .collect();
        if flagged.is_empty() {
            out.push_str("<p>None.</p>");
        } else {
            out.push_str("<table><tr><th>Ecosystem</th><th>Package</th><th>Version</th><th>Kind</th><th>Scope</th><th>Detail</th></tr>");
            for finding in flagged {
                out.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    esc(finding.ecosystem),
                    esc(&finding.name),
                    esc(&finding.version),
                    esc(finding.kind.as_str()),
                    if finding.indirect {
                        "transitive"
                    } else {
                        "direct"
                    },
                    esc(&finding.detail)
                ));
            }
            out.push_str("</table>");
        }
        if !audit.licenses.is_empty() {
            out.push_str("<h3>Licenses</h3><table><tr><th>Ecosystem</th><th>Package</th><th>Version</th><th>License</th></tr>");
            for license in &audit.licenses {
                out.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    esc(license.ecosystem),
                    esc(&license.name),
                    esc(&license.version),
                    esc(license.license.as_deref().unwrap_or("unknown"))
                ));
            }
            out.push_str("</table>");
        }
    }

    if let Some(aging) = aging {
        out.push_str("<h2>Aging</h2>");
        let aged = aging["aged"].as_array().cloned().unwrap_or_default();
        match aging["learned_days"].as_u64() {
            Some(learned) => {
                let samples = aging["samples"].as_u64().unwrap_or(0);
                out.push_str(&format!(
                    "<p>{} finding(s) older than {} day(s), learned from {} resolved finding(s) (median {} day(s)).</p>",
                    aged.len(),
                    aging["max_age_days"],
                    samples,
                    learned
                ));
            }
            None => out.push_str(&format!(
                "<p>{} finding(s) older than {} day(s).</p>",
                aged.len(),
                aging["max_age_days"]
            )),
        }
        if let Some(by) = aging["by_severity"].as_array()
            && !by.is_empty()
        {
            let parts: Vec<String> = by
                .iter()
                .filter_map(|row| {
                    let severity = esc(row["severity"].as_str()?);
                    let days = row["days"].as_u64()?;
                    let samples = row["samples"].as_u64().unwrap_or(0);
                    Some(format!("{severity} \u{2264} {days} day(s) ({samples})"))
                })
                .collect();
            if !parts.is_empty() {
                out.push_str(&format!(
                     "<p>Per severity: {}. Each finding is aged against its severity's learned threshold; others fall back to the project-wide one.</p>",
                    parts.join(", ")
                ));
            }
        }
    }

    out.push_str(&format!(
        "<p><small>deps-watch {}</small></p></body></html>",
        env!("CARGO_PKG_VERSION")
    ));
    out
}

fn esc(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// Bucket an advisory severity into a stable chart label.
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

/// Inline SVG horizontal bars — one self-contained figure, no JS or CDN.
fn svg_bars(title: &str, rows: &[(String, usize)]) -> String {
    let max = rows
        .iter()
        .map(|(_, value)| *value)
        .max()
        .unwrap_or(0)
        .max(1);
    let bar_height = 22usize;
    let label_width = 150usize;
    let chart_width = 320usize;
    let value_width = 50usize;
    let width = label_width + chart_width + value_width;
    let height = rows.len() * bar_height + 8;
    let mut out = String::from("<figure class=\"chart\">");
    out.push_str(&format!("<h3>{}</h3>", esc(title)));
    out.push_str(&format!(
        "<svg role=\"img\" aria-label=\"{}\x22 viewBox=\"0 0 {width} {height}\" width=\"{width}\" height=\"{height}\" style=\"max-width:100%;height:auto\">",
        esc(title)
    ));
    for (index, (label, value)) in rows.iter().enumerate() {
        let y = index * bar_height + 4;
        let bar = if *value == 0 {
            0
        } else {
            ((*value as f64 / max as f64) * chart_width as f64).max(2.0) as usize
        };
        out.push_str(&format!(
            "<text x=\"0\" y=\"{}\" class=\"chart-label\">{}</text>",
            y + 14,
            esc(label)
        ));
        out.push_str(&format!(
            "<rect x=\"{label_width}\" y=\"{y}\" width=\"{bar}\" height=\"14\" rx=\"2\" class=\"chart-bar\"/>"
        ));
        out.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" class=\"chart-value\">{}</text>",
            label_width + bar + 6,
            y + 14,
            value
        ));
    }
    out.push_str("</svg></figure>");
    out
}

/// A `Charts` section built only from the report; empty when there is nothing
/// to plot, so a bare report stays clean.
fn chart_section(report: &Report) -> String {
    let mut blocks: Vec<String> = Vec::new();

    let mut bump = [0usize; 3];
    for dep in &report.outdated {
        match dep.bump {
            Some(crate::model::Bump::Major) => bump[0] += 1,
            Some(crate::model::Bump::Minor) => bump[1] += 1,
            Some(crate::model::Bump::Patch) => bump[2] += 1,
            None => {}
        }
    }
    if bump.iter().any(|value| *value > 0) {
        blocks.push(svg_bars(
            "Updates by bump",
            &[
                ("major".to_string(), bump[0]),
                ("minor".to_string(), bump[1]),
                ("patch".to_string(), bump[2]),
            ],
        ));
    }

    let mut severity: BTreeMap<&'static str, usize> = BTreeMap::new();
    for finding in &report.security {
        for vuln in &finding.vulns {
            *severity
                .entry(severity_bucket(vuln.severity.as_deref()))
                .or_default() += 1;
        }
    }
    if !severity.is_empty() {
        let order = ["critical", "high", "moderate", "low", "other", "unknown"];
        let rows: Vec<(String, usize)> = order
            .iter()
            .filter_map(|key| severity.get(*key).map(|value| ((*key).to_string(), *value)))
            .collect();
        blocks.push(svg_bars("Advisories by severity", &rows));
    }

    if let Some(audit) = &report.audit {
        let kinds = [
            ("advisory", audit.count(Kind::Advisory)),
            ("unmaintained", audit.count(Kind::Unmaintained)),
            ("yanked", audit.count(Kind::Yanked)),
            ("deprecated", audit.count(Kind::Deprecated)),
            ("license", audit.count(Kind::License)),
        ];
        if kinds.iter().any(|(_, value)| *value > 0) {
            let rows: Vec<(String, usize)> = kinds
                .iter()
                .map(|(kind, value)| ((*kind).to_string(), *value))
                .collect();
            blocks.push(svg_bars("Audit findings", &rows));
        }

        let mut licenses: BTreeMap<String, usize> = BTreeMap::new();
        for entry in &audit.licenses {
            if let Some(text) = &entry.license {
                *licenses.entry(text.clone()).or_default() += 1;
            }
        }
        if !licenses.is_empty() {
            let mut pairs: Vec<(String, usize)> = licenses.into_iter().collect();
            pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            const TOP: usize = 8;
            if pairs.len() > TOP {
                let rest: usize = pairs[TOP..].iter().map(|(_, value)| *value).sum();
                pairs.truncate(TOP);
                pairs.push(("other".to_string(), rest));
            }
            blocks.push(svg_bars("Licenses", &pairs));
        }
    }

    if blocks.is_empty() {
        return String::new();
    }
    let mut out = String::from("<h2>Charts</h2><div class=\"charts\">");
    for block in blocks {
        out.push_str(&block);
    }
    out.push_str("</div>");
    out
}

/// Compare a previous CycloneDX document with the current dependency set.
pub fn sbom_diff(old: &Value, report: &Report) -> Value {
    let deps = crate::manifest::scan(std::path::Path::new(&report.project));
    sbom_diff_components(old, &deps)
}

/// Component-level diff between an old CycloneDX document and `deps`.
///
/// Names with exactly one version on each side become `updated`; names with
/// several versions (multi-version graphs) fall back to component-level
/// added/removed entries so no version is lost.
pub fn sbom_diff_components(old: &Value, deps: &[Dep]) -> Value {
    let old_map = component_sets(old);
    let mut new_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for dep in deps {
        if !dep.current.is_empty() {
            new_map
                .entry(dep.name.clone())
                .or_default()
                .insert(dep.current.clone());
        }
    }
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut updated = Vec::new();
    let mut unchanged = 0usize;
    let names: BTreeSet<&String> = old_map.keys().chain(new_map.keys()).collect();
    for name in names {
        let empty = BTreeSet::new();
        let old_versions = old_map.get(name).unwrap_or(&empty);
        let new_versions = new_map.get(name).unwrap_or(&empty);
        if old_versions == new_versions {
            unchanged += old_versions.len();
            continue;
        }
        if old_versions.len() == 1 && new_versions.len() == 1 {
            let from = old_versions.iter().next().expect("one version");
            let to = new_versions.iter().next().expect("one version");
            updated.push(json!({ "name": name, "from": from, "to": to }));
            continue;
        }
        for version in new_versions.difference(old_versions) {
            added.push(json!({ "name": name, "version": version }));
        }
        for version in old_versions.difference(new_versions) {
            removed.push(json!({ "name": name, "version": version }));
        }
        unchanged += old_versions.intersection(new_versions).count();
    }
    json!({
        "added": added,
        "removed": removed,
        "updated": updated,
        "unchanged": unchanged,
    })
}

fn component_sets(document: &Value) -> BTreeMap<String, BTreeSet<String>> {
    let mut map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    if let Some(components) = document["components"].as_array() {
        for component in components {
            if let (Some(name), Some(version)) =
                (component["name"].as_str(), component["version"].as_str())
            {
                map.entry(name.to_string())
                    .or_default()
                    .insert(version.to_string());
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SecurityFinding, Vuln};

    fn report() -> Report {
        Report {
            project: "demo".to_string(),
            total: 1,
            outdated: vec![],
            security: vec![SecurityFinding {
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
                    id: "GHSA-a".to_string(),
                    summary: "bad thing".to_string(),
                    aliases: vec![],
                    severity: Some("HIGH".to_string()),
                    fixed: None,
                    published: None,
                }],
            }],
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

    #[test]
    fn openvex_reports_affected_and_waived() {
        let mut report = report();
        report.security[0].vulns[0].fixed = Some("1.0.1".to_string());
        let fingerprint = crate::delta::vuln_fingerprint(
            report.security[0].ecosystem,
            &report.security[0].name,
            &report.security[0].vulns[0],
        );

        let empty = std::collections::BTreeSet::new();
        let no_reasons = std::collections::HashMap::new();
        let doc = openvex(&report, "demo", &empty, &no_reasons, "2020-01-01T00:00:00Z");
        assert_eq!(doc["@context"], "https://openvex.dev/ns/v0.2.0");
        let statements = doc["statements"].as_array().unwrap();
        assert_eq!(statements.len(), 1);
        assert_eq!(statements[0]["status"], "affected");
        assert_eq!(
            statements[0]["action_statement"],
            "Update demo to 1.0.1 or later"
        );
        assert_eq!(statements[0]["products"][0]["@id"], "pkg:cargo/demo@1.0.0");

        let mut waived = std::collections::BTreeSet::new();
        waived.insert(fingerprint.clone());
        let mut reasons = std::collections::HashMap::new();
        reasons.insert(fingerprint, "not exploited".to_string());
        let doc = openvex(&report, "demo", &waived, &reasons, "2020-01-01T00:00:00Z");
        let statements = doc["statements"].as_array().unwrap();
        assert_eq!(statements[0]["status"], "not_affected");
        assert_eq!(
            statements[0]["status_notes"],
            "risk accepted: not exploited"
        );
    }

    #[test]
    fn iso8601_formats_known_epochs() {
        assert_eq!(iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601(1_600_000_000), "2020-09-13T12:26:40Z");
        assert_eq!(iso8601(1_704_067_199), "2023-12-31T23:59:59Z");
    }

    #[test]
    fn markdown_renders_a_pr_comment() {
        let mut report = report();
        report.outdated.push(crate::model::Outdated {
            ecosystem: "cargo",
            name: "demo".to_string(),
            current: "1.0.0".to_string(),
            latest: "2.0.0".to_string(),
            dev: None,
            alias: None,
            repo: None,
            bump: Some(Bump::Major),
            changelog: None,
            usage: None,
        });
        let doc = markdown(&report, "demo", None, None, &BTreeSet::new());
        assert!(doc.starts_with("## deps-watch — `demo`"), "{doc}");
        assert!(
            doc.contains("| outdated | 1 (1 major / 0 minor / 0 patch) |"),
            "{doc}"
        );
        assert!(
            doc.contains("<details><summary>Outdated dependencies (1)</summary>"),
            "{doc}"
        );
        assert!(
            doc.contains("| cargo | demo | 1.0.0 | 2.0.0 | major |"),
            "{doc}"
        );
        assert!(
            doc.contains("<details><summary>Security (1)</summary>"),
            "{doc}"
        );
        assert!(
            doc.contains("| HIGH | GHSA-a | demo | 1.0.0 | bad thing |"),
            "{doc}"
        );
        assert!(doc.contains("deps-watch "));
    }

    #[test]
    fn markdown_escapes_pipes_and_flattens_newlines() {
        let mut report = report();
        report.security[0].vulns[0].summary = "a | b\nc".to_string();
        let doc = markdown(&report, "de|mo", None, None, &BTreeSet::new());
        assert!(doc.contains("`de\\|mo`"), "{doc}");
        assert!(doc.contains("a \\| b c"), "{doc}");
    }

    #[test]
    fn markdown_empty_report_has_no_empty_sections() {
        let mut report = report();
        report.security.clear();
        let doc = markdown(&report, "demo", None, None, &BTreeSet::new());
        assert!(!doc.contains("<details>"), "{doc}");
        assert!(
            doc.contains("| outdated | 0 (0 major / 0 minor / 0 patch) |"),
            "{doc}"
        );
    }

    #[test]
    fn markdown_shows_delta_new_findings() {
        let finding = Finding {
            fingerprint: "cargo:demo:GHSA-a".to_string(),
            ecosystem: "cargo",
            package: "demo".to_string(),
            advisory: "GHSA-a".to_string(),
            severity: Some("HIGH".to_string()),
            summary: "bad thing".to_string(),
        };
        let delta = crate::delta::Delta {
            new: vec![finding],
            fixed: vec![],
            still_open: vec![],
        };
        let doc = markdown(&report(), "demo", Some(&delta), None, &BTreeSet::new());
        assert!(
            doc.contains("Baseline delta (1 new, 0 fixed, 0 still open)"),
            "{doc}"
        );
        assert!(doc.contains("**New since the baseline**"), "{doc}");
    }

    #[test]
    fn github_maps_severities_to_annotation_levels() {
        let report = report();
        assert_eq!(
            github(&report, &BTreeSet::new()),
            "::error title=deps-watch advisory::[cargo] demo 1.0.0: GHSA-a (HIGH) — bad thing\n"
        );
    }

    #[test]
    fn github_escapes_workflow_commands() {
        let mut report = report();
        report.security[0].vulns[0].summary = "50% off\nnext line".to_string();
        let text = github(&report, &BTreeSet::new());
        assert!(text.contains("50%25 off%0Anext line"), "{text}");
    }

    #[test]
    fn github_skips_waived_advisories() {
        let report = report();
        let finding = &report.security[0];
        let waived: BTreeSet<String> = [crate::delta::vuln_fingerprint(
            finding.ecosystem,
            &finding.name,
            &finding.vulns[0],
        )]
        .into_iter()
        .collect();
        assert_eq!(github(&report, &waived), "");
    }

    #[test]
    fn github_treats_license_denial_as_error() {
        let mut report = report();
        report.audit = Some(crate::audit::Report {
            findings: vec![crate::audit::Finding {
                ecosystem: "cargo",
                name: "demo".to_string(),
                version: "1.0.0".to_string(),
                kind: crate::audit::Kind::License,
                id: None,
                detail: "GPL-3.0".to_string(),
                severity: None,
                indirect: false,
            }],
            licenses: vec![],
            errors: 0,
            truncated: false,
        });
        let text = github(&report, &BTreeSet::new());
        assert!(
            text.contains("::error title=deps-watch audit::[cargo] demo 1.0.0: license — GPL-3.0"),
            "{text}"
        );
    }

    #[test]
    fn github_reports_lookup_errors() {
        let mut report = report();
        report.errors = 2;
        let text = github(&report, &BTreeSet::new());
        assert!(
            text.contains("::error title=deps-watch lookups::2 lookup error(s)"),
            "{text}"
        );
    }

    #[test]
    fn changed_manifests_appear_before_the_markdown_footer() {
        let report = report();
        let changed = vec!["Cargo.toml".to_string(), "sub/package.json".to_string()];
        let doc = markdown_with_changed(
            &report,
            "demo",
            None,
            None,
            &BTreeSet::new(),
            Some(&changed),
        );
        assert!(
            doc.contains("### Changed manifests\n\n- `Cargo.toml`\n- `sub/package.json`\n"),
            "{doc}"
        );
        let section = doc.find("### Changed manifests").unwrap();
        let footer = doc.find("<sub>deps-watch ").unwrap();
        assert!(section < footer, "{doc}");
    }

    #[test]
    fn changed_manifests_markdown_states_when_none_match() {
        let report = report();
        let doc = markdown_with_changed(&report, "demo", None, None, &BTreeSet::new(), Some(&[]));
        assert!(
            doc.contains("### Changed manifests\n\nNone of the changed files is a manifest."),
            "{doc}"
        );
    }

    #[test]
    fn changed_manifests_are_absent_when_not_requested() {
        let report = report();
        let doc = markdown_with_changed(&report, "demo", None, None, &BTreeSet::new(), None);
        assert!(!doc.contains("Changed manifests"), "{doc}");
    }

    #[test]
    fn github_announces_changed_manifests() {
        let report = report();
        let changed = vec!["Cargo.toml".to_string()];
        let text = github_with_changed(&report, &BTreeSet::new(), Some(&changed));
        assert!(
            text.contains("::notice title=deps-watch changed manifest::Cargo.toml"),
            "{text}"
        );
    }

    #[test]
    fn junit_reports_security_failures() {
        let report = report();
        let xml = junit(&report, "demo", &BTreeSet::new());
        assert!(
            xml.starts_with(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuites name=\"deps-watch demo\" tests=\"1\" failures=\"1\" errors=\"0\" skipped=\"0\">"
            ),
            "{xml}"
        );
        assert!(
            xml.contains(
                "<testsuite name=\"security\" tests=\"1\" failures=\"1\" errors=\"0\" skipped=\"0\">"
            ),
            "{xml}"
        );
        assert!(
            xml.contains(
                "<testcase classname=\"security\" name=\"demo 1.0.0 GHSA-a\"><failure message=\"[HIGH] bad thing\" type=\"security\">"
            ),
            "{xml}"
        );
        assert!(xml.trim_end().ends_with("</testsuites>"), "{xml}");
    }

    #[test]
    fn junit_marks_waived_advisories_skipped() {
        let report = report();
        let finding = &report.security[0];
        let waived: BTreeSet<String> = [crate::delta::vuln_fingerprint(
            finding.ecosystem,
            &finding.name,
            &finding.vulns[0],
        )]
        .into_iter()
        .collect();
        let xml = junit(&report, "demo", &waived);
        assert!(xml.contains("<skipped message=\"waived\"/>"), "{xml}");
        assert!(
            xml.contains("tests=\"1\" failures=\"0\" errors=\"0\" skipped=\"1\""),
            "{xml}"
        );
    }

    #[test]
    fn junit_escapes_markup() {
        let mut report = report();
        report.security[0].vulns[0].summary = "<script> & 'quotes'".to_string();
        let xml = junit(&report, "demo", &BTreeSet::new());
        assert!(
            xml.contains("&lt;script&gt; &amp; &#39;quotes&#39;"),
            "{xml}"
        );
        assert!(!xml.contains("<script>"), "{xml}");
    }

    #[test]
    fn junit_lists_outdated_and_lookup_errors() {
        let mut report = report();
        report.outdated.push(crate::model::Outdated {
            ecosystem: "cargo",
            name: "demo".to_string(),
            current: "1.0.0".to_string(),
            latest: "2.0.0".to_string(),
            dev: None,
            alias: None,
            repo: None,
            bump: Some(Bump::Major),
            changelog: None,
            usage: None,
        });
        report.errors = 1;
        let xml = junit(&report, "demo", &BTreeSet::new());
        assert!(
            xml.contains(
                "<testsuite name=\"outdated\" tests=\"1\" failures=\"0\" errors=\"0\" skipped=\"0\">"
            ),
            "{xml}"
        );
        assert!(
            xml.contains("<system-out>[cargo] demo 1.0.0 -&gt; 2.0.0 (major)</system-out>"),
            "{xml}"
        );
        assert!(
            xml.contains(
                "<testsuite name=\"lookup\" tests=\"1\" failures=\"0\" errors=\"1\" skipped=\"0\">"
            ),
            "{xml}"
        );
        assert!(
            xml.contains("<error message=\"1 lookup error(s)\"/>"),
            "{xml}"
        );
        assert!(
            xml.contains("tests=\"3\" failures=\"1\" errors=\"1\" skipped=\"0\""),
            "{xml}"
        );
    }

    #[test]
    fn sarif_has_runs_rules_and_results() {
        let doc = sarif(&report(), "demo");
        assert_eq!(doc["version"], "2.1.0");
        assert_eq!(doc["runs"][0]["results"].as_array().unwrap().len(), 1);
        assert_eq!(doc["runs"][0]["results"][0]["level"], "error");
        assert!(
            doc["runs"][0]["results"][0]["partialFingerprints"]["depsWatchFingerprint/v1"]
                .is_string()
        );
    }

    #[test]
    fn html_is_escaped_and_has_sections() {
        let doc = html(
            &report(),
            "a<b",
            None,
            None,
            &std::collections::BTreeSet::new(),
        );
        assert!(doc.starts_with("<!doctype html>"));
        assert!(doc.contains("a&lt;b"));
        assert!(doc.contains("<h2>Security</h2>"));
        assert!(doc.contains("GHSA-a"));
    }

    #[test]
    fn html_renders_charts_for_updates_and_audit() {
        let mut report = audited_report();
        report.outdated.push(crate::model::Outdated {
            ecosystem: "cargo",
            name: "n".to_string(),
            current: "1.0.0".to_string(),
            latest: "2.0.0".to_string(),
            dev: None,
            alias: None,
            repo: None,
            bump: Some(crate::model::Bump::Major),
            changelog: None,
            usage: None,
        });
        let doc = html(
            &report,
            "demo",
            None,
            None,
            &std::collections::BTreeSet::new(),
        );
        assert!(doc.contains("<h2>Charts</h2>"), "{doc}");
        assert!(doc.contains("Updates by bump"));
        assert!(doc.contains("Advisories by severity"));
        assert!(doc.contains("Audit findings"));
        assert!(doc.contains("Licenses"));
        assert!(doc.contains("<svg"));
        assert!(doc.contains("chart-bar"));
    }

    #[test]
    fn html_has_no_charts_without_data() {
        let mut report = report();
        report.security.clear();
        let doc = html(
            &report,
            "demo",
            None,
            None,
            &std::collections::BTreeSet::new(),
        );
        assert!(!doc.contains("<h2>Charts</h2>"), "{doc}");
        assert!(!doc.contains("<svg"));
    }

    fn audited_report() -> Report {
        let mut report = report();
        report.audit = Some(crate::audit::Report {
            findings: vec![
                crate::audit::Finding {
                    ecosystem: "cargo",
                    name: "y".to_string(),
                    version: "1.0.0".to_string(),
                    kind: Kind::Yanked,
                    id: None,
                    detail: "version is yanked from the registry".to_string(),
                    severity: None,
                    indirect: false,
                },
                crate::audit::Finding {
                    ecosystem: "cargo",
                    name: "z".to_string(),
                    version: "2.0.0".to_string(),
                    kind: Kind::License,
                    id: None,
                    detail: "license `GPL-3.0` is denied".to_string(),
                    severity: None,
                    indirect: true,
                },
            ],
            licenses: vec![crate::audit::License {
                ecosystem: "cargo",
                name: "y".to_string(),
                version: "1.0.0".to_string(),
                license: Some("MIT".to_string()),
                indirect: false,
            }],
            errors: 0,
            truncated: false,
        });
        report
    }

    #[test]
    fn sarif_includes_registry_audit_findings() {
        let doc = sarif(&audited_report(), "demo");
        let results = doc["runs"][0]["results"].as_array().unwrap();
        // One security finding plus the two registry findings.
        assert_eq!(results.len(), 3);
        let rule_ids: Vec<&str> = results
            .iter()
            .filter_map(|r| r["ruleId"].as_str())
            .collect();
        assert!(
            rule_ids
                .iter()
                .any(|id| id.contains("audit:yanked:cargo:y:1.0.0"))
        );
        assert!(
            rule_ids
                .iter()
                .any(|id| id.contains("audit:license:cargo:z:2.0.0"))
        );
        assert!(
            results.iter().filter(|r| r["level"] == "warning").count() >= 2,
            "registry findings are warnings"
        );
    }

    #[test]
    fn html_renders_the_audit_section() {
        let doc = html(
            &audited_report(),
            "demo",
            None,
            None,
            &std::collections::BTreeSet::new(),
        );
        assert!(doc.contains("<h2>Audit</h2>"));
        assert!(doc.contains("yanked"), "registry kind is listed");
        assert!(doc.contains("transitive"), "indirect scope is shown");
        assert!(doc.contains("<h3>Licenses</h3>"));
        assert!(doc.contains("MIT"));
    }

    #[test]
    fn html_lists_unmaintained_only_when_security_does_not() {
        let mut report = audited_report();
        report
            .audit
            .as_mut()
            .unwrap()
            .findings
            .push(crate::audit::Finding {
                ecosystem: "cargo",
                name: "u".to_string(),
                version: "1.0.0".to_string(),
                kind: Kind::Unmaintained,
                id: Some("RUSTSEC-1".to_string()),
                detail: "`u` is unmaintained".to_string(),
                severity: None,
                indirect: false,
            });
        let row = "<td>cargo</td><td>u</td><td>1.0.0</td><td>unmaintained</td>";
        let doc = html(
            &report,
            "demo",
            None,
            None,
            &std::collections::BTreeSet::new(),
        );
        assert!(doc.contains(row), "shown without a SECURITY row: {doc}");

        report.security.push(crate::model::SecurityFinding {
            ecosystem: "cargo",
            name: "u".to_string(),
            current: "1.0.0".to_string(),
            indirect: false,
            dev: None,
            usage: None,
            path: Vec::new(),
            paths: Vec::new(),
            risk: crate::model::Risk::default(),
            provenance: None,
            vulns: vec![crate::model::Vuln {
                id: "RUSTSEC-1".to_string(),
                summary: "`u` is unmaintained".to_string(),
                aliases: vec![],
                severity: None,
                fixed: None,
                published: None,
            }],
        });
        let doc = html(
            &report,
            "demo",
            None,
            None,
            &std::collections::BTreeSet::new(),
        );
        assert!(
            !doc.contains(row),
            "the SECURITY table owns the detail: {doc}"
        );
    }

    #[test]
    fn html_without_audit_has_no_audit_section() {
        let doc = html(
            &report(),
            "demo",
            None,
            None,
            &std::collections::BTreeSet::new(),
        );
        assert!(!doc.contains("<h2>Audit</h2>"));
    }

    #[test]
    fn sbom_diff_reports_added_and_removed() {
        let dep = |name: &str, version: &str| Dep {
            ecosystem: "cargo",
            name: name.to_string(),
            current: version.to_string(),
            file: "Cargo.toml".to_string(),
            indirect: false,
            dev: None,
            alias: None,
        };
        let old = cyclonedx_from(&[dep("a", "1.0.0"), dep("b", "2.0.0")]);
        let now = [dep("a", "1.0.0"), dep("c", "3.0.0")];
        let diff = sbom_diff_components(&old, &now);
        assert_eq!(diff["added"][0]["name"], "c");
        assert_eq!(diff["removed"][0]["name"], "b");
        assert_eq!(diff["updated"].as_array().unwrap().len(), 0);
        assert_eq!(diff["unchanged"], 1);
    }

    #[test]
    fn sbom_diff_reports_version_updates() {
        let dep = |name: &str, version: &str| Dep {
            ecosystem: "cargo",
            name: name.to_string(),
            current: version.to_string(),
            file: "Cargo.toml".to_string(),
            indirect: false,
            dev: None,
            alias: None,
        };
        let old = cyclonedx_from(&[dep("a", "1.0.0")]);
        let now = [dep("a", "2.0.0")];
        let diff = sbom_diff_components(&old, &now);
        assert_eq!(diff["updated"][0]["name"], "a");
        assert_eq!(diff["updated"][0]["from"], "1.0.0");
        assert_eq!(diff["updated"][0]["to"], "2.0.0");
        assert_eq!(diff["added"].as_array().unwrap().len(), 0);
        assert_eq!(diff["removed"].as_array().unwrap().len(), 0);
        assert_eq!(diff["unchanged"], 0);
    }

    #[test]
    fn sbom_diff_keeps_multi_version_names() {
        let dep = |name: &str, version: &str| Dep {
            ecosystem: "cargo",
            name: name.to_string(),
            current: version.to_string(),
            file: "Cargo.toml".to_string(),
            indirect: false,
            dev: None,
            alias: None,
        };
        let old = cyclonedx_from(&[dep("a", "1.0.0"), dep("a", "2.0.0")]);
        let now = [dep("a", "1.0.0"), dep("a", "3.0.0")];
        let diff = sbom_diff_components(&old, &now);
        assert_eq!(diff["added"][0]["version"], "3.0.0");
        assert_eq!(diff["removed"][0]["version"], "2.0.0");
        assert_eq!(diff["unchanged"], 1);
        assert_eq!(diff["updated"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn cyclonedx_lists_unique_components_with_purl() {
        let deps = vec![
            Dep {
                ecosystem: "cargo",
                name: "serde".to_string(),
                current: "1.0.0".to_string(),
                file: "Cargo.toml".to_string(),
                indirect: false,
                dev: None,
                alias: None,
            },
            Dep {
                ecosystem: "cargo",
                name: "serde".to_string(),
                current: "1.0.0".to_string(),
                file: "Cargo.toml".to_string(),
                indirect: false,
                dev: None,
                alias: None,
            },
            Dep {
                ecosystem: "npm",
                name: "left-pad".to_string(),
                current: "1.3.0".to_string(),
                file: "package.json".to_string(),
                indirect: false,
                dev: None,
                alias: None,
            },
        ];
        let doc = cyclonedx_from(&deps);
        assert_eq!(doc["bomFormat"], "CycloneDX");
        let components = doc["components"].as_array().unwrap();
        assert_eq!(components.len(), 2);
        assert_eq!(components[0]["purl"], "pkg:cargo/serde@1.0.0");
        assert_eq!(components[1]["purl"], "pkg:npm/left-pad@1.3.0");
    }

    #[test]
    fn md_cell_escapes_markup_and_collapses_whitespace() {
        let out = md_cell("a <b> & | `c`\n\td");
        assert!(out.contains("&lt;b&gt;"), "{out}");
        assert!(out.contains("&amp;"), "{out}");
        assert!(out.contains("\\|"), "{out}");
        assert!(out.contains("\\`"), "{out}");
        assert!(!out.contains('\n'), "{out}");
        assert!(!out.contains('<'), "{out}");
        assert!(!out.contains('>'), "{out}");
    }
}
