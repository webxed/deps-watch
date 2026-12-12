//! Project config: `.deps-watch.toml`.
//!
//! ```toml
//! waivers = "security-waivers.toml"
//! format = "sarif"
//! max_age_days = 30
//! adaptive_aging = false
//! max_major = 10
//! deny_license = "GPL-3.0, AGPL-3.0"
//! allow_license = "permissive, Apache-2.0"
//! fail_on_severity = "high"
//! fail_on_new = false
//! fail_on_audit = false
//! fail_on_unknown = false
//! min_cvss = 7.0
//! policy = "deps-watch.policy.toml"
//! host_gap_ms = 50
//! no_discover_mirrors = false
//! no_proxy = "nexus.corp,10.0.0.0/8,.local"
//! resolve = ["nexus.corp:443:10.0.0.5"]
//! dns_servers = ["10.0.0.53", "[fd00::53]:5353"]
//! dns_search = ["corp.local"]
//! dns_tls = false
//! hosts_file = "C:/etc/hosts"
//!
//! [ecosystem_max_major]
//! cargo = 2
//! npm = 5
//! ```
//!
//! CLI flags always win over config values.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    pub waivers: Option<String>,
    pub format: Option<String>,
    pub max_age_days: Option<u64>,
    pub adaptive_aging: Option<bool>,
    /// Max pending major updates allowed before the policy gate fires.
    pub max_major: Option<usize>,
    /// Per-ecosystem major budget, overriding `max_major` for those ecosystems.
    pub ecosystem_max_major: std::collections::BTreeMap<String, usize>,
    /// Comma-separated SPDX identifiers to deny in `--audit`.
    pub deny_license: Option<String>,
    /// Comma-separated SPDX ids/groups to allow in `--audit` (deny still wins).
    pub allow_license: Option<String>,
    /// Policy gate: fail when a finding is at/above this severity.
    pub fail_on_severity: Option<String>,
    /// Policy gate: fail when the baseline delta has new findings.
    pub fail_on_new: Option<bool>,
    /// Policy gate: fail when `--audit` reports any finding.
    pub fail_on_audit: Option<bool>,
    /// Policy gate: fail when a security check is unknown or skipped.
    pub fail_on_unknown: Option<bool>,
    /// Per-severity SLA thresholds, e.g. `critical=7,high=30,moderate=90`.
    pub sla: Option<String>,
    /// Policy gate: fail when a finding is past its severity SLA.
    pub fail_on_sla: Option<bool>,
    /// Policy gate: fail when a finding's CVSS v3.1 base score is at/above this.
    pub min_cvss: Option<f64>,
    /// Attach EPSS scores to advisories (FIRST.org).
    pub epss: Option<bool>,
    /// Report open-finding trends from the stored history (`--trend`).
    pub trend: Option<bool>,
    /// Policy gate: fail when a finding's EPSS probability is at/above this.
    pub min_epss: Option<f64>,
    /// Path to a policy matrix file (INFO/WARN/FAIL rules).
    pub policy: Option<String>,
    pub host_gap_ms: Option<u64>,
    pub no_discover_mirrors: Option<bool>,
    /// Hosts that must stay off the egress proxy (comma/space separated).
    pub no_proxy: Option<String>,
    /// Static `host:port -> ip` overrides, like `curl --resolve`.
    pub resolve: Vec<String>,
    /// Custom DNS servers for direct connects (`IP[:port]`).
    pub dns_servers: Vec<String>,
    /// Search domains appended to short names on the direct path.
    pub dns_search: Vec<String>,
    /// Query the custom DNS servers over DNS-over-TLS.
    pub dns_tls: bool,
    /// Custom hosts file for direct connects (`None` = OS default).
    pub hosts_file: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    waivers: Option<String>,
    format: Option<String>,
    max_age_days: Option<u64>,
    adaptive_aging: Option<bool>,
    max_major: Option<usize>,
    #[serde(default)]
    ecosystem_max_major: std::collections::BTreeMap<String, usize>,
    deny_license: Option<String>,
    allow_license: Option<String>,
    fail_on_severity: Option<String>,
    fail_on_new: Option<bool>,
    fail_on_audit: Option<bool>,
    fail_on_unknown: Option<bool>,
    sla: Option<String>,
    fail_on_sla: Option<bool>,
    min_cvss: Option<f64>,
    epss: Option<bool>,
    trend: Option<bool>,
    min_epss: Option<f64>,
    policy: Option<String>,
    host_gap_ms: Option<u64>,
    no_discover_mirrors: Option<bool>,
    no_proxy: Option<String>,
    #[serde(default)]
    resolve: Vec<String>,
    #[serde(default)]
    dns_servers: Vec<String>,
    #[serde(default)]
    dns_search: Vec<String>,
    #[serde(default)]
    dns_tls: bool,
    hosts_file: Option<String>,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let raw: Raw = toml::from_str(text).map_err(|e| format!("config toml: {e}"))?;
        Ok(Config {
            waivers: raw.waivers,
            format: raw.format,
            max_age_days: raw.max_age_days,
            adaptive_aging: raw.adaptive_aging,
            max_major: raw.max_major,
            ecosystem_max_major: raw.ecosystem_max_major,
            deny_license: raw.deny_license,
            allow_license: raw.allow_license,
            fail_on_severity: raw.fail_on_severity,
            fail_on_new: raw.fail_on_new,
            fail_on_audit: raw.fail_on_audit,
            fail_on_unknown: raw.fail_on_unknown,
            sla: raw.sla,
            fail_on_sla: raw.fail_on_sla,
            min_cvss: raw.min_cvss,
            epss: raw.epss,
            trend: raw.trend,
            min_epss: raw.min_epss,
            policy: raw.policy,
            host_gap_ms: raw.host_gap_ms,
            no_discover_mirrors: raw.no_discover_mirrors,
            no_proxy: raw.no_proxy,
            resolve: raw.resolve,
            dns_servers: raw.dns_servers,
            dns_search: raw.dns_search,
            dns_tls: raw.dns_tls,
            hosts_file: raw.hosts_file,
        })
    }
}

/// `<project>/.deps-watch.toml`, when present.
pub fn discover(project: &Path) -> Option<PathBuf> {
    let in_project = project.join(".deps-watch.toml");
    if in_project.is_file() {
        return Some(in_project);
    }
    let in_cwd = std::env::current_dir().ok()?.join(".deps-watch.toml");
    in_cwd.is_file().then_some(in_cwd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_fields() {
        let cfg = Config::parse(
           "waivers = \"w.toml\"\nformat = \"sarif\"\nmax_age_days = 30\nadaptive_aging = true\nmax_major = 10\ndeny_license = \"GPL-3.0\"\nallow_license = \"permissive\"\nfail_on_severity = \"high\"\nfail_on_new = true\nfail_on_audit = false\nfail_on_unknown = true\nsla = \"critical=1,high=10\"\nfail_on_sla = true\nmin_cvss = 7.0\npolicy = \"p.toml\"\nhost_gap_ms = 50\nno_discover_mirrors = true\nno_proxy = \"nexus.corp,10.0.0.0/8\"\nresolve = [\"nexus.corp:443:10.0.0.5\"]\n[ecosystem_max_major]\ncargo = 2\nnpm = 5\n",
        )
        .unwrap();
        assert_eq!(cfg.waivers.as_deref(), Some("w.toml"));
        assert_eq!(cfg.format.as_deref(), Some("sarif"));
        assert_eq!(cfg.max_age_days, Some(30));
        assert_eq!(cfg.adaptive_aging, Some(true));
        assert_eq!(cfg.max_major, Some(10));
        assert_eq!(cfg.ecosystem_max_major.get("cargo"), Some(&2));
        assert_eq!(cfg.ecosystem_max_major.get("npm"), Some(&5));
        assert_eq!(cfg.deny_license.as_deref(), Some("GPL-3.0"));
        assert_eq!(cfg.allow_license.as_deref(), Some("permissive"));
        assert_eq!(cfg.fail_on_severity.as_deref(), Some("high"));
        assert_eq!(cfg.fail_on_new, Some(true));
        assert_eq!(cfg.fail_on_audit, Some(false));
        assert_eq!(cfg.fail_on_unknown, Some(true));
        assert_eq!(cfg.sla.as_deref(), Some("critical=1,high=10"));
        assert_eq!(cfg.fail_on_sla, Some(true));
        assert_eq!(cfg.min_cvss, Some(7.0));
        assert_eq!(cfg.policy.as_deref(), Some("p.toml"));
        assert_eq!(cfg.host_gap_ms, Some(50));
        assert_eq!(cfg.no_discover_mirrors, Some(true));
        assert_eq!(cfg.no_proxy.as_deref(), Some("nexus.corp,10.0.0.0/8"));
        assert_eq!(cfg.resolve, vec!["nexus.corp:443:10.0.0.5"]);
    }

    #[test]
    fn parses_dns_settings() {
        let cfg = Config::parse(
            "dns_servers = [\"10.0.0.53\", \"[fd00::53]:5353\"]\ndns_search = [\"corp.local\"]\ndns_tls = true\nhosts_file = \"C:/etc/hosts\"\n",
        )
        .unwrap();
        assert_eq!(cfg.dns_servers, vec!["10.0.0.53", "[fd00::53]:5353"]);
        assert_eq!(cfg.dns_search, vec!["corp.local"]);
        assert!(cfg.dns_tls);
        assert_eq!(cfg.hosts_file.as_deref(), Some("C:/etc/hosts"));
        let empty = Config::parse("").unwrap();
        assert!(empty.dns_servers.is_empty());
        assert!(!empty.dns_tls);
        assert_eq!(empty.hosts_file, None);
    }

    #[test]
    fn empty_config_is_valid() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(Config::parse("nope = 1\n").is_err());
    }
}
