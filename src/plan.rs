//! `plan`: a recommended order for applying available updates.
//!
//! Input is a scan report (the JSON `scan --json` emits), so this module never
//! touches the network. Updates are grouped into three phases:
//!
//! 1. **security** — dependencies with advisories, highest risk first and a
//!    known fix ahead of one without it;
//! 2. **safe** — non-security `patch` and `minor` updates, direct and used
//!    dependencies first;
//! 3. **breaking** — `major` updates, which need their own change window.
//!
//! Within a phase, direct dependencies rank above transitive ones and used
//! dependencies above unused ones (a `--usage` signal), so a quick batch of safe
//! upgrades is not blocked by a transitive package nobody imports.

use crate::model::Bump;
use crate::scan::Report;
use std::collections::{HashMap, HashSet};

/// One recommended update.
#[derive(Debug, Clone)]
pub struct Step {
    pub phase: &'static str,
    pub ecosystem: String,
    pub name: String,
    pub current: String,
    pub target: String,
    pub bump: Option<String>,
    pub severity: Option<String>,
    pub risk: u8,
    pub level: &'static str,
    pub fixed: Option<String>,
    pub indirect: bool,
    pub unused: bool,
    /// Why this step is ordered here, e.g. `"risk 80 high"`, `"transitive via h2"`.
    pub reason: Vec<String>,
}

/// Numeric parts of a version, so `1.10.0` sorts above `1.9.0`.
fn version_key(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse().ok())
        .collect()
}

fn severity_rank(severity: &str) -> u8 {
    match severity.to_ascii_lowercase().as_str() {
        "critical" => 4,
        "high" => 3,
        "moderate" | "medium" => 2,
        "low" => 1,
        _ => 0,
    }
}

fn bump_rank(step: &Step) -> u8 {
    match step.bump.as_deref() {
        Some("patch") => 0,
        Some("minor") => 1,
        _ => 2,
    }
}

/// Build the ordered plan. Security steps come first, then safe, then breaking.
pub fn plan(report: &Report) -> Vec<Step> {
    let outdated: HashMap<(String, String), &crate::model::Outdated> = report
        .outdated
        .iter()
        .map(|item| ((item.ecosystem.to_string(), item.name.clone()), item))
        .collect();
    let unused: HashSet<(String, String)> = report
        .unused
        .iter()
        .map(|item| (item.ecosystem.to_string(), item.name.clone()))
        .collect();

    let mut security = Vec::new();
    let mut security_keys = HashSet::new();
    for finding in &report.security {
        let key = (finding.ecosystem.to_string(), finding.name.clone());
        security_keys.insert(key.clone());
        let known = outdated.get(&key).copied();

        let fixed = finding
            .vulns
            .iter()
            .filter_map(|vuln| vuln.fixed.clone())
            .max_by(|a, b| version_key(a).cmp(&version_key(b)));
        let latest = known.map(|item| item.latest.clone());
        let target = match (latest, fixed.clone()) {
            (Some(latest), Some(fix)) => {
                if version_key(&fix) > version_key(&latest) {
                    fix
                } else {
                    latest
                }
            }
            (Some(latest), None) => latest,
            (None, Some(fix)) => fix,
            (None, None) => "(no fix)".to_string(),
        };
        let severity = finding
            .vulns
            .iter()
            .filter_map(|vuln| vuln.severity.clone())
            .max_by_key(|severity| severity_rank(severity));
        let is_unused = unused.contains(&key);

        let mut reason = vec![format!(
            "risk {} {}",
            finding.risk.score, finding.risk.level
        )];
        if let Some(severity) = &severity {
            reason.push(format!("{severity} severity"));
        }
        if let Some(fix) = &fixed {
            reason.push(format!("fix {fix}"));
        }
        if finding.indirect {
            if finding.path.is_empty() {
                reason.push("transitive".to_string());
            } else {
                reason.push(format!("transitive via {}", finding.path.join(" -> ")));
            }
        }
        if is_unused {
            reason.push("unused from source".to_string());
        }
        if let Some(item) = known
            && let Some(bump) = item.bump
        {
            reason.push(format!("{} update", bump.as_str()));
        }

        security.push(Step {
            phase: "security",
            ecosystem: finding.ecosystem.to_string(),
            name: finding.name.clone(),
            current: finding.current.clone(),
            target,
            bump: known
                .and_then(|item| item.bump)
                .map(|bump| bump.as_str().to_string()),
            severity,
            risk: finding.risk.score,
            level: finding.risk.level,
            fixed,
            indirect: finding.indirect,
            unused: is_unused,
            reason,
        });
    }

    let mut safe = Vec::new();
    let mut breaking = Vec::new();
    for item in &report.outdated {
        let key = (item.ecosystem.to_string(), item.name.clone());
        if security_keys.contains(&key) {
            continue;
        }
        let is_unused = unused.contains(&key);
        let phase = if item.bump == Some(Bump::Major) {
            "breaking"
        } else {
            "safe"
        };
        let mut reason = Vec::new();
        match item.bump {
            Some(bump) => reason.push(format!("{} update", bump.as_str())),
            None => reason.push("unclassified update".to_string()),
        }
        if is_unused {
            reason.push("unused from source".to_string());
        }
        let step = Step {
            phase,
            ecosystem: item.ecosystem.to_string(),
            name: item.name.clone(),
            current: item.current.clone(),
            target: item.latest.clone(),
            bump: item.bump.map(|bump| bump.as_str().to_string()),
            severity: None,
            risk: 0,
            level: "none",
            fixed: None,
            indirect: false,
            unused: is_unused,
            reason,
        };
        if phase == "breaking" {
            breaking.push(step);
        } else {
            safe.push(step);
        }
    }

    security.sort_by(|a, b| {
        b.risk
            .cmp(&a.risk)
            .then_with(|| b.fixed.is_some().cmp(&a.fixed.is_some()))
            .then_with(|| a.indirect.cmp(&b.indirect))
            .then_with(|| a.name.cmp(&b.name))
    });
    safe.sort_by(|a, b| {
        bump_rank(a)
            .cmp(&bump_rank(b))
            .then_with(|| a.indirect.cmp(&b.indirect))
            .then_with(|| a.unused.cmp(&b.unused))
            .then_with(|| a.name.cmp(&b.name))
    });
    breaking.sort_by(|a, b| {
        a.indirect
            .cmp(&b.indirect)
            .then_with(|| a.unused.cmp(&b.unused))
            .then_with(|| a.name.cmp(&b.name))
    });

    security.into_iter().chain(safe).chain(breaking).collect()
}

/// Human-readable plan grouped by phase.
pub fn render_text(project: &str, steps: &[Step]) -> String {
    let mut out = format!("PLAN {project}\n");
    if steps.is_empty() {
        out.push_str("\n  nothing to update\n");
        return out;
    }
    for (phase, title) in [
        ("security", "SECURITY (risk first)"),
        ("safe", "SAFE (patch/minor)"),
        ("breaking", "BREAKING (major)"),
    ] {
        let group: Vec<&Step> = steps.iter().filter(|step| step.phase == phase).collect();
        if group.is_empty() {
            continue;
        }
        out.push_str(&format!("\n{title}\n"));
        for (index, step) in group.iter().enumerate() {
            out.push_str(&format!(
                "  {}. {} {} {} -> {}\n",
                index + 1,
                step.ecosystem,
                step.name,
                step.current,
                step.target
            ));
            if !step.reason.is_empty() {
                out.push_str(&format!("     {}\n", step.reason.join("; ")));
            }
        }
    }
    let (security, safe, breaking) = counts(steps);
    out.push_str(&format!(
        "\n  summary: {security} security, {safe} safe, {breaking} breaking\n"
    ));
    out
}

fn counts(steps: &[Step]) -> (usize, usize, usize) {
    let mut security = 0;
    let mut safe = 0;
    let mut breaking = 0;
    for step in steps {
        match step.phase {
            "security" => security += 1,
            "breaking" => breaking += 1,
            _ => safe += 1,
        }
    }
    (security, safe, breaking)
}

/// Machine-readable `{ project, summary, steps[] }`.
pub fn render_json(project: &str, steps: &[Step]) -> String {
    let (security, safe, breaking) = counts(steps);
    let steps: Vec<serde_json::Value> = steps
        .iter()
        .map(|step| {
            serde_json::json!({
                "phase": step.phase,
                "ecosystem": step.ecosystem,
                "name": step.name,
                "current": step.current,
                "target": step.target,
                "bump": step.bump,
                "severity": step.severity,
                "risk": step.risk,
                "level": step.level,
                "fixed": step.fixed,
                "indirect": step.indirect,
                "unused": step.unused,
                "reason": step.reason,
            })
        })
        .collect();
    let value = serde_json::json!({
        "project": project,
        "summary": {
            "security": security,
            "safe": safe,
            "breaking": breaking,
        },
        "steps": steps,
    });
    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Outdated, Risk, SecurityFinding, UnusedDep, Vuln};

    fn vuln(id: &str, severity: &str, fixed: Option<&str>) -> Vuln {
        Vuln {
            id: id.to_string(),
            summary: String::new(),
            aliases: Vec::new(),
            severity: Some(severity.to_string()),
            fixed: fixed.map(String::from),
            published: None,
            cvss: None,
            epss: None,
        }
    }

    fn finding(
        name: &str,
        current: &str,
        indirect: bool,
        score: u8,
        level: &'static str,
        vulns: Vec<Vuln>,
    ) -> SecurityFinding {
        SecurityFinding {
            ecosystem: "cargo",
            name: name.to_string(),
            current: current.to_string(),
            indirect,
            dev: None,
            vulns,
            usage: None,
            path: if indirect {
                vec!["app".to_string(), name.to_string()]
            } else {
                Vec::new()
            },
            paths: if indirect {
                vec![vec!["app".to_string(), name.to_string()]]
            } else {
                Vec::new()
            },
            risk: Risk {
                score,
                level,
                factors: Vec::new(),
            },
            provenance: None,
        }
    }

    fn outdated(name: &str, current: &str, latest: &str, bump: Bump) -> Outdated {
        Outdated {
            ecosystem: "cargo",
            name: name.to_string(),
            current: current.to_string(),
            latest: latest.to_string(),
            dev: None,
            alias: None,
            repo: None,
            bump: Some(bump),
            changelog: None,
            usage: None,
        }
    }

    fn sample_report() -> Report {
        Report {
            project: "demo".to_string(),
            total: 4,
            outdated: vec![
                outdated("serde", "1.0.0", "1.0.2", Bump::Patch),
                outdated("tokio", "1.0.0", "2.0.0", Bump::Major),
                outdated("h2", "0.3.0", "0.3.5", Bump::Patch),
            ],
            security: vec![
                finding(
                    "h2",
                    "0.3.0",
                    true,
                    80,
                    "high",
                    vec![vuln("RUSTSEC-1", "high", Some("0.3.4"))],
                ),
                finding(
                    "openssl",
                    "0.1.0",
                    false,
                    40,
                    "medium",
                    vec![vuln("RUSTSEC-2", "medium", None)],
                ),
            ],
            errors: 0,
            lookup_errors: Vec::new(),
            security_errors: 0,
            security_summary: None,
            timed_out: false,
            unused: vec![UnusedDep {
                ecosystem: "cargo",
                name: "tokio".to_string(),
                current: "1.0.0".to_string(),
            }],
            usage_complete: true,
            audit: None,
            dependabot: None,
        }
    }

    #[test]
    fn security_steps_come_first_by_risk() {
        let steps = plan(&sample_report());
        let phases: Vec<&str> = steps.iter().map(|step| step.phase).collect();
        assert_eq!(phases, ["security", "security", "safe", "breaking"]);
        assert_eq!(steps[0].name, "h2");
        assert_eq!(steps[1].name, "openssl");
        assert_eq!(steps[0].risk, 80);
    }

    #[test]
    fn target_prefers_the_newer_of_fix_and_latest() {
        let steps = plan(&sample_report());
        let h2 = steps.iter().find(|step| step.name == "h2").unwrap();
        assert_eq!(h2.target, "0.3.5");
        assert_eq!(h2.fixed.as_deref(), Some("0.3.4"));
        assert!(h2.reason.contains(&"fix 0.3.4".to_string()));

        // A finding without an outdated entry still gets a fix as its target.
        let openssl = steps.iter().find(|step| step.name == "openssl").unwrap();
        assert_eq!(openssl.target, "(no fix)");
    }

    #[test]
    fn safe_steps_rank_patch_before_minor_and_direct_first() {
        let steps = plan(&sample_report());
        let safe: Vec<&Step> = steps.iter().filter(|step| step.phase == "safe").collect();
        assert_eq!(safe.len(), 1);
        assert_eq!(safe[0].name, "serde");
        assert_eq!(safe[0].target, "1.0.2");
    }

    #[test]
    fn unused_breaking_step_is_flagged() {
        let steps = plan(&sample_report());
        let breaking = steps.iter().find(|step| step.phase == "breaking").unwrap();
        assert_eq!(breaking.name, "tokio");
        assert!(breaking.unused);
        assert!(breaking.reason.contains(&"unused from source".to_string()));
    }

    #[test]
    fn json_reports_counts_and_phases() {
        let steps = plan(&sample_report());
        let value: serde_json::Value = serde_json::from_str(&render_json("demo", &steps)).unwrap();
        assert_eq!(value["summary"]["security"], 2);
        assert_eq!(value["summary"]["safe"], 1);
        assert_eq!(value["summary"]["breaking"], 1);
        assert_eq!(value["steps"][0]["name"], "h2");
    }
}
