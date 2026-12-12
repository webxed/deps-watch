//! Waivers with expiry.
//!
//! A waiver suppresses one finding from the baseline delta until it expires:
//!
//! ```toml
//! [[waiver]]
//! fingerprint = "cargo:lodash:GHSA-xxxx"
//! reason = "not reachable in our build"
//! owner = "platform"
//! expires = "2026-12-31"
//! ```
//!
//! `expires` is an ISO date (`YYYY-MM-DD`, UTC). A missing `expires` means the
//! waiver never expires. Expired waivers are kept in the file but reported and
//! no longer suppress anything.
//!
//! Active waivers also keep the matching advisory out of the
//! `--fail-on-new`/`--fail-on-severity` gates: a waived finding is accepted risk,
//! so it must neither fail the build nor count as news.

use crate::delta::vuln_fingerprint;
use crate::scan::Report;
use std::collections::BTreeSet;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// One waiver entry.
#[derive(Debug, Clone)]
pub struct Waiver {
    pub fingerprint: String,
    pub reason: String,
    pub owner: Option<String>,
    pub expires: Option<String>,
}

/// All waivers from one file.
#[derive(Debug, Default, Clone)]
pub struct Waivers {
    pub items: Vec<Waiver>,
}

#[derive(serde::Deserialize)]
struct File {
    #[serde(default)]
    waiver: Vec<Raw>,
}

#[derive(serde::Deserialize)]
struct Raw {
    fingerprint: String,
    #[serde(default)]
    reason: String,
    owner: Option<String>,
    expires: Option<String>,
}

impl Waivers {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let file: File = toml::from_str(text).map_err(|e| format!("waivers toml: {e}"))?;
        let mut items = Vec::new();
        for (i, raw) in file.waiver.into_iter().enumerate() {
            let fingerprint = raw.fingerprint.trim().to_string();
            if fingerprint.is_empty() {
                return Err(format!("waiver #{}: empty fingerprint", i + 1));
            }
            if let Some(expires) = &raw.expires {
                parse_date(expires)
                    .map_err(|e| format!("waiver #{} ({fingerprint}): {e}", i + 1))?;
            }
            items.push(Waiver {
                fingerprint,
                reason: raw.reason,
                owner: raw.owner,
                expires: raw.expires,
            });
        }
        Ok(Waivers { items })
    }

    /// Today's UTC date as `YYYY-MM-DD`.
    pub fn today() -> String {
        date_from_unix(now_unix())
    }

    /// Split into active fingerprints and expired waivers for `today`.
    pub fn active(&self, today: &str) -> (BTreeSet<String>, Vec<&Waiver>) {
        let mut active = BTreeSet::new();
        let mut expired = Vec::new();
        for waiver in &self.items {
            let is_expired = waiver.expires.as_deref().is_some_and(|date| date < today);
            if is_expired {
                expired.push(waiver);
            } else {
                active.insert(waiver.fingerprint.clone());
            }
        }
        (active, expired)
    }

    /// JSON summary: active and expired entries plus how many current findings
    /// the active set suppressed.
    pub fn report_json(
        &self,
        active: &BTreeSet<String>,
        expired: &[&Waiver],
        findings: &[crate::delta::Finding],
    ) -> serde_json::Value {
        fn entry(waiver: &Waiver) -> serde_json::Value {
            serde_json::json!({
                "fingerprint": waiver.fingerprint,
                "reason": waiver.reason,
                "owner": waiver.owner,
                "expires": waiver.expires,
            })
        }
        let active_entries: Vec<_> = self
            .items
            .iter()
            .filter(|waiver| active.contains(&waiver.fingerprint))
            .map(entry)
            .collect();
        let expired_entries: Vec<_> = expired.iter().map(|waiver| entry(waiver)).collect();
        let suppressed = findings
            .iter()
            .filter(|finding| active.contains(&finding.fingerprint))
            .count();
        serde_json::json!({
            "active": active_entries,
            "expired": expired_entries,
            "suppressed": suppressed,
        })
    }
}

/// Copy of `report` with actively waived findings removed from `security`.
pub fn filter_report(report: &Report, active: &BTreeSet<String>) -> Report {
    let mut out = report.clone();
    for finding in &mut out.security {
        finding
            .vulns
            .retain(|v| !active.contains(&vuln_fingerprint(finding.ecosystem, &finding.name, v)));
    }
    out.security.retain(|f| !f.vulns.is_empty());
    out
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// UTC date (`YYYY-MM-DD`) for seconds since the Unix epoch.
pub fn date_from_unix(secs: u64) -> String {
    let (year, month, day) = civil_from_days((secs / 86_400) as i64);
    format!("{year:04}-{month:02}-{day:02}")
}

fn parse_date(s: &str) -> Result<(), String> {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(format!("bad date `{s}`, expected YYYY-MM-DD"));
    }
    let year: i32 = s[0..4].parse().map_err(|_| format!("bad year in `{s}`"))?;
    let month: u32 = s[5..7].parse().map_err(|_| format!("bad month in `{s}`"))?;
    let day: u32 = s[8..10].parse().map_err(|_| format!("bad day in `{s}`"))?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year < 1970 {
        return Err(format!("out-of-range date `{s}`"));
    }
    Ok(())
}

/// Howard Hinnant's `civil_from_days`: days since 1970-01-01 → (year, month, day).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SecurityFinding, Vuln};

    fn finding(eco: &'static str, name: &str, id: &str) -> SecurityFinding {
        SecurityFinding {
            ecosystem: eco,
            name: name.to_string(),
            current: "1.0.0".to_string(),
            indirect: false,
            dev: None,
            usage: None,
            path: Vec::new(),
            paths: Vec::new(),
            risk: crate::model::Risk::default(),
            provenance: None,
            vulns: vec![Vuln {
                id: id.to_string(),
                summary: "x".to_string(),
                aliases: vec![],
                severity: None,
                fixed: None,
                published: None,
                cvss: None,
                epss: None,
            }],
        }
    }

    fn report() -> Report {
        Report {
            project: "p".to_string(),
            total: 1,
            outdated: vec![],
            security: vec![finding("cargo", "demo", "GHSA-a")],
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
    fn dates_are_iso_and_correct() {
        assert_eq!(date_from_unix(0), "1970-01-01");
        assert_eq!(date_from_unix(20_000 * 86_400), "2024-10-04");
    }

    #[test]
    fn parses_and_validates_expiry() {
        let w = Waivers::parse(
            "[[waiver]]\nfingerprint = \"cargo:demo:GHSA-a\"\nexpires = \"2030-01-01\"\n",
        )
        .unwrap();
        assert_eq!(w.items.len(), 1);
        assert!(
            Waivers::parse("[[waiver]]\nfingerprint = \"x\"\nexpires = \"2030-1-1\"\n").is_err()
        );
        assert!(Waivers::parse("[[waiver]]\nfingerprint = \"\"\n").is_err());
    }

    #[test]
    fn active_and_expired_split() {
        let w = Waivers::parse(
            "[[waiver]]\nfingerprint = \"a\"\nexpires = \"2026-01-01\"\n[[waiver]]\nfingerprint = \"b\"\nexpires = \"2026-12-31\"\n[[waiver]]\nfingerprint = \"c\"\n",
        )
        .unwrap();
        let (active, expired) = w.active("2026-06-01");
        assert!(!active.contains("a"));
        assert!(active.contains("b"));
        assert!(active.contains("c"));
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].fingerprint, "a");
    }

    #[test]
    fn filters_waived_findings() {
        let mut active = BTreeSet::new();
        active.insert("cargo:demo:GHSA-a".to_string());
        let out = filter_report(&report(), &active);
        assert!(out.security.is_empty());
        assert_eq!(report().security.len(), 1, "original must be untouched");
    }

    #[test]
    fn waived_finding_does_not_trip_the_severity_gate() {
        let mut report = report();
        report.security[0].vulns[0].severity = Some("HIGH".to_string());

        // Without a waiver the high advisory trips the gate.
        let all = crate::delta::findings(&report);
        assert!(crate::policy::severity_violation(&all, "high"));

        // Waiving it is accepted risk: the filtered view no longer trips.
        let mut active = BTreeSet::new();
        active.insert("cargo:demo:GHSA-a".to_string());
        let filtered = filter_report(&report, &active);
        let kept = crate::delta::findings(&filtered);
        assert!(!crate::policy::severity_violation(&kept, "high"));
    }

    #[test]
    fn report_json_counts_active_expired_and_suppressed() {
        let w = Waivers::parse(
            "[[waiver]]\nfingerprint = \"cargo:demo:GHSA-a\"\nreason = \"r\"\nexpires = \"2030-01-01\"\n[[waiver]]\nfingerprint = \"old\"\nexpires = \"2020-01-01\"\n",
        )
        .unwrap();
        let (active, expired) = w.active("2026-06-01");
        let findings = crate::delta::findings(&report());
        let doc = w.report_json(&active, &expired, &findings);
        assert_eq!(doc["active"].as_array().unwrap().len(), 1);
        assert_eq!(doc["expired"].as_array().unwrap().len(), 1);
        assert_eq!(doc["suppressed"], 1);
    }
}
