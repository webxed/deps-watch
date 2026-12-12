//! Finding identity and baseline delta.
//!
//! A security finding is identified by `ecosystem + package + advisory` (the
//! advisory canonicalized to its RUSTSEC/CVE alias when present), which is
//! stable across runs, machines and package version bumps. Given a previous
//! `--json` report as a baseline, the current report is split into the findings
//! that are `new`, `fixed`, and `still_open`.

use crate::model::{SecurityFinding, Vuln};
use crate::scan::Report;
use std::collections::{BTreeMap, HashMap};

/// Stable identifier for one advisory on one package (version-independent).
pub fn vuln_fingerprint(ecosystem: &str, package: &str, v: &Vuln) -> String {
    format!(
        "{ecosystem}:{}:{}",
        package.to_lowercase(),
        crate::security::canonical_key_of(v)
    )
}

/// One flattened finding: a single advisory on a single package.
#[derive(Debug, Clone)]
pub struct Finding {
    pub fingerprint: String,
    pub ecosystem: &'static str,
    pub package: String,
    pub advisory: String,
    pub severity: Option<String>,
    pub cvss: Option<f64>,
    pub summary: String,
}

impl Finding {
    fn from_vuln(f: &SecurityFinding, v: &Vuln) -> Self {
        Finding {
            fingerprint: vuln_fingerprint(f.ecosystem, &f.name, v),
            ecosystem: f.ecosystem,
            package: f.name.clone(),
            advisory: crate::security::canonical_key_of(v),
            severity: v.severity.clone(),
            cvss: v.cvss,
            summary: v.summary.clone(),
        }
    }

    fn line(&self) -> String {
        let mut s = format!("[{}] {} {}", self.ecosystem, self.package, self.advisory);
        if let Some(sev) = &self.severity {
            s.push(' ');
            s.push_str(sev);
        }
        if !self.summary.is_empty() {
            s.push_str(" — ");
            s.push_str(&self.summary);
        }
        s
    }

    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "fingerprint": self.fingerprint,
            "ecosystem": self.ecosystem,
            "package": self.package,
            "advisory": self.advisory,
            "severity": self.severity,
            "cvss": self.cvss,
            "summary": self.summary,
        })
    }
}

/// Difference between a baseline report and the current one, by fingerprint.
pub struct Delta {
    pub new: Vec<Finding>,
    pub fixed: Vec<Finding>,
    pub still_open: Vec<Finding>,
}

impl Delta {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "new": self.new.iter().map(Finding::to_json).collect::<Vec<_>>(),
            "fixed": self.fixed.iter().map(Finding::to_json).collect::<Vec<_>>(),
            "still_open": self.still_open.iter().map(Finding::to_json).collect::<Vec<_>>(),
        })
    }

    pub fn to_text(&self) -> String {
        let mut out = format!(
            "security delta: {} new, {} fixed, {} still open\n",
            self.new.len(),
            self.fixed.len(),
            self.still_open.len()
        );
        for f in &self.new {
            out.push_str(&format!("  + {}\n", f.line()));
        }
        for f in &self.fixed {
            out.push_str(&format!("  - {}\n", f.line()));
        }
        out
    }
}

/// Mark each current finding whose package (same ecosystem, name and version)
/// had a different source in `baseline`. Findings without a comparable baseline
/// entry keep `changed = None`.
pub fn mark_source_changes(current: &mut Report, baseline: &Report) {
    let mut base: HashMap<(&str, String, String), String> = HashMap::new();
    for f in &baseline.security {
        let Some(src) = f.provenance.as_ref().and_then(|p| p.source.clone()) else {
            continue;
        };
        base.entry((f.ecosystem, f.name.to_lowercase(), f.current.clone()))
            .or_insert(src);
    }
    for f in &mut current.security {
        let Some(prov) = f.provenance.as_mut() else {
            continue;
        };
        let Some(src) = prov.source.clone() else {
            continue;
        };
        if let Some(prev) = base.get(&(f.ecosystem, f.name.to_lowercase(), f.current.clone())) {
            prov.changed = Some(*prev != src);
        }
    }
}

/// Compute the delta between `baseline` and `current`.
pub fn diff(baseline: &Report, current: &Report) -> Delta {
    let base = index(baseline);
    let cur = index(current);

    let mut new = Vec::new();
    let mut still_open = Vec::new();
    for (key, finding) in &cur {
        if base.contains_key(key) {
            still_open.push(finding.clone());
        } else {
            new.push(finding.clone());
        }
    }
    let mut fixed = Vec::new();
    for (key, finding) in &base {
        if !cur.contains_key(key) {
            fixed.push(finding.clone());
        }
    }
    Delta {
        new,
        fixed,
        still_open,
    }
}

/// Every flattened finding in `report`, one per stable fingerprint.
pub fn findings(report: &Report) -> Vec<Finding> {
    index(report).into_values().collect()
}

/// Fingerprint → finding, first one wins (duplicates are the same finding).
fn index(report: &Report) -> BTreeMap<String, Finding> {
    let mut map = BTreeMap::new();
    for f in &report.security {
        for v in &f.vulns {
            let finding = Finding::from_vuln(f, v);
            map.entry(finding.fingerprint.clone()).or_insert(finding);
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(id: &str, alias: &str) -> Vuln {
        Vuln {
            id: id.to_string(),
            summary: String::new(),
            aliases: vec![alias.to_string()],
            severity: None,
            fixed: None,
            published: None,
            cvss: None,
            epss: None,
        }
    }

    fn finding(eco: &'static str, pkg: &str, vulns: Vec<Vuln>) -> SecurityFinding {
        SecurityFinding {
            ecosystem: eco,
            name: pkg.to_string(),
            current: "1.0.0".to_string(),
            indirect: false,
            dev: None,
            usage: None,
            path: Vec::new(),
            paths: Vec::new(),
            risk: crate::model::Risk::default(),
            provenance: None,
            vulns,
        }
    }

    fn report(sec: Vec<SecurityFinding>) -> Report {
        Report {
            project: ".".to_string(),
            total: 0,
            outdated: Vec::new(),
            security: sec,
            errors: 0,
            lookup_errors: Vec::new(),
            security_errors: 0,
            security_summary: None,
            timed_out: false,
            unused: Vec::new(),
            usage_complete: true,
            audit: None,
            dependabot: None,
        }
    }

    #[test]
    fn fingerprint_ignores_version_and_tracks_identity() {
        let a = finding("cargo", "serde", vec![v("GHSA-x", "CVE-1")]);
        let mut b = a.clone();
        b.current = "2.0.0".to_string();
        let fa = Finding::from_vuln(&a, &a.vulns[0]);
        let fb = Finding::from_vuln(&b, &b.vulns[0]);
        assert_eq!(fa.fingerprint, fb.fingerprint);

        let c = finding("cargo", "tokio", vec![v("GHSA-x", "CVE-1")]);
        let fc = Finding::from_vuln(&c, &c.vulns[0]);
        assert_ne!(fa.fingerprint, fc.fingerprint);
    }

    #[test]
    fn diff_classifies_new_fixed_still_open() {
        let base = report(vec![
            finding("cargo", "serde", vec![v("GHSA-1", "CVE-1")]),
            finding("cargo", "old", vec![v("GHSA-3", "CVE-3")]),
        ]);
        let cur = report(vec![
            finding("cargo", "serde", vec![v("GHSA-1", "CVE-1")]),
            finding("cargo", "new", vec![v("GHSA-2", "CVE-2")]),
        ]);
        let d = diff(&base, &cur);
        assert_eq!(d.new.len(), 1);
        assert_eq!(d.fixed.len(), 1);
        assert_eq!(d.still_open.len(), 1);
        assert_eq!(d.new[0].package, "new");
        assert_eq!(d.fixed[0].package, "old");
        assert_eq!(d.still_open[0].package, "serde");
    }

    #[test]
    fn source_change_is_flagged_against_baseline() {
        let mut base = finding("cargo", "serde", vec![v("GHSA-1", "CVE-1")]);
        base.provenance = Some(crate::model::Provenance {
            source: Some("crates.io".to_string()),
            checksum: Some("aaa".to_string()),
            changed: None,
        });
        let mut same = base.clone();
        same.provenance.as_mut().unwrap().changed = Some(false);
        let mut moved = base.clone();
        moved.provenance = Some(crate::model::Provenance {
            source: Some("https://mirror.example/index".to_string()),
            checksum: Some("bbb".to_string()),
            changed: Some(true),
        });
        let mut other_version = base.clone();
        other_version.current = "2.0.0".to_string();
        other_version.provenance = Some(crate::model::Provenance {
            source: Some("crates.io".to_string()),
            checksum: None,
            changed: None,
        });

        let baseline = report(vec![base]);
        let mut current = report(vec![same, moved, other_version]);
        mark_source_changes(&mut current, &baseline);
        assert_eq!(
            current.security[0].provenance.as_ref().unwrap().changed,
            Some(false)
        );
        assert_eq!(
            current.security[1].provenance.as_ref().unwrap().changed,
            Some(true)
        );
        assert_eq!(
            current.security[2].provenance.as_ref().unwrap().changed,
            None
        );
    }
}
