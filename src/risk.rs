//! Explainable risk score for security findings.
//!
//! The score is a plain sum of named contributions (severity, direct/transitive
//! exposure, usage, fix availability, advisory age, production reachability), so
//! a high score can always be traced back to the factors that produced it.

use crate::model::{Risk, SecurityFinding, Vuln};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_days() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() / 86_400)
        .unwrap_or(0)
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's
/// `days_from_civil`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Parse the date part of an OSV timestamp (`2021-05-08T00:00:00Z` or
/// `2021-05-08`) into days since the Unix epoch.
fn parse_date_days(s: &str) -> Option<i64> {
    let date = s.get(0..10)?;
    let mut it = date.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// Heuristic: does this source path live in tests, examples or fixtures rather
/// than production code? Path-based only (a Rust `#[cfg(test)]` module in a
/// production file is not detected).
fn is_test_path(path: &str) -> bool {
    let lower = path.replace('\\', "/").to_ascii_lowercase();
    let segments: Vec<&str> = lower.split('/').collect();
    if segments.iter().any(|s| {
        matches!(
            *s,
            "test"
                | "tests"
                | "__tests__"
                | "spec"
                | "specs"
                | "bench"
                | "benches"
                | "example"
                | "examples"
                | "testdata"
                | "fixtures"
                | "mocks"
        )
    }) {
        return true;
    }
    let file = segments.last().copied().unwrap_or("");
    file.starts_with("test_")
        || file.contains(".test.")
        || file.contains(".spec.")
        || file.ends_with("_test.rs")
        || file.ends_with("_test.go")
        || file.ends_with("_test.py")
        || file.ends_with("_spec.rb")
        || file.ends_with("test.cs")
        || file.ends_with("tests.cs")
        || file.ends_with("test.java")
        || file.ends_with("tests.java")
        || file.ends_with("test.kt")
        || file.ends_with("spec.kt")
}

/// Highest severity across advisories, with its score contribution.
fn severity_points(vulns: &[Vuln]) -> (u8, &'static str) {
    let mut best = (0u8, "unknown");
    for v in vulns {
        let (points, label) = match v
            .severity
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("critical") => (40, "critical"),
            Some("high") => (30, "high"),
            Some("moderate") | Some("medium") => (18, "medium"),
            Some("low") => (8, "low"),
            _ => (12, "unknown"),
        };
        if points > best.0 {
            best = (points, label);
        }
    }
    best
}

/// Score and explain one finding at the current time.
pub fn assess(finding: &SecurityFinding) -> Risk {
    assess_at(finding, now_days())
}

/// Deterministic core of [`assess`], with the current day injected for tests.
pub fn assess_at(finding: &SecurityFinding, now_days: u64) -> Risk {
    let mut score: u32 = 0;
    let mut factors: Vec<String> = Vec::new();

    if !finding.vulns.is_empty() {
        let (points, label) = severity_points(&finding.vulns);
        score += u32::from(points);
        factors.push(format!("{label} severity (+{points})"));
    }
    if finding.vulns.len() > 1 {
        let extra = ((finding.vulns.len() - 1).min(3) * 2) as u8;
        score += u32::from(extra);
        factors.push(format!("{} advisories (+{extra})", finding.vulns.len()));
    }

    if finding.indirect {
        score += 4;
        factors.push("transitive dependency (+4)".to_string());
    } else {
        score += 8;
        factors.push("direct dependency (+8)".to_string());
    }

    if finding.dev == Some(true) {
        score = score.saturating_sub(10);
        factors.push("development-only dependency (-10)".to_string());
    }

    match &finding.usage {
        Some(u) if u.is_unused() => {
            factors.push("not referenced in source (+0)".to_string());
        }
        Some(u) => {
            let prod = u.files.iter().filter(|p| !is_test_path(p)).count();
            let tests = u.files.len().saturating_sub(prod);
            if prod > 0 {
                score += 15;
                factors.push(format!(
                    "reachable from production code ({prod} file(s), +15)"
                ));
            } else if tests > 0 {
                score += 5;
                factors.push(format!(
                    "referenced only from tests/examples ({tests} file(s), +5)"
                ));
            } else {
                factors.push("source reference count unknown (+0)".to_string());
            }
        }
        None if finding.indirect => {
            score += 4;
            factors.push("transitive reachability unknown (+4)".to_string());
        }
        None => {
            score += 8;
            factors.push("usage not scanned (+8)".to_string());
        }
    }

    match finding.vulns.iter().find_map(|v| v.fixed.as_deref()) {
        Some(fixed) => factors.push(format!("fix published ({fixed}, +0)")),
        None => {
            score += 12;
            factors.push("no fixed version published (+12)".to_string());
        }
    }

    let age = finding
        .vulns
        .iter()
        .filter_map(|v| v.published.as_deref())
        .filter_map(parse_date_days)
        .map(|day| now_days.saturating_sub(day.max(0) as u64))
        .max();
    match age {
        Some(days) if days >= 365 => {
            score += 10;
            factors.push(format!("known for {days} day(s) (+10)"));
        }
        Some(days) if days >= 180 => {
            score += 7;
            factors.push(format!("known for {days} day(s) (+7)"));
        }
        Some(days) if days >= 90 => {
            score += 5;
            factors.push(format!("known for {days} day(s) (+5)"));
        }
        Some(days) if days >= 30 => {
            score += 3;
            factors.push(format!("known for {days} day(s) (+3)"));
        }
        Some(days) => factors.push(format!("known for {days} day(s) (+0)")),
        None => factors.push("advisory age unknown (+0)".to_string()),
    }

    let score = score.min(100) as u8;
    let level = match score {
        70..=100 => "critical",
        45..=69 => "high",
        25..=44 => "medium",
        _ => "low",
    };
    Risk {
        score,
        level,
        factors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::Usage;

    fn vuln(severity: Option<&str>, fixed: Option<&str>, published: Option<&str>) -> Vuln {
        Vuln {
            id: "RUSTSEC-1".to_string(),
            summary: "demo".to_string(),
            aliases: vec![],
            severity: severity.map(String::from),
            fixed: fixed.map(String::from),
            published: published.map(String::from),
            cvss: None,
            epss: None,
        }
    }

    fn finding(indirect: bool, usage: Option<Usage>, vulns: Vec<Vuln>) -> SecurityFinding {
        SecurityFinding {
            ecosystem: "cargo",
            name: "demo".to_string(),
            current: "1.0.0".to_string(),
            indirect,
            dev: None,
            vulns,
            usage,
            path: Vec::new(),
            paths: Vec::new(),
            risk: Risk::default(),
            provenance: None,
        }
    }

    #[test]
    fn development_only_lowers_score() {
        let base = finding(false, None, vec![vuln(Some("high"), None, None)]);
        let with_dev = SecurityFinding {
            dev: Some(true),
            ..base.clone()
        };
        let a = assess_at(&base, 0);
        let b = assess_at(&with_dev, 0);
        assert!(b.score < a.score, "dev-only should score lower");
        assert!(
            b.factors.iter().any(|f| f.contains("development-only")),
            "factors: {:?}",
            b.factors
        );
    }

    #[test]
    fn date_parsing_round_trips_known_days() {
        assert_eq!(parse_date_days("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_date_days("2021-05-08"), Some(18755));
        assert_eq!(parse_date_days("not-a-date"), None);
        assert_eq!(parse_date_days("2021-13-01"), None);
    }

    #[test]
    fn critical_reachable_production_finding_scores_high() {
        let usage = Usage {
            references: 5,
            files: vec!["src/lib.rs".to_string(), "src/main.rs".to_string()],
        };
        let f = finding(
            false,
            Some(usage),
            vec![vuln(Some("CRITICAL"), Some("1.2.0"), Some("2019-01-01"))],
        );
        let r = assess_at(&f, parse_date_days("2024-01-01").unwrap() as u64);
        // 40 severity + 8 direct + 15 production + 0 fix + 10 age.
        assert_eq!(r.score, 73);
        assert_eq!(r.level, "critical");
        assert!(r.factors.iter().any(|x| x.contains("production code")));
        assert!(r.factors.iter().any(|x| x.contains("fix published (1.2.0")));
    }

    #[test]
    fn unused_transitive_finding_stays_low() {
        let usage = Usage {
            references: 0,
            files: Vec::new(),
        };
        let f = finding(
            true,
            Some(usage),
            vec![vuln(Some("low"), None, Some("2024-12-01"))],
        );
        let r = assess_at(&f, parse_date_days("2024-12-10").unwrap() as u64);
        // 8 severity + 4 transitive + 0 unused + 12 no fix + 0 young.
        assert_eq!(r.score, 24);
        assert_eq!(r.level, "low");
        assert!(r.factors.iter().any(|x| x.contains("not referenced")));
        assert!(r.factors.iter().any(|x| x.contains("no fixed version")));
    }

    #[test]
    fn test_only_usage_weighs_less_than_production() {
        let tests = finding(
            false,
            Some(Usage {
                references: 1,
                files: vec!["tests/it.rs".to_string()],
            }),
            vec![vuln(Some("medium"), Some("2.0.0"), None)],
        );
        let prod = finding(
            false,
            Some(Usage {
                references: 1,
                files: vec!["src/lib.rs".to_string()],
            }),
            vec![vuln(Some("medium"), Some("2.0.0"), None)],
        );
        let now = parse_date_days("2024-12-10").unwrap() as u64;
        let test_score = assess_at(&tests, now);
        let prod_score = assess_at(&prod, now);
        assert!(prod_score.score > test_score.score);
        assert!(
            test_score
                .factors
                .iter()
                .any(|x| x.contains("tests/examples"))
        );
    }
}
