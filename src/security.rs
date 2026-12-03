//! Optional security advisory lookup via the OSV.dev API.
//!
//! OSV aggregates RustSec (RUSTSEC-*), GitHub Security Advisories (GHSA-*),
//! CVEs and the native advisory feeds of the other ecosystems, so a single REST
//! endpoint covers all nine registries this tool knows about.

use crate::http::https_post;
use crate::model::Vuln;
use serde_json::Value;

fn osv_ecosystem(ecosystem: &str) -> Option<&'static str> {
    match ecosystem {
        "cargo" => Some("crates.io"),
        "pypi" => Some("PyPI"),
        "npm" => Some("npm"),
        "go" => Some("Go"),
        "composer" => Some("Packagist"),
        "nuget" => Some("NuGet"),
        "ruby" => Some("RubyGems"),
        "maven" => Some("Maven"),
        "pub" => Some("Pub"),
        _ => None,
    }
}

/// Advisories affecting `name` at `version` in `ecosystem`.
///
/// Unlike earlier versions, transport/parse failures are returned as `Err` so
/// the caller can surface them: an OSV outage must never look like "no vulns".
pub fn query(ecosystem: &str, name: &str, version: &str) -> Result<Vec<Vuln>, String> {
    let Some(eco) = osv_ecosystem(ecosystem) else {
        return Ok(vec![]);
    };
    let body = serde_json::json!({
        "package": { "name": name, "ecosystem": eco },
        "version": norm_version(version),
    })
    .to_string();
    let resp = https_post("api.osv.dev", "/v1/query", "application/json", &body)?;
    let v = serde_json::from_str::<Value>(&resp).map_err(|e| format!("osv json: {e}"))?;
    let Some(vulns) = v.get("vulns").and_then(|x| x.as_array()) else {
        return Ok(vec![]);
    };

    // OSV may return the same advisory from several sources (RUSTSEC + GHSA +
    // CVE). Collapse them by a canonical key (prefer RUSTSEC-/CVE- aliases).
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for vuln in vulns {
        let Some(key) = canonical_key(vuln) else { continue };
        if !seen.insert(key) {
            continue;
        }
        if let Some(parsed) = parse_vuln(vuln) {
            out.push(parsed);
        }
    }
    Ok(out)
}

fn canonical_key(v: &Value) -> Option<String> {
    let id = v.get("id")?.as_str()?.to_string();
    if let Some(aliases) = v.get("aliases").and_then(|x| x.as_array()) {
        for a in aliases.iter().filter_map(|x| x.as_str()) {
            if a.starts_with("RUSTSEC-") || a.starts_with("CVE-") {
                return Some(a.to_string());
            }
        }
    }
    Some(id)
}

fn parse_vuln(v: &Value) -> Option<Vuln> {
    let id = v.get("id")?.as_str()?.to_string();
    let summary = v
        .get("summary")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let aliases = v
        .get("aliases")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let severity = v
        .get("database_specific")
        .and_then(|d| d.get("severity"))
        .and_then(|x| x.as_str())
        .map(String::from);
    Some(Vuln {
        id,
        summary,
        aliases,
        severity,
    })
}

fn norm_version(v: &str) -> String {
    let v = v.trim().trim_start_matches('v');
    let parts: Vec<&str> = v.split('.').collect();
    match parts.len() {
        1 => format!("{}.0.0", parts[0]),
        2 => format!("{}.{}.0", parts[0], parts[1]),
        _ => v.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecosystem_mapping() {
        assert_eq!(osv_ecosystem("cargo"), Some("crates.io"));
        assert_eq!(osv_ecosystem("pypi"), Some("PyPI"));
        assert_eq!(osv_ecosystem("maven"), Some("Maven"));
        assert_eq!(osv_ecosystem("ruby"), Some("RubyGems"));
        assert_eq!(osv_ecosystem("unknown"), None);
    }

    #[test]
    fn version_normalized() {
        assert_eq!(norm_version("0.1"), "0.1.0");
        assert_eq!(norm_version("v2"), "2.0.0");
        assert_eq!(norm_version("1.2.3"), "1.2.3");
    }

    #[test]
    fn canonical_key_prefers_advisory_aliases() {
        let cve_first = serde_json::json!({
            "id": "GHSA-x",
            "aliases": ["CVE-2020-1", "RUSTSEC-2020-0001"]
        });
        assert_eq!(
            canonical_key(&cve_first).as_deref(),
            Some("CVE-2020-1")
        );
        let rustsec_only = serde_json::json!({
            "id": "GHSA-y",
            "aliases": ["RUSTSEC-2020-0001"]
        });
        assert_eq!(
            canonical_key(&rustsec_only).as_deref(),
            Some("RUSTSEC-2020-0001")
        );
        let plain = serde_json::json!({ "id": "GHSA-z" });
        assert_eq!(canonical_key(&plain).as_deref(), Some("GHSA-z"));
        assert_eq!(canonical_key(&serde_json::json!({})), None);
    }

    #[test]
    fn vuln_parsed() {
        let v = serde_json::json!({
            "id": "GHSA-a",
            "summary": "bad",
            "aliases": ["CVE-1"],
            "database_specific": { "severity": "HIGH" }
        });
        let parsed = parse_vuln(&v).unwrap();
        assert_eq!(parsed.id, "GHSA-a");
        assert_eq!(parsed.summary, "bad");
        assert_eq!(parsed.aliases, vec!["CVE-1".to_string()]);
        assert_eq!(parsed.severity.as_deref(), Some("HIGH"));
        assert!(parse_vuln(&serde_json::json!({})).is_none());
    }
}
