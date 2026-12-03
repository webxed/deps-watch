//! Optional security advisory lookup via the OSV.dev API.
//!
//! OSV aggregates RustSec (RUSTSEC-*), GitHub Security Advisories (GHSA-*),
//! CVEs and the native advisory feeds of the other ecosystems, so a single REST
//! endpoint covers all eight registries this tool knows about.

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
        "pub" => Some("Pub"),
        _ => None,
    }
}

/// Advisories affecting `name` at `version` in `ecosystem` (empty if none or on error).
pub fn query(ecosystem: &str, name: &str, version: &str) -> Vec<Vuln> {
    let Some(eco) = osv_ecosystem(ecosystem) else {
        return vec![];
    };
    let body = serde_json::json!({
        "package": { "name": name, "ecosystem": eco },
        "version": norm_version(version),
    })
    .to_string();
    let resp = match https_post("api.osv.dev", "/v1/query", "application/json", &body) {
        Ok(r) => r,
        Err(e) => {
            if std::env::var_os("DEPS_WATCH_DEBUG").is_some() {
                eprintln!("deps-watch: OSV query failed for {name}@{version}: {e}");
            }
            return vec![];
        }
    };
    if std::env::var_os("DEPS_WATCH_DEBUG").is_some() {
        eprintln!(
            "deps-watch: OSV raw {name}@{version}: {}",
            resp.chars().take(300).collect::<String>()
        );
    }
    let Ok(v) = serde_json::from_str::<Value>(&resp) else {
        if std::env::var_os("DEPS_WATCH_DEBUG").is_some() {
            eprintln!("deps-watch: OSV JSON parse failed for {name}");
        }
        return vec![];
    };
    let Some(vulns) = v.get("vulns").and_then(|x| x.as_array()) else {
        return vec![];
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
    out
}

fn canonical_key(v: &Value) -> Option<String> {    let id = v.get("id")?.as_str()?.to_string();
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
