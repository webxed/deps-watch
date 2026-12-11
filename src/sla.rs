//! Per-severity SLA thresholds.
//!
//! A finding is due `days` after it was first seen; the clock lives in
//! `--state` history. The thresholds are data, so a project can pin its own
//! policy in `.deps-watch.toml` or pass `--sla critical=7,high=30,...`.

use std::collections::BTreeMap;

/// Severity buckets, in reporting order. The project vocabulary is
/// `critical`/`high`/`moderate`/`low` (OSV says MODERATE; `medium` is accepted
/// as an alias).
pub const BUCKETS: [&str; 4] = ["critical", "high", "moderate", "low"];

/// Default thresholds in days: critical 7, high 30, moderate 90, low 180.
pub fn defaults() -> BTreeMap<&'static str, u64> {
    [
        ("critical", 7),
        ("high", 30),
        ("moderate", 90),
        ("low", 180),
    ]
    .into_iter()
    .collect()
}

/// Parse `critical=7,high=30,medium=90,low=180`.
///
/// Bucket names are case-insensitive. An unknown bucket, a missing `=`, a bad
/// number, or an empty spec is an error: a typo must not silently disable a
/// gate.
pub fn parse_spec(spec: &str) -> Result<BTreeMap<&'static str, u64>, String> {
    let mut out = BTreeMap::new();
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (name, days) = part
            .split_once('=')
            .ok_or_else(|| format!("expected bucket=days, got {part:?}"))?;
        let bucket = BUCKETS
            .iter()
            .copied()
            .find(|b| b.eq_ignore_ascii_case(name.trim()))
            .or_else(|| {
                // `medium` is the common spelling of OSV's MODERATE.
                name.trim()
                    .eq_ignore_ascii_case("medium")
                    .then_some("moderate")
            })
            .ok_or_else(|| {
                format!(
                    "unknown severity {name:?}; expected one of {}",
                    BUCKETS.join(", ")
                )
            })?;
        let days: u64 = days
            .trim()
            .parse()
            .map_err(|_| format!("bad day count in {part:?}"))?;
        out.insert(bucket, days);
    }
    if out.is_empty() {
        return Err("empty SLA spec".to_string());
    }
    Ok(out)
}

/// Days allowed for `severity`, when the bucket is known.
pub fn days_for(days: &BTreeMap<&'static str, u64>, severity: Option<&str>) -> Option<u64> {
    let bucket = crate::state::State::severity_bucket(severity);
    days.get(bucket.as_str()).copied()
}

/// Days left before the deadline, and whether it is reached.
///
/// `due_in_days` is negative once overdue. `breached` fires when the age
/// reaches the threshold: a 7-day SLA is due on day 7, not a day early.
pub fn evaluate(age_days: u64, sla_days: u64) -> (i64, bool) {
    (sla_days as i64 - age_days as i64, age_days >= sla_days)
}

/// One finding past its severity deadline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breach {
    pub fingerprint: String,
    pub package: String,
    pub advisory: String,
    pub severity: Option<String>,
    pub age_days: u64,
    pub sla_days: u64,
    pub due_in_days: i64,
    pub first_seen: u64,
    pub last_seen: u64,
}

/// Evaluate every finding against its severity SLA.
///
/// `first_seen` comes from `--state` history; a finding without an entry is new,
/// so its age is zero. Severities without a configured threshold are skipped
/// (the tool does not invent a deadline).
pub fn breaches(
    findings: &[crate::delta::Finding],
    first_seen: &BTreeMap<String, u64>,
    days: &BTreeMap<&'static str, u64>,
    now: u64,
) -> Vec<Breach> {
    let mut out = Vec::new();
    for finding in findings {
        let Some(sla_days) = days_for(days, finding.severity.as_deref()) else {
            continue;
        };
        let first = first_seen.get(&finding.fingerprint).copied().unwrap_or(now);
        let age_days = now.saturating_sub(first) / 86_400;
        let (due_in_days, breached) = evaluate(age_days, sla_days);
        if breached {
            out.push(Breach {
                fingerprint: finding.fingerprint.clone(),
                package: finding.package.clone(),
                advisory: finding.advisory.clone(),
                severity: finding.severity.clone(),
                age_days,
                sla_days,
                due_in_days,
                first_seen: first,
                last_seen: now,
            });
        }
    }
    out.sort_by(|a, b| {
        a.due_in_days
            .cmp(&b.due_in_days)
            .then(a.package.cmp(&b.package))
    });
    out
}

/// Report block for `--sla`: thresholds, breaches, and the clock they used.
pub fn to_json(
    days: &BTreeMap<&'static str, u64>,
    breaches: &[Breach],
    now: u64,
) -> serde_json::Value {
    serde_json::json!({
        "days": days,
        "now": now,
        "breached": breaches.iter().map(|b| serde_json::json!({
            "fingerprint": b.fingerprint,
            "package": b.package,
            "advisory": b.advisory,
            "severity": b.severity.as_deref(),
            "age_days": b.age_days,
            "sla_days": b.sla_days,
            "due_in_days": b.due_in_days,
            "first_seen": b.first_seen,
             "last_seen": b.last_seen,
        })).collect::<Vec<_>>(),
        "count": breaches.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_documented_days() {
        let d = defaults();
        assert_eq!(d["critical"], 7);
        assert_eq!(d["high"], 30);
        assert_eq!(d["moderate"], 90);
        assert_eq!(d["low"], 180);
    }

    #[test]
    fn medium_is_an_alias_for_moderate() {
        let d = parse_spec("medium=45").unwrap();
        assert_eq!(d["moderate"], 45);
    }

    #[test]
    fn spec_parses_and_is_case_insensitive() {
        let d = parse_spec(" Critical=1, high = 2 ").unwrap();
        assert_eq!(d["critical"], 1);
        assert_eq!(d["high"], 2);
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn bad_specs_are_errors() {
        assert!(parse_spec("").is_err());
        assert!(parse_spec("critical").is_err());
        assert!(parse_spec("urgent=1").is_err());
        assert!(parse_spec("critical=seven").is_err());
    }

    #[test]
    fn days_for_uses_the_severity_bucket() {
        let d = defaults();
        assert_eq!(days_for(&d, Some("HIGH")), Some(30));
        assert_eq!(days_for(&d, Some("moderate")), Some(90));
        assert_eq!(days_for(&d, Some("unknown-severity")), None);
        assert_eq!(days_for(&d, None), None);
        let mut custom = d;
        custom.insert("critical", 1);
        assert_eq!(days_for(&custom, Some("critical")), Some(1));
    }

    #[test]
    fn boundary_is_due_today_not_a_day_early() {
        assert_eq!(evaluate(6, 7), (1, false));
        assert_eq!(evaluate(7, 7), (0, true));
        assert_eq!(evaluate(8, 7), (-1, true));
    }

    fn finding(fp: &str, severity: Option<&str>) -> crate::delta::Finding {
        crate::delta::Finding {
            fingerprint: fp.to_string(),
            ecosystem: "cargo",
            package: format!("pkg-{fp}"),
            advisory: "CVE-1".to_string(),
            severity: severity.map(String::from),
            cvss: None,
            summary: "s".to_string(),
        }
    }

    #[test]
    fn new_findings_are_not_breached_and_old_ones_are() {
        let days = defaults();
        let now = 1_000u64 * 86_400;
        let mut seen = BTreeMap::new();
        seen.insert("old".to_string(), now - 8 * 86_400);
        seen.insert("edge".to_string(), now - 7 * 86_400);
        let findings = vec![
            finding("new", Some("critical")),
            finding("old", Some("critical")),
            finding("edge", Some("critical")),
            finding("unrated", Some("unknown")),
        ];
        let out = breaches(&findings, &seen, &days, now);
        let ids: Vec<&str> = out.iter().map(|b| b.fingerprint.as_str()).collect();
        assert_eq!(ids, vec!["old", "edge"], "sorted by due_in_days");
        assert_eq!(out[0].due_in_days, -1);
        assert_eq!(out[1].due_in_days, 0);
    }

    #[test]
    fn json_carries_thresholds_and_count() {
        let days = defaults();
        let empty = breaches(&[], &BTreeMap::new(), &days, 0);
        let doc = to_json(&days, &empty, 0);
        assert_eq!(doc["count"], 0);
        assert_eq!(doc["days"]["high"], 30);
    }
}
