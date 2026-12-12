//! EPSS (Exploit Prediction Scoring System) scores from the FIRST.org API.
//!
//! `--epss` asks the public API once per scan for the CVEs referenced by the
//! advisories and attaches the 30-day exploitation probability and its
//! percentile to each advisory. The endpoint needs no key; requests are chunked
//! so a large `--transitive` graph stays within URL limits.

use crate::http::https_get;
use crate::model::{Epss, SecurityFinding, Vuln};
use std::collections::{HashMap, HashSet};

/// CVEs referenced by an advisory: its own id plus any CVE aliases.
fn cves_of(vuln: &Vuln) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    if vuln.id.to_ascii_uppercase().starts_with("CVE-") {
        out.push(vuln.id.as_str());
    }
    for alias in &vuln.aliases {
        if alias.to_ascii_uppercase().starts_with("CVE-") {
            out.push(alias.as_str());
        }
    }
    out
}

/// Parse a `GET /data/v1/epss` body into `CVE -> score` (keys upper-cased).
fn parse_scores(body: &str) -> HashMap<String, Epss> {
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(body) else {
        return HashMap::new();
    };
    let mut map = HashMap::new();
    for item in doc
        .get("data")
        .and_then(|d| d.as_array())
        .into_iter()
        .flatten()
    {
        let number = |key: &str| {
            item.get(key)
                .and_then(|x| x.as_str())
                .and_then(|s| s.parse::<f64>().ok())
        };
        let (Some(cve), Some(score), Some(percentile)) = (
            item.get("cve").and_then(|x| x.as_str()),
            number("epss"),
            number("percentile"),
        ) else {
            continue;
        };
        map.insert(cve.to_ascii_uppercase(), Epss { score, percentile });
    }
    map
}

/// Attach EPSS scores to every advisory that names a CVE.
///
/// Returns the number of request chunks that failed: the caller surfaces them
/// as lookup errors so a partial enrichment never looks complete.
pub fn enrich(findings: &mut [SecurityFinding], timeout_secs: Option<u64>) -> usize {
    crate::http::set_thread_timeout(timeout_secs);
    let mut cves: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for finding in findings.iter() {
        for vuln in &finding.vulns {
            for cve in cves_of(vuln) {
                let key = cve.to_ascii_uppercase();
                if seen.insert(key) {
                    cves.push(cve.to_string());
                }
            }
        }
    }
    if cves.is_empty() {
        return 0;
    }

    let mut scores: HashMap<String, Epss> = HashMap::new();
    let mut failed = 0usize;
    for chunk in cves.chunks(100) {
        let path = format!("/data/v1/epss?cve={}", chunk.join(","));
        match https_get("api.first.org", &path) {
            Ok(body) => scores.extend(parse_scores(&body)),
            Err(_) => failed += 1,
        }
    }

    for finding in findings.iter_mut() {
        for vuln in &mut finding.vulns {
            vuln.epss = cves_of(vuln)
                .into_iter()
                .find_map(|cve| scores.get(&cve.to_ascii_uppercase()).copied());
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scores_and_skips_malformed_entries() {
        let body = serde_json::json!({
            "status": "OK",
            "data": [
                { "cve": "CVE-2021-44228", "epss": "0.94350", "percentile": "0.99912" },
                { "cve": "CVE-2020-0001", "epss": "bad", "percentile": "0.1" }
            ]
        })
        .to_string();
        let map = parse_scores(&body);
        assert_eq!(map.len(), 1);
        let hit = map.get("CVE-2021-44228").unwrap();
        assert!((hit.score - 0.94350).abs() < 1e-9);
        assert!((hit.percentile - 0.99912).abs() < 1e-9);
    }

    #[test]
    fn collects_cve_ids_from_id_and_aliases() {
        let vuln = Vuln {
            id: "GHSA-x".into(),
            summary: String::new(),
            aliases: vec!["CVE-2021-1".into(), "RUSTSEC-2021-1".into()],
            severity: None,
            fixed: None,
            published: None,
            cvss: None,
            epss: None,
        };
        assert_eq!(cves_of(&vuln), vec!["CVE-2021-1"]);
    }

    #[test]
    fn no_cve_means_no_request() {
        let mut findings: Vec<SecurityFinding> = Vec::new();
        assert_eq!(enrich(&mut findings, None), 0);
    }
}
