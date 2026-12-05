//! SARIF 2.1.0 and CycloneDX 1.5 exporters.

use crate::delta::{self, Finding};
use crate::model::Dep;
use crate::scan::Report;
use serde_json::{Value, json};

/// SARIF 2.1.0 document for the security findings in `report`.
pub fn sarif(report: &Report, project: &str) -> Value {
    let findings = delta::findings(report);
    let mut rules = Vec::with_capacity(findings.len());
    let mut results = Vec::with_capacity(findings.len());
    for finding in &findings {
        rules.push(rule(finding));
        results.push(result(finding, project));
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
