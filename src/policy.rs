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

/// True when at least one finding's EPSS probability is at or above `min`.
///
/// `scores` maps a canonical advisory key ([`Finding::advisory`]) to the EPSS
/// probability. Findings with no score never satisfy the gate, even at `min=0`.
pub fn epss_violation(
    findings: &[Finding],
    scores: &std::collections::HashMap<String, f64>,
    min: f64,
) -> bool {
    findings.iter().any(|finding| {
        scores
            .get(&finding.advisory)
            .is_some_and(|score| *score >= min)
    })
}

/// Case-insensitive glob match supporting `*` and `?`.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let t: Vec<char> = text.to_ascii_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Outcome level of a policy rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Info,
    Warn,
    Fail,
}

impl State {
    pub fn parse(value: &str) -> Option<State> {
        match value.trim().to_ascii_lowercase().as_str() {
            "info" => Some(State::Info),
            "warn" | "warning" => Some(State::Warn),
            "fail" | "error" => Some(State::Fail),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            State::Info => "info",
            State::Warn => "warn",
            State::Fail => "fail",
        }
    }
}

/// How rule matches combine into one report outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Worst state among any rule that matches any finding.
    #[default]
    Any,
    /// Worst state among rules that match *every* finding.
    All,
}

/// Exit code per policy state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitCodes {
    pub info: u8,
    pub warn: u8,
    pub fail: u8,
}

impl Default for ExitCodes {
    fn default() -> Self {
        ExitCodes {
            info: 0,
            warn: 0,
            fail: 4,
        }
    }
}

impl ExitCodes {
    pub fn for_state(self, state: State) -> u8 {
        match state {
            State::Info => self.info,
            State::Warn => self.warn,
            State::Fail => self.fail,
        }
    }
}

/// One policy rule: a state plus conditions (all conditions must hold).
#[derive(Debug, Clone)]
pub struct Rule {
    pub state: State,
    pub severity: Option<Severity>,
    pub cvss: Option<f64>,
    pub ecosystem: Option<String>,
    pub package: Option<String>,
    pub advisory: Option<String>,
}

impl Rule {
    fn matches(&self, finding: &Finding) -> bool {
        fn glob(pat: &Option<String>, text: &str) -> bool {
            match pat {
                None => true,
                Some(p) => glob_match(p, text),
            }
        }
        if let Some(threshold) = self.severity {
            match finding.severity.as_deref().and_then(Severity::parse) {
                Some(sev) if sev >= threshold => {}
                _ => return false,
            }
        }
        if let Some(min) = self.cvss {
            match finding.cvss {
                Some(score) if score >= min => {}
                _ => return false,
            }
        }
        glob(&self.ecosystem, finding.ecosystem)
            && glob(&self.package, &finding.package)
            && glob(&self.advisory, &finding.advisory)
    }
}

/// A parsed policy file: rules, aggregation mode and exit-code map.
#[derive(Debug, Clone)]
pub struct Policy {
    pub mode: Mode,
    pub exit: ExitCodes,
    pub rules: Vec<Rule>,
}

impl Policy {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        #[derive(serde::Deserialize)]
        struct RawExit {
            info: Option<u8>,
            warn: Option<u8>,
            fail: Option<u8>,
        }
        #[derive(serde::Deserialize)]
        struct RawRule {
            state: String,
            severity: Option<String>,
            cvss: Option<f64>,
            ecosystem: Option<String>,
            package: Option<String>,
            advisory: Option<String>,
        }
        #[derive(serde::Deserialize)]
        struct Raw {
            #[serde(default)]
            mode: Option<String>,
            #[serde(default)]
            exit: Option<RawExit>,
            #[serde(default)]
            rule: Vec<RawRule>,
        }

        let raw: Raw = toml::from_str(text).map_err(|e| format!("policy toml: {e}"))?;
        let mode = match raw.mode.as_deref() {
            None => Mode::Any,
            Some("any") => Mode::Any,
            Some("all") => Mode::All,
            Some(other) => {
                return Err(format!("policy mode must be `any` or `all`, got `{other}`"));
            }
        };
        let mut exit = ExitCodes::default();
        if let Some(e) = raw.exit {
            exit.info = e.info.unwrap_or(exit.info);
            exit.warn = e.warn.unwrap_or(exit.warn);
            exit.fail = e.fail.unwrap_or(exit.fail);
        }
        let mut rules = Vec::with_capacity(raw.rule.len());
        for (i, r) in raw.rule.into_iter().enumerate() {
            let at = i + 1;
            let state = State::parse(&r.state)
                .ok_or_else(|| format!("rule {at}: state must be info|warn|fail"))?;
            let severity = match r.severity.as_deref() {
                None => None,
                Some(s) => Some(Severity::parse(s).ok_or_else(|| {
                    format!("rule {at}: severity must be low|moderate|high|critical")
                })?),
            };
            if let Some(c) = r.cvss
                && !(0.0..=10.0).contains(&c)
            {
                return Err(format!("rule {at}: cvss must be 0-10"));
            }
            if r.severity.is_none()
                && r.cvss.is_none()
                && r.ecosystem.is_none()
                && r.package.is_none()
                && r.advisory.is_none()
            {
                return Err(format!("rule {at}: needs at least one condition"));
            }
            rules.push(Rule {
                state,
                severity,
                cvss: r.cvss,
                ecosystem: r.ecosystem,
                package: r.package,
                advisory: r.advisory,
            });
        }
        Ok(Policy { mode, exit, rules })
    }

    /// Evaluate the rules over `findings`.
    ///
    /// Returns the outcome state and the number of findings it accounts for, or
    /// `None` when nothing matched. `Any` reports the worst state any matched
    /// finding produced; `All` reports the worst state among rules that match
    /// *every* finding (requires at least one finding).
    pub fn evaluate(&self, findings: &[Finding]) -> Option<(State, usize)> {
        if findings.is_empty() || self.rules.is_empty() {
            return None;
        }
        match self.mode {
            Mode::Any => {
                let mut worst: Option<State> = None;
                let mut matched = 0usize;
                for finding in findings {
                    let mut own: Option<State> = None;
                    for rule in &self.rules {
                        if rule.matches(finding) {
                            own = own.max(Some(rule.state));
                        }
                    }
                    if own.is_some() {
                        matched += 1;
                        worst = worst.max(own);
                    }
                }
                worst.map(|state| (state, matched))
            }
            Mode::All => {
                let mut worst: Option<State> = None;
                for rule in &self.rules {
                    if findings.iter().all(|f| rule.matches(f)) {
                        worst = worst.max(Some(rule.state));
                    }
                }
                worst.map(|state| (state, findings.len()))
            }
        }
    }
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

    #[test]
    fn glob_matches_star_and_question() {
        assert!(glob_match("openssl*", "openssl-sys"));
        assert!(glob_match("*sys", "openssl-sys"));
        assert!(glob_match("OPENSSL*", "openssl"));
        assert!(glob_match("fo?", "foo"));
        assert!(glob_match("*", "anything"));
        assert!(!glob_match("openssl", "openssl-sys"));
        assert!(!glob_match("bar*", "foo"));
    }

    fn policy_finding(package: &str, severity: Option<&str>, cvss: Option<f64>) -> Finding {
        Finding {
            fingerprint: format!("cargo:{package}:GHSA-a"),
            ecosystem: "cargo",
            package: package.to_string(),
            advisory: "GHSA-a".to_string(),
            severity: severity.map(String::from),
            cvss,
            summary: "s".to_string(),
        }
    }

    fn policy(text: &str) -> Policy {
        Policy::parse(text).expect("policy parses")
    }

    #[test]
    fn policy_maps_severity_to_a_state() {
        let p = policy("[[rule]]\nstate = \"warn\"\nseverity = \"high\"\n");
        let findings = [policy_finding("a", Some("high"), None)];
        assert_eq!(p.evaluate(&findings), Some((State::Warn, 1)));
    }

    #[test]
    fn policy_any_picks_the_worst_state() {
        let p = policy(
            "[[rule]]\nstate = \"warn\"\nseverity = \"moderate\"\n\n[[rule]]\nstate = \"fail\"\nseverity = \"critical\"\n",
        );
        let findings = [
            policy_finding("a", Some("moderate"), None),
            policy_finding("b", Some("critical"), None),
        ];
        assert_eq!(p.evaluate(&findings), Some((State::Fail, 2)));
    }

    #[test]
    fn policy_all_needs_every_finding_to_match() {
        let p = policy("mode = \"all\"\n[[rule]]\nstate = \"fail\"\nseverity = \"high\"\n");
        let mixed = [
            policy_finding("a", Some("high"), None),
            policy_finding("b", Some("low"), None),
        ];
        assert_eq!(p.evaluate(&mixed), None);
        let all_high = [
            policy_finding("a", Some("high"), None),
            policy_finding("b", Some("critical"), None),
        ];
        assert_eq!(p.evaluate(&all_high), Some((State::Fail, 2)));
    }

    #[test]
    fn policy_conditions_combine_and_glob_on_package() {
        let p = policy("[[rule]]\nstate = \"fail\"\npackage = \"openssl*\"\ncvss = 7.0\n");
        let hit = [policy_finding("openssl-sys", Some("low"), Some(7.5))];
        assert_eq!(p.evaluate(&hit), Some((State::Fail, 1)));
        // CVSS too low, or package not matching, -> no outcome.
        assert_eq!(
            p.evaluate(&[policy_finding("openssl-sys", None, Some(5.0))]),
            None
        );
        assert_eq!(
            p.evaluate(&[policy_finding("other", None, Some(9.0))]),
            None
        );
    }

    #[test]
    fn policy_exit_codes_and_defaults() {
        let p = policy("[exit]\nfail = 7\n[[rule]]\nstate = \"fail\"\nseverity = \"low\"\n");
        assert_eq!(p.exit.for_state(State::Fail), 7);
        assert_eq!(p.exit.for_state(State::Warn), 0);
        assert_eq!(p.exit.for_state(State::Info), 0);
    }

    #[test]
    fn policy_rejects_bad_input() {
        assert!(Policy::parse("[[rule]]\nstate = \"nope\"\nseverity = \"high\"\n").is_err());
        assert!(Policy::parse("[[rule]]\nstate = \"fail\"\n").is_err());
        assert!(Policy::parse("[[rule]]\nstate = \"fail\"\ncvss = 42\n").is_err());
        assert!(Policy::parse("mode = \"some\"\n").is_err());
    }

    #[test]
    fn empty_policy_or_findings_never_match() {
        let p = policy("[[rule]]\nstate = \"fail\"\nseverity = \"low\"\n");
        assert_eq!(p.evaluate(&[]), None);
        assert_eq!(
            policy("").evaluate(&[policy_finding("a", Some("high"), None)]),
            None
        );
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
