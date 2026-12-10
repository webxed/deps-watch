/// A direct dependency found in a project manifest.
#[derive(Debug, Clone)]
pub struct Dep {
    pub ecosystem: &'static str,
    pub name: String,
    pub current: String,
    pub file: String,
    pub indirect: bool,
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
}

/// A security advisory affecting a dependency version.
#[derive(Debug, Clone)]
pub struct Vuln {
    pub id: String,
    pub summary: String,
    pub aliases: Vec<String>,
    pub severity: Option<String>,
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
    pub vulns: Vec<Vuln>,
    /// Source references for a direct dependency (`--usage`). `None` for a
    /// transitive dep (not named in source) or when usage was not requested.
    pub usage: Option<crate::usage::Usage>,
    /// Best-effort dependency chain from a direct dep to this transitive one
    /// (`["reqwest", "h2"]`). Empty for direct deps or ecosystems without a
    /// usable lockfile graph.
    pub path: Vec<String>,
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
}
