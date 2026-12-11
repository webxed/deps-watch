//! CI policy gates.
//!
//! `--fail-on-new` fails when the baseline delta has new findings;
//! `--fail-on-severity LEVEL` fails when any current finding is at or above a
//! severity. A violation exits with code 4, distinct from scan errors (1) and
//! truncation (3).

use crate::delta::Finding;

/// Normalised advisory severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Low,
    Moderate,
    High,
    Critical,
}

impl Severity {
    pub fn parse(value: &str) -> Option<Severity> {
        match value.trim().to_ascii_lowercase().as_str() {
            "low" => Some(Severity::Low),
            "moderate" | "medium" => Some(Severity::Moderate),
            "high" => Some(Severity::High),
            "critical" => Some(Severity::Critical),
            _ => None,
        }
    }
}

/// True when at least one finding is at or above `level`.
///
/// Findings without a recognised severity never satisfy a severity gate.
pub fn severity_violation(findings: &[Finding], level: &str) -> bool {
    let Some(threshold) = Severity::parse(level) else {
        return false;
    };
    findings.iter().any(|finding| {
        finding
            .severity
            .as_deref()
            .and_then(Severity::parse)
            .is_some_and(|severity| severity >= threshold)
    })
}

/// True when at least one finding has a CVSS v3.1 base score at or above
/// `min`.
///
/// Findings whose advisory carries no computable v3 vector never satisfy a
/// CVSS gate, even at `min = 0`.
pub fn cvss_violation(findings: &[Finding], min: f64) -> bool {
    findings
        .iter()
        .any(|finding| finding.cvss.is_some_and(|score| score >= min))
}

/// Count outdated dependencies with a pending major update.
pub fn pending_majors(report: &crate::scan::Report) -> usize {
    report
        .outdated
        .iter()
        .filter(|dep| dep.bump == Some(crate::model::Bump::Major))
        .count()
}

/// One budget that a project exceeded.
#[derive(Debug, PartialEq, Eq)]
pub struct BudgetBreach {
    /// Ecosystem name, or `all` for the summed non-overridden ecosystems.
    pub scope: String,
    pub pending: usize,
    pub budget: usize,
}

/// Pending major updates beyond a budget. Ecosystems listed in `overrides` are
/// checked individually; the rest are summed and compared with `default_budget`
/// (when set). An empty override map with a default reproduces the plain
/// `--max-major` behaviour (one global check).
pub fn major_budget_breaches(
    report: &crate::scan::Report,
    default_budget: Option<usize>,
    overrides: &std::collections::BTreeMap<String, usize>,
) -> Vec<BudgetBreach> {
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for dep in &report.outdated {
        if dep.bump == Some(crate::model::Bump::Major) {
            *counts.entry(dep.ecosystem).or_default() += 1;
        }
    }
    let mut out = Vec::new();
    let mut rest = 0usize;
    for (ecosystem, count) in &counts {
        match overrides.get(*ecosystem) {
            Some(&budget) => {
                if *count > budget {
                    out.push(BudgetBreach {
                        scope: (*ecosystem).to_string(),
                        pending: *count,
                        budget,
                    });
                }
            }
            None => rest += count,
        }
    }
    if let Some(budget) = default_budget
        && rest > budget
    {
        out.push(BudgetBreach {
            scope: "all".to_string(),
            pending: rest,
            budget,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(severity: Option<&str>) -> Finding {
        Finding {
            fingerprint: "cargo:demo:GHSA-a".to_string(),
            ecosystem: "cargo",
            package: "demo".to_string(),
            advisory: "GHSA-a".to_string(),
            severity: severity.map(str::to_string),
            cvss: None,
            summary: "s".to_string(),
        }
    }

    #[test]
    fn parses_common_severity_spellings() {
        assert_eq!(Severity::parse("HIGH"), Some(Severity::High));
        assert_eq!(Severity::parse("moderate"), Some(Severity::Moderate));
        assert_eq!(Severity::parse("medium"), Some(Severity::Moderate));
        assert_eq!(Severity::parse("unknown"), None);
    }

    #[test]
    fn severity_gate_is_inclusive() {
        let findings = [finding(Some("high"))];
        assert!(severity_violation(&findings, "high"));
        assert!(severity_violation(&findings, "moderate"));
        assert!(!severity_violation(&findings, "critical"));
    }

    #[test]
    fn unknown_severity_does_not_trip_the_gate() {
        let findings = [finding(None), finding(Some("weird"))];
        assert!(!severity_violation(&findings, "low"));
    }

    fn scored(cvss: Option<f64>) -> Finding {
        Finding {
            fingerprint: "cargo:demo:GHSA-a".to_string(),
            ecosystem: "cargo",
            package: "demo".to_string(),
            advisory: "GHSA-a".to_string(),
            severity: None,
            cvss,
            summary: "s".to_string(),
        }
    }

    #[test]
    fn cvss_gate_is_inclusive() {
        let findings = [scored(Some(7.5))];
        assert!(cvss_violation(&findings, 7.5));
        assert!(cvss_violation(&findings, 7.0));
        assert!(!cvss_violation(&findings, 8.0));
    }

    #[test]
    fn unscored_findings_never_trip_the_cvss_gate() {
        let findings = [scored(None)];
        assert!(!cvss_violation(&findings, 0.0));
    }

    fn report_with(bumps: &[crate::model::Bump]) -> crate::scan::Report {
        use crate::model::Outdated;
        crate::scan::Report {
            project: "p".to_string(),
            total: bumps.len(),
            outdated: bumps
                .iter()
                .enumerate()
                .map(|(i, bump)| Outdated {
                    ecosystem: "cargo",
                    name: format!("d{i}"),
                    current: "1.0.0".to_string(),
                    latest: "2.0.0".to_string(),
                    dev: None,
                    alias: None,
                    repo: None,
                    bump: Some(*bump),
                    changelog: None,
                    usage: None,
                })
                .collect(),
            security: vec![],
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
    fn pending_majors_counts_only_major_bumps() {
        use crate::model::Bump;
        let report = report_with(&[Bump::Major, Bump::Minor, Bump::Major, Bump::Patch]);
        assert_eq!(pending_majors(&report), 2);
        assert_eq!(pending_majors(&report_with(&[Bump::Minor])), 0);
    }

    #[test]
    fn major_budget_breaches_per_ecosystem() {
        use crate::model::{Bump, Outdated};
        let dep = |eco: &'static str, bump: Bump| Outdated {
            ecosystem: eco,
            name: "d".to_string(),
            current: "1.0.0".to_string(),
            latest: "2.0.0".to_string(),
            dev: None,
            alias: None,
            repo: None,
            bump: Some(bump),
            changelog: None,
            usage: None,
        };
        let report = crate::scan::Report {
            project: "p".to_string(),
            total: 5,
            outdated: vec![
                dep("cargo", Bump::Major),
                dep("cargo", Bump::Major),
                dep("cargo", Bump::Major),
                dep("npm", Bump::Major),
                dep("npm", Bump::Minor),
            ],
            security: vec![],
            errors: 0,
            lookup_errors: Vec::new(),
            security_errors: 0,
            security_summary: None,
            timed_out: false,
            unused: vec![],
            usage_complete: true,
            audit: None,
            dependabot: None,
        };
        let mut overrides = std::collections::BTreeMap::new();
        overrides.insert("cargo".to_string(), 2usize);
        // cargo has 3 > 2; the rest (npm, 1) is under the default 5.
        let breaches = major_budget_breaches(&report, Some(5), &overrides);
        assert_eq!(breaches.len(), 1);
        assert_eq!(breaches[0].scope, "cargo");
        assert_eq!(breaches[0].pending, 3);
        assert_eq!(breaches[0].budget, 2);
        // No overrides: one global check, 4 majors > 3.
        let none = std::collections::BTreeMap::new();
        let all = major_budget_breaches(&report, Some(3), &none);
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].scope, "all");
        assert_eq!(all[0].pending, 4);
    }
}
