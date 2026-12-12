/// A direct dependency found in a project manifest.
#[derive(Debug, Clone)]
pub struct Dep {
    pub ecosystem: &'static str,
    pub name: String,
    pub current: String,
    pub file: String,
    pub indirect: bool,
    /// Alias name when the dependency is declared as `npm:<real>@<range>` in
    /// package.json (the local key). `name` then holds the real package.
    pub alias: Option<String>,
    /// `Some(true)` when the manifest or lockfile marks the dependency as
    /// development-only, `Some(false)` when it is a production dependency, and
    /// `None` when the ecosystem gives no reliable signal (for example a bare
    /// `requirements.txt`). `None` is honest, not a guess.
    pub dev: Option<bool>,
}

/// Combine two role signals for the same package.
///
/// A confirmed production path wins: if either side says production, the
/// package is production. Development survives only when every known signal
/// says development; any mix with an unknown stays unknown, so a filter never
/// drops a package on incomplete evidence.
pub fn merge_dev(a: Option<bool>, b: Option<bool>) -> Option<bool> {
    match (a, b) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

/// Package URL (purl) for a dependency, the stable cross-tool identity used by
/// CycloneDX, SARIF and OSV.
///
/// Maven names carry `group:artifact`; npm scoped names carry `@scope/name`, and
/// the `@` of the namespace is percent-encoded as the purl spec requires. PyPI
/// names are normalised the way the index does it (lowercase, `[-_.]+` → `-`).
/// A Maven name without a group cannot form a valid Maven purl and falls back to
/// `generic` instead of lying about its type.
pub fn purl(ecosystem: &str, name: &str, version: &str) -> String {
    let (kind, path) = match ecosystem {
        "cargo" => ("cargo", name.to_string()),
        "npm" => (
            "npm",
            if name.starts_with('@') {
                name.replacen('@', "%40", 1)
            } else {
                name.to_string()
            },
        ),
        "pypi" => ("pypi", normalize_pypi(name)),
        "go" => ("golang", name.to_string()),
        "composer" => ("composer", name.to_string()),
        "nuget" => ("nuget", name.to_string()),
        "ruby" => ("gem", name.to_string()),
        "maven" => match name.split_once(':') {
            Some((group, artifact)) => ("maven", format!("{group}/{artifact}")),
            None => ("generic", name.to_string()),
        },
        "pub" => ("pub", name.to_string()),
        _ => ("generic", name.to_string()),
    };
    format!("pkg:{kind}/{path}@{version}")
}

/// PEP 503 name normalisation: lowercase and collapse `-`, `_`, `.` runs to one
/// `-`.
fn normalize_pypi(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut pending_dash = false;
    for c in name.chars() {
        if matches!(c, '-' | '_' | '.') {
            pending_dash = !out.is_empty();
            continue;
        }
        if pending_dash {
            out.push('-');
            pending_dash = false;
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// SemVer bump classification of an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bump {
    Major,
    Minor,
    Patch,
}

impl Bump {
    pub fn as_str(self) -> &'static str {
        match self {
            Bump::Major => "major",
            Bump::Minor => "minor",
            Bump::Patch => "patch",
        }
    }
}

/// A dependency that has a newer version available.
#[derive(Debug, Clone)]
pub struct Outdated {
    pub ecosystem: &'static str,
    pub name: String,
    pub current: String,
    pub latest: String,
    pub repo: Option<String>,
    pub bump: Option<Bump>,
    pub changelog: Option<String>,
    /// Source references (`--usage`). `None` = not requested or not checkable
    /// for this ecosystem (an empty `Usage` means "checked, never referenced").
    pub usage: Option<crate::usage::Usage>,
    /// Production/development role of the dependency (`None` = unknown).
    pub dev: Option<bool>,
    /// Local alias name for an npm `npm:<real>@<range>` dependency.
    pub alias: Option<String>,
}

/// EPSS (Exploit Prediction Scoring System) estimate for one CVE, from the
/// FIRST.org API: the probability that the CVE is exploited in the next 30 days
/// and its percentile among all scored CVEs.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Epss {
    /// Probability 0–1.
    pub score: f64,
    /// Percentile 0–1.
    pub percentile: f64,
}

/// A security advisory affecting a dependency version.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Vuln {
    pub id: String,
    pub summary: String,
    pub aliases: Vec<String>,
    pub severity: Option<String>,
    /// First fixed version named by the advisory (`affected.ranges.events.fixed`).
    /// `None` when the feed lists no fix.
    pub fixed: Option<String>,
    /// Publication time of the advisory (OSV `published`, else `modified`).
    /// Kept as the raw timestamp; the risk assessor turns it into an age.
    pub published: Option<String>,
    /// CVSS v3.1 base score computed from the advisory's vector, when the feed
    /// supplies one. `None` for v2/v4-only or unscored advisories.
    #[serde(default)]
    pub cvss: Option<f64>,
    /// EPSS estimate, when `--epss` is on and the advisory has a CVE the
    /// FIRST.org API knows. `None` otherwise.
    #[serde(default)]
    pub epss: Option<Epss>,
}

/// Explainable risk assessment for one security finding.
///
/// The score is the sum of the named factors, so a high score is never
/// mysterious: `factors` lists every contribution that was counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Risk {
    /// 0–100.
    pub score: u8,
    /// `critical`, `high`, `medium` or `low`.
    pub level: &'static str,
    /// Human-readable contributions, e.g. `"critical severity (+40)"`.
    pub factors: Vec<String>,
}

impl Default for Risk {
    fn default() -> Self {
        Risk {
            score: 0,
            level: "low",
            factors: Vec::new(),
        }
    }
}

/// Where a package came from and how to verify it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Provenance {
    /// Lockfile source: `crates.io`, a registry URL, a git URL, or `local`.
    pub source: Option<String>,
    /// Lockfile checksum/integrity, when the ecosystem records one.
    pub checksum: Option<String>,
    /// Compared with a baseline: `Some(true)` when the source differs,
    /// `Some(false)` when it matches, `None` when not comparable (no baseline
    /// entry, different version, or no source recorded).
    pub changed: Option<bool>,
}

/// A direct dependency that is declared but never referenced in the source.
#[derive(Debug, Clone)]
pub struct UnusedDep {
    pub ecosystem: &'static str,
    pub name: String,
    pub current: String,
}

/// A dependency whose current version has known advisories.
#[derive(Debug, Clone)]
pub struct SecurityFinding {
    pub ecosystem: &'static str,
    pub name: String,
    pub current: String,
    pub indirect: bool,
    /// Production/development role (`None` = the ecosystem cannot tell).
    pub dev: Option<bool>,
    pub vulns: Vec<Vuln>,
    /// Source references for a direct dependency (`--usage`). `None` for a
    /// transitive dep (not named in source) or when usage was not requested.
    pub usage: Option<crate::usage::Usage>,
    /// Best-effort dependency chain from a direct dep to this transitive one
    /// (`["reqwest", "h2"]`). Empty for direct deps or ecosystems without a
    /// usable lockfile graph. Always the first entry of [`Self::paths`].
    pub path: Vec<String>,
    /// Every shortest dependency chain reaching this package, primary first.
    /// Empty for direct deps or ecosystems without a usable lockfile graph.
    pub paths: Vec<Vec<String>>,
    /// Explainable risk score derived from severity, direct/transitive exposure,
    /// usage, fix availability, advisory age and production reachability.
    pub risk: Risk,
    /// Package origin and checksum, where the ecosystem records them
    /// (currently Cargo lockfiles).
    pub provenance: Option<Provenance>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bump_strings() {
        assert_eq!(Bump::Major.as_str(), "major");
        assert_eq!(Bump::Minor.as_str(), "minor");
        assert_eq!(Bump::Patch.as_str(), "patch");
    }

    #[test]
    fn merge_dev_truth_table() {
        assert_eq!(merge_dev(Some(false), Some(true)), Some(false));
        assert_eq!(merge_dev(Some(true), Some(false)), Some(false));
        assert_eq!(merge_dev(Some(true), Some(true)), Some(true));
        assert_eq!(merge_dev(Some(true), None), None);
        assert_eq!(merge_dev(None, None), None);
    }

    #[test]
    fn purl_shapes() {
        assert_eq!(purl("cargo", "serde", "1.0.0"), "pkg:cargo/serde@1.0.0");
        assert_eq!(purl("npm", "lodash", "4.17.20"), "pkg:npm/lodash@4.17.20");
        assert_eq!(
            purl("npm", "@babel/traverse", "7.12.0"),
            "pkg:npm/%40babel/traverse@7.12.0"
        );
        assert_eq!(
            purl("maven", "org.yaml:snakeyaml", "2.0"),
            "pkg:maven/org.yaml/snakeyaml@2.0"
        );
        assert_eq!(
            purl("go", "github.com/x/y", "1.2.3"),
            "pkg:golang/github.com/x/y@1.2.3"
        );
        assert_eq!(purl("unknown", "x", "1"), "pkg:generic/x@1");
        assert_eq!(
            purl("pypi", "Django", "4.0"),
            "pkg:pypi/django@4.0",
            "PyPI names are normalised"
        );
        assert_eq!(
            purl("pypi", "zope.interface", "5.0"),
            "pkg:pypi/zope-interface@5.0"
        );
        assert_eq!(
            purl("maven", "snakeyaml", "2.0"),
            "pkg:generic/snakeyaml@2.0",
            "a Maven package without a group is not a valid maven purl"
        );
    }
}
