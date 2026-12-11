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
    pub applied_rules: usize,
    pub ignored: Vec<Ignored>,
}

#[derive(Debug, Clone)]
pub struct Ignored {
    pub ecosystem: String,
    pub package: String,
    pub reason: String,
}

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
            });
        };
        let Some(doc) = docs.first() else {
            return Some(Config {
                entries: Vec::new(),
                warnings: vec!["dependabot.yml: empty document".to_string()],
            });
        };
        let mut warnings = Vec::new();
        let mut entries = Vec::new();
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
        Some(Config { entries, warnings })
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
    pub fn keep_dep(&self, ecosystem: &str, root: &Path, file: &str) -> bool {
        let key = dependabot_key(ecosystem);
        let entry = match self.entries.iter().find(|e| e.ecosystem == key) {
            Some(e) => e,
            None => return true,
        };
        let dep_dir = relative_dir(root, file);
        entry.directories.iter().any(|d| dir_matches(d, &dep_dir))
    }

    /// Reason to suppress this update, or `None` when it is actionable.
    pub fn ignore_reason(&self, ecosystem: &str, name: &str, bump: Option<&str>) -> Option<String> {
        let key = dependabot_key(ecosystem);
        let entry = self
            .entries
            .iter()
            .find(|e| e.ecosystem == key && !e.directories.is_empty())?;
        for rule in &entry.ignores {
            if rule_matches(rule, name, bump) {
                return Some(format!(
                    "ignored by dependabot.yml (dependency-name {name})"
                ));
            }
        }
        None
    }
}

fn rule_matches(rule: &Rule, name: &str, bump: Option<&str>) -> bool {
    if !rule.name.is_empty() && rule.name != name {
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
        }
    }

    #[test]
    fn ignore_matches_name_and_bump() {
        let c = cfg();
        assert!(c.ignore_reason("npm", "foo", Some("major")).is_some());
        assert!(c.ignore_reason("npm", "foo", Some("minor")).is_none());
        assert!(c.ignore_reason("npm", "bar", Some("major")).is_none());
        assert!(c.ignore_reason("cargo", "foo", Some("major")).is_none());
    }

    #[test]
    fn directory_glob_and_root() {
        assert!(dir_matches("/", "/"));
        assert!(dir_matches("/packages/*", "/packages/a"));
        assert!(dir_matches("/packages/*", "/packages"));
        assert!(!dir_matches("/a", "/b"));
    }
}
