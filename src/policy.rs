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

/// Count outdated dependencies with a pending major update.
pub fn pending_majors(report: &crate::scan::Report) -> usize {
    report
        .outdated
        .iter()
        .filter(|dep| dep.bump == Some(crate::model::Bump::Major))
        .count()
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
                    repo: None,
                    bump: Some(*bump),
                    changelog: None,
                    usage: None,
                })
                .collect(),
            security: vec![],
            errors: 0,
            security_errors: 0,
            timed_out: false,
            unused: vec![],
            usage_complete: true,
            audit: None,
        }
    }

    #[test]
    fn pending_majors_counts_only_major_bumps() {
        use crate::model::Bump;
        let report = report_with(&[Bump::Major, Bump::Minor, Bump::Major, Bump::Patch]);
        assert_eq!(pending_majors(&report), 2);
        assert_eq!(pending_majors(&report_with(&[Bump::Minor])), 0);
    }
}
