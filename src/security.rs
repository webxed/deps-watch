//! Optional security advisory lookup via the OSV.dev API.
//!
//! OSV aggregates RustSec (RUSTSEC-*), GitHub Security Advisories (GHSA-*),
//! CVEs and the native advisory feeds of the other ecosystems, so a single REST
//! endpoint covers all nine registries this tool knows about.

use crate::http::{https_get, https_post};
use crate::model::Vuln;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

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
        let Some(key) = canonical_key(vuln) else {
            continue;
        };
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

fn fixed_version(v: &Value) -> Option<String> {
    v.get("affected")?.as_array()?.iter().find_map(|a| {
        a.get("ranges")?.as_array()?.iter().find_map(|r| {
            r.get("events")?
                .as_array()?
                .iter()
                .find_map(|e| e.get("fixed").and_then(|x| x.as_str()).map(String::from))
        })
    })
}

fn is_withdrawn(v: &Value) -> bool {
    v.get("withdrawn").and_then(|x| x.as_str()).is_some()
}

fn parse_vuln(v: &Value) -> Option<Vuln> {
    // A withdrawn advisory is no longer valid; never report it.
    if is_withdrawn(v) {
        return None;
    }
    let id = v.get("id")?.as_str()?.to_string();
    let summary = v
        .get("summary")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .trim_end()
        .to_string();
    let aliases = v
        .get("aliases")
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let severity = v
        .get("database_specific")
        .and_then(|d| d.get("severity"))
        .and_then(|x| x.as_str())
        .map(String::from);
    let published = v
        .get("published")
        .and_then(|x| x.as_str())
        .or_else(|| v.get("modified").and_then(|x| x.as_str()))
        .map(String::from);
    let cvss = cvss_score(v);
    Some(Vuln {
        id,
        summary,
        aliases,
        severity,
        fixed: fixed_version(v),
        published,
        cvss,
        epss: None,
    })
}

/// CVSS v3 base score from the first `CVSS_V3` entry of `severity`, if any.
///
/// OSV stores the vector (not the number) under `score`, so the score is
/// computed here. v2/v4 vectors are ignored rather than mis-scored.
fn cvss_score(v: &Value) -> Option<f64> {
    v.get("severity")?
        .as_array()?
        .iter()
        .find(|entry| entry.get("type").and_then(|t| t.as_str()) == Some("CVSS_V3"))
        .and_then(|entry| entry.get("score").and_then(|s| s.as_str()))
        .and_then(crate::cvss::score_from_vector)
}

/// Pick the canonical severity (`critical`/`high`/`moderate`/`low`/`none`).
///
/// The advisory's own severity text wins; when it is missing or unknown, the
/// CVSS v3.1 band is used. `None` when neither is available.
pub fn normalize_severity(raw: Option<&str>, cvss: Option<f64>) -> Option<&'static str> {
    if let Some(text) = raw {
        let mapped = match text.trim().to_ascii_lowercase().as_str() {
            "critical" => Some("critical"),
            "high" => Some("high"),
            "moderate" | "medium" => Some("moderate"),
            "low" => Some("low"),
            "none" | "negligible" | "informational" | "info" => Some("none"),
            _ => None,
        };
        if mapped.is_some() {
            return mapped;
        }
    }
    let score = cvss?;
    Some(if score >= 9.0 {
        "critical"
    } else if score >= 7.0 {
        "high"
    } else if score >= 4.0 {
        "moderate"
    } else if score > 0.0 {
        "low"
    } else {
        "none"
    })
}

/// Resolve one advisory from a revalidated body and an optional cached derived
/// view.
///
/// Returns the advisory (or `None` for a withdrawn one) and whether it came
/// from the derived view. A derived value that no longer deserialises
/// (corrupted, or written by an older model) is ignored so the raw body is
/// parsed instead: only a body that cannot be parsed at all is an error.
fn resolve_vuln(body: &str, derived: Option<String>) -> Result<(Option<Vuln>, bool), String> {
    if let Some(json) = derived
        && let Ok(vuln) = serde_json::from_str::<Vuln>(&json)
    {
        crate::metrics::note_structural_cache_hit();
        return Ok((Some(vuln), true));
    }
    let value = serde_json::from_str::<Value>(body).map_err(|e| format!("json: {e}"))?;
    // Withdrawn is a valid answer with nothing to report, not a bad payload.
    if is_withdrawn(&value) {
        return Ok((None, false));
    }
    parse_vuln(&value)
        .map(|vuln| (Some(vuln), false))
        .ok_or_else(|| "bad shape".to_string())
}

/// Per-target result of a batched OSV lookup.
pub enum Outcome {
    /// Looked up successfully (possibly with zero advisories).
    Vulns(Vec<Vuln>),
    /// The lookup failed.
    Error(String),
    /// Skipped because the scan deadline passed.
    Skipped,
}

/// OSV `querybatch` accepts a bounded number of queries per request; stay well
/// under the documented limit so a large `--transitive` graph is chunked.
const BATCH_SIZE: usize = 1000;

/// Shape tag for a cached parsed OSV advisory (`/v1/vulns/{id}`). Bumping it
/// retires every previously stored derived value.
const OSV_VULN_SHAPE: &str = "osv-vuln-v3";

fn past(deadline: Option<Instant>) -> bool {
    deadline.map(|d| Instant::now() >= d).unwrap_or(false)
}

pub fn canonical_key_of(v: &Vuln) -> String {
    for a in &v.aliases {
        if a.starts_with("RUSTSEC-") || a.starts_with("CVE-") {
            return a.clone();
        }
    }
    v.id.clone()
}

fn dedupe(vulns: Vec<Vuln>) -> Vec<Vuln> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Vuln> = Vec::new();
    for v in vulns {
        if seen.insert(canonical_key_of(&v)) {
            out.push(v);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn mark_chunk(
    outcomes: &mut [Outcome],
    index: &[usize],
    base: usize,
    len: usize,
    msg: Option<String>,
) {
    for j in 0..len {
        outcomes[index[base + j]] = match &msg {
            Some(e) => Outcome::Error(e.clone()),
            None => Outcome::Skipped,
        };
    }
}

/// Apply one `querybatch` `results` array to the per-target id lists.
///
/// OSV aligns `results` with the submitted `queries`. A shorter array means the
/// tail of the chunk was not actually checked, so those targets are marked as
/// failed instead of being reported as "no advisories". Extra results beyond the
/// chunk length cannot be matched to a target and are ignored.
fn absorb_batch(
    outcomes: &mut [Outcome],
    index: &[usize],
    base: usize,
    chunk_len: usize,
    ids: &mut [Vec<String>],
    results: &[Value],
) {
    let matched = results.len().min(chunk_len);
    for (j, res) in results.iter().take(matched).enumerate() {
        let ti = index[base + j];
        if let Some(vulns) = res.get("vulns").and_then(|x| x.as_array()) {
            for vv in vulns {
                if let Some(id) = vv.get("id").and_then(|x| x.as_str()) {
                    ids[ti].push(id.to_string());
                }
            }
        }
    }
    if matched < chunk_len {
        mark_chunk(
            outcomes,
            index,
            base + matched,
            chunk_len - matched,
            Some(format!(
                "osv batch: short results ({matched} of {chunk_len})"
            )),
        );
    }
}

/// Look up advisories for many `(ecosystem, name, version)` targets with OSV
/// `querybatch` (ids only), then fetch each unique advisory once from
/// `/v1/vulns/{id}` and share it across targets.
///
/// Cost is one request per `BATCH_SIZE` targets plus one per unique advisory
/// instead of one request per target, so large (especially `--transitive`) scans
/// are much cheaper and load OSV far less. Runs on the calling thread so it
/// reuses the caller's per-thread timeout.
pub fn query_many(
    targets: &[(&'static str, String, String)],
    timeout_secs: Option<u64>,
    deadline: Option<Instant>,
) -> Vec<Outcome> {
    crate::http::set_thread_timeout(timeout_secs);
    let n = targets.len();
    let mut outcomes: Vec<Outcome> = (0..n).map(|_| Outcome::Vulns(Vec::new())).collect();
    if n == 0 {
        return outcomes;
    }

    // Only ecosystems OSV knows are sent; the rest stay "no advisories".
    let mut index: Vec<usize> = Vec::new();
    let mut queries: Vec<Value> = Vec::new();
    for (i, (eco, name, ver)) in targets.iter().enumerate() {
        if let Some(osv) = osv_ecosystem(eco) {
            if crate::negative::get(&negative_key(osv, name, ver)).is_some() {
                // Known to have no advisories (recently): skip the request.
                crate::metrics::note_negative_cache_hit();
                continue;
            }
            index.push(i);
            queries.push(serde_json::json!({
                "package": { "name": name, "ecosystem": osv },
                "version": norm_version(ver),
            }));
        }
    }
    if queries.is_empty() {
        return outcomes;
    }

    // Phase 1: batched id lookups (results align with the queries).
    let mut ids: Vec<Vec<String>> = vec![Vec::new(); n];
    for (chunk_no, chunk) in queries.chunks(BATCH_SIZE).enumerate() {
        let base = chunk_no * BATCH_SIZE;
        if past(deadline) {
            mark_chunk(&mut outcomes, &index, base, chunk.len(), None);
            continue;
        }
        let body = serde_json::json!({ "queries": chunk }).to_string();
        let resp = match https_post("api.osv.dev", "/v1/querybatch", "application/json", &body) {
            Ok(r) => r,
            Err(e) => {
                mark_chunk(
                    &mut outcomes,
                    &index,
                    base,
                    chunk.len(),
                    Some(format!("osv batch: {e}")),
                );
                continue;
            }
        };
        let parsed: Value = match serde_json::from_str(&resp) {
            Ok(v) => v,
            Err(e) => {
                mark_chunk(
                    &mut outcomes,
                    &index,
                    base,
                    chunk.len(),
                    Some(format!("osv json: {e}")),
                );
                continue;
            }
        };
        let Some(results) = parsed.get("results").and_then(|x| x.as_array()) else {
            mark_chunk(
                &mut outcomes,
                &index,
                base,
                chunk.len(),
                Some("osv batch: no results".to_string()),
            );
            continue;
        };
        absorb_batch(&mut outcomes, &index, base, chunk.len(), &mut ids, results);
    }

    // Phase 2: fetch each unique advisory once.
    let mut unique: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for list in &ids {
        for id in list {
            if seen.insert(id.clone()) {
                unique.push(id.clone());
            }
        }
    }
    let mut details: HashMap<String, Result<Option<Vuln>, String>> = HashMap::new();
    let mut deadline_hit = false;
    for id in &unique {
        if past(deadline) {
            deadline_hit = true;
            break;
        }
        let path = format!("/v1/vulns/{id}");
        let res = match https_get("api.osv.dev", &path) {
            Ok(body) => {
                let key = crate::http::https_cache_key("api.osv.dev", &path);
                // A warm `304` reuses the parsed advisory; a fresh `200` body
                // (which cleared the derived view) is parsed and remembered.
                let derived = crate::http_cache::derived(&key, OSV_VULN_SHAPE);
                match resolve_vuln(&body, derived) {
                    Ok((vuln, from_derived)) => {
                        // Re-parse and re-store when the derived view was absent
                        // or unusable, so a corrupted entry heals itself.
                        if !from_derived
                            && let Some(vuln) = &vuln
                            && let Ok(json) = serde_json::to_string(vuln)
                        {
                            crate::http_cache::remember_derived(&key, OSV_VULN_SHAPE, json);
                        }
                        Ok(vuln)
                    }
                    Err(e) => Err(format!("osv vuln {id}: {e}")),
                }
            }
            Err(e) => Err(format!("osv vuln {id}: {e}")),
        };
        details.insert(id.clone(), res);
    }

    // Phase 3: assemble per-target advisories, collapsing duplicate ids.
    for i in 0..n {
        if !matches!(&outcomes[i], Outcome::Vulns(_)) {
            continue;
        }
        let mut vulns: Vec<Vuln> = Vec::new();
        let mut error: Option<String> = None;
        for id in &ids[i] {
            match details.get(id) {
                Some(Ok(Some(v))) => vulns.push(v.clone()),
                // Withdrawn: the lookup succeeded, there is simply nothing to
                // report. Keep the other advisories for this package.
                Some(Ok(None)) => {}
                Some(Err(e)) => {
                    error = Some(e.clone());
                    break;
                }
                None => {
                    if deadline_hit {
                        outcomes[i] = Outcome::Skipped;
                    } else {
                        error = Some(format!("osv vuln {id}: not fetched"));
                    }
                    break;
                }
            }
        }
        if let Some(e) = error {
            outcomes[i] = Outcome::Error(e);
        } else if matches!(&outcomes[i], Outcome::Vulns(_)) {
            outcomes[i] = Outcome::Vulns(dedupe(vulns));
        }
    }

    // Remember authoritative "no advisories" answers so a repeat scan can skip
    // these targets entirely. Skipped and errored lookups stay uncached.
    for (i, (eco, name, ver)) in targets.iter().enumerate() {
        if let Some(osv) = osv_ecosystem(eco)
            && matches!(&outcomes[i], Outcome::Vulns(v) if v.is_empty())
        {
            crate::negative::put(
                &negative_key(osv, name, ver),
                "no advisories",
                crate::negative::DEFAULT_TTL,
            );
        }
    }

    outcomes
}

/// Negative-cache key for an OSV target.
fn negative_key(osv: &str, name: &str, version: &str) -> String {
    format!(
        "osv:{osv}:{}:{}",
        name.to_lowercase(),
        norm_version(version)
    )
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
        assert_eq!(canonical_key(&cve_first).as_deref(), Some("CVE-2020-1"));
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
    fn resolve_vuln_falls_back_to_body_when_derived_is_bad() {
        let body = serde_json::json!({
            "id": "GHSA-b",
            "summary": "from body",
            "database_specific": { "severity": "HIGH" }
        })
        .to_string();

        // Corrupted derived view: parse the body instead of failing.
        let (vuln, from_derived) = resolve_vuln(&body, Some("not json".to_string())).unwrap();
        assert!(!from_derived);
        let vuln = vuln.expect("live advisory");
        assert_eq!(vuln.id, "GHSA-b");
        assert_eq!(vuln.summary, "from body");

        // Valid derived view: reuse it and skip the body.
        let derived = serde_json::to_string(&vuln).unwrap();
        let (again, from_derived) = resolve_vuln("ignored", Some(derived)).unwrap();
        assert!(from_derived);
        assert_eq!(again.expect("live advisory").id, "GHSA-b");

        // No derived view: parse the body.
        let (plain, from_derived) = resolve_vuln(&body, None).unwrap();
        assert!(!from_derived);
        assert_eq!(plain.expect("live advisory").id, "GHSA-b");

        // A withdrawn advisory is a successful lookup with nothing to report.
        let withdrawn = serde_json::json!({
            "id": "GHSA-w",
            "withdrawn": "2024-01-01T00:00:00Z"
        })
        .to_string();
        assert!(resolve_vuln(&withdrawn, None).unwrap().0.is_none());

        // Neither usable: an error.
        assert!(resolve_vuln("not json", Some("also not json".to_string())).is_err());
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
        assert_eq!(parsed.fixed, None);
        assert_eq!(parsed.published, None);
        assert!(parse_vuln(&serde_json::json!({})).is_none());
    }

    #[test]
    fn withdrawn_advisories_are_dropped() {
        let v = serde_json::json!({
            "id": "GHSA-w",
            "summary": "retracted",
            "withdrawn": "2024-01-01T00:00:00Z"
        });
        assert!(parse_vuln(&v).is_none());
        let live = serde_json::json!({ "id": "GHSA-l", "withdrawn": null });
        assert!(parse_vuln(&live).is_some());
    }

    #[test]
    fn severity_normalizes_from_text_or_cvss() {
        assert_eq!(normalize_severity(Some("HIGH"), None), Some("high"));
        assert_eq!(normalize_severity(Some("Moderate"), None), Some("moderate"));
        assert_eq!(
            normalize_severity(Some("UNKNOWN"), Some(9.8)),
            Some("critical")
        );
        assert_eq!(normalize_severity(None, Some(7.5)), Some("high"));
        assert_eq!(normalize_severity(None, Some(4.0)), Some("moderate"));
        assert_eq!(normalize_severity(None, Some(2.0)), Some("low"));
        assert_eq!(normalize_severity(None, Some(0.0)), Some("none"));
        assert_eq!(normalize_severity(None, None), None);
    }

    #[test]
    fn vuln_keeps_fixed_version_and_publish_date() {
        let v = serde_json::json!({
            "id": "GHSA-f",
            "published": "2021-05-08T00:00:00Z",
            "affected": [{
                "ranges": [{ "events": [{ "introduced": "0" }, { "fixed": "1.2.3" }] }]
            }]
        });
        let parsed = parse_vuln(&v).unwrap();
        assert_eq!(parsed.fixed.as_deref(), Some("1.2.3"));
        assert_eq!(parsed.published.as_deref(), Some("2021-05-08T00:00:00Z"));
    }

    #[test]
    fn vuln_computes_cvss_from_the_v3_vector() {
        let v = serde_json::json!({
            "id": "GHSA-c",
            "severity": [
                { "type": "CVSS_V2", "score": "AV:N/AC:L/Au:N/C:C/I:C/A:C" },
                { "type": "CVSS_V3", "score": "CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H" }
            ]
        });
        let parsed = parse_vuln(&v).unwrap();
        assert_eq!(parsed.cvss, Some(9.8));
    }

    #[test]
    fn vuln_without_v3_vector_has_no_cvss() {
        let v = serde_json::json!({
            "id": "GHSA-d",
            "severity": [{ "type": "CVSS_V4", "score": "CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N" }]
        });
        assert_eq!(parse_vuln(&v).unwrap().cvss, None);
    }

    #[test]
    fn advisory_summary_drops_trailing_space() {
        let v = serde_json::json!({
            "id": "GHSA-t",
            "summary": "incomplete fix "
        });
        let parsed = parse_vuln(&v).unwrap();
        assert_eq!(parsed.summary, "incomplete fix");
    }

    #[test]
    fn canonical_key_of_prefers_cve_alias() {
        let v = Vuln {
            id: "GHSA-1".into(),
            summary: String::new(),
            aliases: vec!["CVE-2020-1".into()],
            severity: None,
            fixed: None,
            published: None,
            cvss: None,
            epss: None,
        };
        assert_eq!(canonical_key_of(&v), "CVE-2020-1");
    }

    #[test]
    fn dedupe_collapses_shared_alias_and_sorts() {
        let a = Vuln {
            id: "GHSA-b".into(),
            summary: String::new(),
            aliases: vec!["CVE-1".into()],
            severity: None,
            fixed: None,
            published: None,
            cvss: None,
            epss: None,
        };
        let b = Vuln {
            id: "GHSA-a".into(),
            summary: String::new(),
            aliases: vec!["CVE-1".into()],
            severity: None,
            fixed: None,
            published: None,
            cvss: None,
            epss: None,
        };
        let c = Vuln {
            id: "GHSA-c".into(),
            summary: String::new(),
            aliases: vec![],
            severity: None,
            fixed: None,
            published: None,
            cvss: None,
            epss: None,
        };
        let out = dedupe(vec![a, b, c]);
        let ids: Vec<&str> = out.iter().map(|v| v.id.as_str()).collect();
        // a and b share CVE-1 -> collapsed; the surviving list is sorted by id.
        assert_eq!(ids, vec!["GHSA-b", "GHSA-c"]);
    }

    #[test]
    fn short_batch_results_fail_unmatched_targets() {
        let mut outcomes = vec![
            Outcome::Vulns(Vec::new()),
            Outcome::Vulns(Vec::new()),
            Outcome::Vulns(Vec::new()),
        ];
        let index = vec![0, 1, 2];
        let mut ids: Vec<Vec<String>> = vec![Vec::new(); 3];
        let results = vec![serde_json::json!({
            "vulns": [{ "id": "GHSA-a" }]
        })];

        absorb_batch(&mut outcomes, &index, 0, 3, &mut ids, &results);

        assert_eq!(ids[0], vec!["GHSA-a".to_string()]);
        assert!(matches!(&outcomes[0], Outcome::Vulns(_)));
        for o in &outcomes[1..] {
            match o {
                Outcome::Error(msg) => assert!(msg.contains("short results")),
                _ => panic!("unmatched target must fail closed"),
            }
        }
    }

    #[test]
    fn negative_key_normalises_version_and_name() {
        assert_eq!(
            negative_key("crates.io", "Serde", "v1.2"),
            "osv:crates.io:serde:1.2.0"
        );
    }
}
