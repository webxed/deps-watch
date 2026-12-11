//! Read `.github/dependabot.yml` and apply its update policy to a scan.
//!
//! Only a subset of Dependabot's schema affects a read-only scan: the
//! `package-ecosystem`, `directory`/`directories`, and `ignore`/`allow`
//! dependency rules. Everything else (schedule, reviewers, groups, …) is
//! ignored. A malformed or unsupported file produces warnings, never a failure,
//! so the flag can be enabled in CI without a lock-step on Dependabot syntax.

use std::path::{Path, PathBuf};
use yaml_rust2::Yaml;

/// Parsed policy from `.github/dependabot.yml`.
#[derive(Debug, Clone)]
pub struct Config {
    pub entries: Vec<Entry>,
    pub warnings: Vec<String>,
    /// Settings found in the file that do not change a read-only scan
    /// (`schedule`, `groups`, …). Reported instead of silently dropped.
    pub not_applicable: Vec<String>,
}

/// One `updates:` entry.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The `package-ecosystem`, kept verbatim (`npm`, `pip`, `gomod`, …).
    pub ecosystem: String,
    pub directories: Vec<String>,
    pub ignores: Vec<Rule>,
    pub allows: Vec<Rule>,
}

/// One `ignore:` or `allow:` rule.
#[derive(Debug, Clone)]
pub struct Rule {
    pub name: String,
    /// `version-update:semver-major` and friends; empty means every update type.
    pub update_types: Vec<String>,
    /// Exact versions to ignore; empty means every version.
    pub versions: Vec<String>,
}

/// What the policy actually did to this scan, for the report.
#[derive(Debug, Clone)]
pub struct Applied {
    pub directories: usize,
    pub ignore_rules: usize,
    /// Distinct rules that suppressed at least one update (a rule matched more
    /// than once counts once).
    pub applied_rules: usize,
    pub not_applicable: Vec<String>,
    pub ignored: Vec<Ignored>,
}

/// A rule that suppressed one update.
#[derive(Debug, Clone)]
pub struct Match {
    pub reason: String,
    /// `(entry, rule)` identity, `None` when suppression comes from an `allow`
    /// list rather than a single rule.
    pub rule: Option<(usize, usize)>,
}

#[derive(Debug, Clone)]
pub struct Ignored {
    pub ecosystem: String,
    pub package: String,
    pub reason: String,
}

/// `updates:` keys that cannot change a read-only scan. They are reported as
/// `not applicable` instead of being dropped without a word.
const NOT_APPLICABLE_KEYS: &[&str] = &[
    "schedule",
    "groups",
    "open-pull-requests-limit",
    "reviewers",
    "assignees",
    "labels",
    "milestone",
    "target-branch",
    "commit-message",
    "rebase-strategy",
    "versioning-strategy",
    "pull-request-branch-name",
    "insecure-external-code-execution",
    "vendor",
    "registries",
];

/// deps-watch ecosystem → Dependabot `package-ecosystem`.
fn dependabot_key(eco: &str) -> &str {
    match eco {
        "npm" => "npm",
        "cargo" => "cargo",
        "pypi" => "pip",
        "go" => "gomod",
        "composer" => "composer",
        "nuget" => "nuget",
        "ruby" => "bundler",
        "maven" => "maven",
        "pub" => "pub",
        other => other,
    }
}

fn get<'a>(node: &'a Yaml, key: &str) -> Option<&'a Yaml> {
    node.as_hash()?.get(&Yaml::String(key.to_string()))
}

fn as_str_list(node: &Yaml) -> Vec<String> {
    match node {
        Yaml::String(s) => vec![s.clone()],
        Yaml::Array(a) => a
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect(),
        _ => Vec::new(),
    }
}

fn parse_rule(node: &Yaml) -> Rule {
    Rule {
        name: get(node, "dependency-name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        update_types: get(node, "update-types")
            .map(as_str_list)
            .unwrap_or_default(),
        versions: get(node, "versions").map(as_str_list).unwrap_or_default(),
    }
}

impl Config {
    /// Read `.github/dependabot.yml` or `.github/dependabot.yaml` under `root`.
    /// Returns `None` when neither exists; parse problems become warnings.
    pub fn load(root: &Path) -> Option<Config> {
        let mut candidates = vec![root.join(".github/dependabot.yml")];
        candidates.push(root.join(".github/dependabot.yaml"));
        let path: PathBuf = candidates.into_iter().find(|p| p.is_file())?;
        let Ok(text) = std::fs::read_to_string(&path) else {
            return None;
        };
        let Ok(docs) = yaml_rust2::YamlLoader::load_from_str(&text) else {
            return Some(Config {
                entries: Vec::new(),
                warnings: vec![format!(
                    "dependabot.yml: could not parse {}",
                    path.display()
                )],
                not_applicable: Vec::new(),
            });
        };
        let Some(doc) = docs.first() else {
            return Some(Config {
                entries: Vec::new(),
                warnings: vec!["dependabot.yml: empty document".to_string()],
                not_applicable: Vec::new(),
            });
        };
        let mut warnings = Vec::new();
        let mut entries = Vec::new();
        let mut not_applicable: Vec<String> = Vec::new();
        let updates = get(doc, "updates")
            .and_then(|u| u.as_vec().cloned())
            .unwrap_or_default();
        for (idx, u) in updates.iter().enumerate() {
            let ecosystem = get(u, "package-ecosystem")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if ecosystem.is_empty() {
                warnings.push(format!(
                    "dependabot.yml: updates[{idx}] has no package-ecosystem"
                ));
                continue;
            }
            if let Some(map) = u.as_hash() {
                for key in NOT_APPLICABLE_KEYS {
                    if map.contains_key(&Yaml::String((*key).to_string()))
                        && !not_applicable.iter().any(|k| k == key)
                    {
                        not_applicable.push((*key).to_string());
                    }
                }
            }
            if get(u, "allow")
                .and_then(|v| v.as_vec())
                .is_some_and(|rules| rules.iter().any(|r| get(r, "dependency-type").is_some()))
                && !not_applicable.iter().any(|k| k == "allow.dependency-type")
            {
                not_applicable.push("allow.dependency-type".to_string());
            }
            let mut directories = get(u, "directories").map(as_str_list).unwrap_or_default();
            if directories.is_empty() {
                directories = get(u, "directory")
                    .map(as_str_list)
                    .unwrap_or_else(|| vec!["/".into()]);
            }
            if directories.is_empty() {
                directories.push("/".into());
            }
            let ignores = get(u, "ignore")
                .map(|v| v.as_vec().cloned().unwrap_or_default())
                .unwrap_or_default()
                .iter()
                .map(parse_rule)
                .collect();
            let allows = get(u, "allow")
                .map(|v| v.as_vec().cloned().unwrap_or_default())
                .unwrap_or_default()
                .iter()
                .map(parse_rule)
                .collect();
            entries.push(Entry {
                ecosystem,
                directories,
                ignores,
                allows,
            });
        }
        Some(Config {
            entries,
            warnings,
            not_applicable,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn directory_count(&self) -> usize {
        self.entries.iter().map(|e| e.directories.len()).sum()
    }

    pub fn rule_count(&self) -> usize {
        self.entries.iter().map(|e| e.ignores.len()).sum()
    }

    /// Keep a dependency only when its file sits in one of the configured
    /// directories for its ecosystem. Ecosystems absent from the config are not
    /// filtered (Dependabot does not manage them, so their manifests stay).
    /// Every entry for the ecosystem counts, so several `updates:` blocks for
    /// one ecosystem each contribute their directories.
    pub fn keep_dep(&self, ecosystem: &str, root: &Path, file: &str) -> bool {
        let key = dependabot_key(ecosystem);
        let mut entries = self
            .entries
            .iter()
            .filter(|e| e.ecosystem == key)
            .peekable();
        if entries.peek().is_none() {
            return true;
        }
        let dep_dir = relative_dir(root, file);
        entries.any(|e| e.directories.iter().any(|d| dir_matches(d, &dep_dir)))
    }

    /// Reason to suppress this update, or `None` when it is actionable.
    ///
    /// Only entries whose directories contain `file` apply: a policy for
    /// `/app` must not decide the fate of a root manifest. `candidate` is the
    /// available version, which `ignore.versions` matches against; `bump` is
    /// the classify result, which `ignore.update-types` matches against. When an
    /// entry declares `allow`, only matching updates stay actionable.
    pub fn ignore_reason(
        &self,
        ecosystem: &str,
        root: &Path,
        file: &str,
        name: &str,
        bump: Option<&str>,
        candidate: &str,
    ) -> Option<Match> {
        let key = dependabot_key(ecosystem);
        let dep_dir = relative_dir(root, file);
        let mut has_allow = false;
        let mut allowed = false;
        for (entry_idx, entry) in self.entries.iter().enumerate() {
            if entry.ecosystem != key || !entry.directories.iter().any(|d| dir_matches(d, &dep_dir))
            {
                continue;
            }
            if !entry.allows.is_empty() {
                has_allow = true;
                if entry
                    .allows
                    .iter()
                    .any(|r| rule_matches(r, name, bump, candidate))
                {
                    allowed = true;
                }
            }
            if let Some(rule_idx) = entry
                .ignores
                .iter()
                .position(|r| rule_matches(r, name, bump, candidate))
            {
                let matched = &entry.ignores[rule_idx];
                let rule_name = if matched.name.is_empty() {
                    name
                } else {
                    &matched.name
                };
                return Some(Match {
                    reason: format!("ignored by dependabot.yml (dependency-name {rule_name})"),
                    rule: Some((entry_idx, rule_idx)),
                });
            }
        }
        if has_allow && !allowed {
            return Some(Match {
                reason: "not in dependabot.yml allow list".to_string(),
                rule: None,
            });
        }
        None
    }
}

fn rule_matches(rule: &Rule, name: &str, bump: Option<&str>, candidate: &str) -> bool {
    if !rule.name.is_empty() && !glob_matches(&rule.name, name) {
        return false;
    }
    if !rule.versions.is_empty() && !rule.versions.iter().any(|v| version_matches(v, candidate)) {
        return false;
    }
    if !rule.update_types.is_empty() {
        let Some(bump) = bump else { return false };
        let wanted = format!("version-update:semver-{bump}");
        if !rule.update_types.iter().any(|t| t == &wanted) {
            return false;
        }
    }
    true
}

/// Dependabot matches `dependency-name` case-insensitively and allows `*`
/// wildcards, including a scoped prefix such as `@scope/*`.
fn glob_matches(pattern: &str, name: &str) -> bool {
    let pattern = pattern.trim().to_ascii_lowercase();
    let name = name.to_ascii_lowercase();
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == name;
    }
    let mut pos = 0;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 {
            if !name.starts_with(part) {
                return false;
            }
            pos = part.len();
        } else if i == parts.len() - 1 {
            if !name[pos.min(name.len())..].ends_with(part) {
                return false;
            }
        } else {
            match name[pos.min(name.len())..].find(part) {
                Some(at) => pos += at + part.len(),
                None => return false,
            }
        }
    }
    true
}

/// `versions` holds specific versions, but operators are cheap to honour and
/// appear in the wild: exact equality, `*`, and a SemVer requirement (`^`, `~`,
/// `>=`, …). A bare version is compared exactly, not as an implicit caret — a
/// policy that ignores `99.0.0` must not ignore `99.1.0`.
fn version_matches(spec: &str, candidate: &str) -> bool {
    let spec = spec.trim();
    let candidate = candidate.trim().trim_start_matches('v');
    if spec == "*" || spec.eq_ignore_ascii_case("x") {
        return true;
    }
    if spec.trim_start_matches('v').eq_ignore_ascii_case(candidate) {
        return true;
    }
    let operator = spec.starts_with('^')
        || spec.starts_with('~')
        || spec.starts_with('>')
        || spec.starts_with('<')
        || spec.starts_with('=');
    if !operator {
        return false;
    }
    match (
        semver::VersionReq::parse(spec),
        semver::Version::parse(candidate),
    ) {
        (Ok(req), Ok(version)) => req.matches(&version),
        _ => false,
    }
}

/// Directory of `file` relative to `root`, normalised to `/`-prefixed form.
fn relative_dir(root: &Path, file: &str) -> String {
    let path = Path::new(file);
    let rel = path.strip_prefix(root).unwrap_or(path);
    let parent = rel.parent().unwrap_or(Path::new(""));
    let mut s = parent.to_string_lossy().replace('\\', "/");
    s = s.trim_matches('/').to_string();
    if s.is_empty() {
        "/".to_string()
    } else {
        format!("/{s}")
    }
}

fn normalize_dir(dir: &str) -> String {
    let t = dir.trim().trim_matches('/');
    if t.is_empty() {
        "/".to_string()
    } else {
        format!("/{t}")
    }
}

fn dir_matches(config: &str, dep: &str) -> bool {
    let cfg = normalize_dir(config);
    if cfg == dep {
        return true;
    }
    // `directories:` may use a trailing `*` glob (e.g. `/packages/*`).
    if let Some(prefix) = cfg.strip_suffix('*') {
        let prefix = prefix.trim_end_matches('/');
        return dep == prefix || dep.starts_with(&format!("{prefix}/"));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config {
            entries: vec![Entry {
                ecosystem: "npm".to_string(),
                directories: vec!["/".to_string()],
                ignores: vec![Rule {
                    name: "foo".to_string(),
                    update_types: vec!["version-update:semver-major".to_string()],
                    versions: Vec::new(),
                }],
                allows: Vec::new(),
            }],
            warnings: Vec::new(),
            not_applicable: Vec::new(),
        }
    }

    fn file() -> (&'static Path, &'static str) {
        (Path::new("root"), "root/package.json")
    }

    #[test]
    fn ignore_matches_name_and_bump() {
        let c = cfg();
        let (root, file) = file();
        assert!(
            c.ignore_reason("npm", root, file, "foo", Some("major"), "2.0.0")
                .is_some()
        );
        assert!(
            c.ignore_reason("npm", root, file, "foo", Some("minor"), "1.5.0")
                .is_none()
        );
        assert!(
            c.ignore_reason("npm", root, file, "bar", Some("major"), "2.0.0")
                .is_none()
        );
        assert!(
            c.ignore_reason("cargo", root, file, "foo", Some("major"), "2.0.0")
                .is_none()
        );
    }

    #[test]
    fn ignore_versions_match_exactly_not_as_a_caret() {
        let mut c = cfg();
        c.entries[0].ignores[0] = Rule {
            name: "foo".to_string(),
            update_types: Vec::new(),
            versions: vec!["99.0.0".to_string()],
        };
        let (root, file) = file();
        assert!(
            c.ignore_reason("npm", root, file, "foo", Some("major"), "99.0.0")
                .is_some()
        );
        assert!(
            c.ignore_reason("npm", root, file, "foo", Some("major"), "99.1.0")
                .is_none()
        );
    }

    #[test]
    fn allow_list_limits_actionable_updates() {
        let mut c = cfg();
        c.entries[0].ignores.clear();
        c.entries[0].allows = vec![Rule {
            name: "react".to_string(),
            update_types: Vec::new(),
            versions: Vec::new(),
        }];
        let (root, file) = file();
        assert!(
            c.ignore_reason("npm", root, file, "react", Some("major"), "19.0.0")
                .is_none()
        );
        let blocked = c
            .ignore_reason("npm", root, file, "lodash", Some("major"), "5.0.0")
            .expect("not allowed");
        assert!(blocked.reason.contains("allow"), "{}", blocked.reason);
    }

    #[test]
    fn rules_apply_only_to_their_directory() {
        let mut c = cfg();
        c.entries[0].directories = vec!["/app".to_string()];
        let root = Path::new("root");
        assert!(
            c.ignore_reason(
                "npm",
                root,
                "root/app/package.json",
                "foo",
                Some("major"),
                "2.0.0"
            )
            .is_some()
        );
        assert!(
            c.ignore_reason(
                "npm",
                root,
                "root/package.json",
                "foo",
                Some("major"),
                "2.0.0"
            )
            .is_none()
        );
    }

    #[test]
    fn wildcard_and_scoped_name_matching() {
        assert!(glob_matches("*", "lodash"));
        assert!(glob_matches("@scope/*", "@scope/pkg"));
        assert!(glob_matches("react*", "react-dom"));
        assert!(glob_matches("Lodash", "lodash"));
        assert!(!glob_matches("react", "react-dom"));
    }

    #[test]
    fn version_specs() {
        assert!(version_matches("1.2.3", "1.2.3"));
        assert!(!version_matches("1.2.3", "1.2.4"));
        assert!(version_matches("^1.2.3", "1.9.0"));
        assert!(!version_matches("^1.2.3", "2.0.0"));
        assert!(version_matches("~1.2.3", "1.2.9"));
        assert!(version_matches(">=1.2.0", "1.3.0"));
        assert!(version_matches("*", "9.9.9"));
    }

    #[test]
    fn directory_glob_and_root() {
        assert!(dir_matches("/", "/"));
        assert!(dir_matches("/packages/*", "/packages/a"));
        assert!(dir_matches("/packages/*", "/packages"));
        assert!(!dir_matches("/a", "/b"));
    }
}
