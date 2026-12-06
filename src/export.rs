//! SARIF 2.1.0, CycloneDX 1.5 and static HTML exporters.

use crate::audit::Kind;
use crate::delta::{self, Finding};
use crate::model::Dep;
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
    out.push_str("th{background:#f6f8fa}h2{margin-top:2rem}code{background:#f6f8fa;padding:.1rem .25rem}</style></head><body>");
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
                vulns: vec![Vuln {
                    id: "GHSA-a".to_string(),
                    summary: "bad thing".to_string(),
                    aliases: vec![],
                    severity: Some("HIGH".to_string()),
                }],
            }],
            errors: 0,
            security_errors: 0,
            timed_out: false,
            unused: vec![],
            usage_complete: true,
            audit: None,
        }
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
            vulns: vec![crate::model::Vuln {
                id: "RUSTSEC-1".to_string(),
                summary: "`u` is unmaintained".to_string(),
                aliases: vec![],
                severity: None,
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
            },
            Dep {
                ecosystem: "cargo",
                name: "serde".to_string(),
                current: "1.0.0".to_string(),
                file: "Cargo.toml".to_string(),
                indirect: false,
            },
            Dep {
                ecosystem: "npm",
                name: "left-pad".to_string(),
                current: "1.3.0".to_string(),
                file: "package.json".to_string(),
                indirect: false,
            },
        ];
        let doc = cyclonedx_from(&deps);
        assert_eq!(doc["bomFormat"], "CycloneDX");
        let components = doc["components"].as_array().unwrap();
        assert_eq!(components.len(), 2);
        assert_eq!(components[0]["purl"], "pkg:cargo/serde@1.0.0");
        assert_eq!(components[1]["purl"], "pkg:npm/left-pad@1.3.0");
    }
}
