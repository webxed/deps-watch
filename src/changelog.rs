//! Best-effort changelog fetch from a dependency's GitHub repository.

use crate::http::https_get;

/// Fetch a changelog snippet for `repo` (GitHub only). Returns `None` if the
/// repository is not on GitHub or has no recognisable changelog file.
pub fn fetch(repo: &str) -> Option<String> {
    let (owner, name) = github_owner_repo(repo)?;
    for file in ["CHANGELOG.md", "CHANGES.md", "RELEASES.md", "CHANGELOG"] {
        if let Ok(text) = https_get(
            "raw.githubusercontent.com",
            &format!("/{owner}/{name}/HEAD/{file}"),
        ) {
            let trimmed: String = text.chars().take(6000).collect();
            return Some(trimmed);
        }
    }
    None
}

fn github_owner_repo(url: &str) -> Option<(String, String)> {
    let idx = url.find("github.com")?;
    let rest = &url[idx + "github.com".len()..];
    let rest = rest.trim_start_matches(['/', ':']);
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let name = parts.next()?.trim_end_matches(".git");
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    Some((owner.to_string(), name.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_repo_parsed() {
        assert_eq!(
            github_owner_repo("https://github.com/rust-lang/rust.git"),
            Some(("rust-lang".to_string(), "rust".to_string()))
        );
        assert_eq!(
            github_owner_repo("git@github.com:foo/bar"),
            Some(("foo".to_string(), "bar".to_string()))
        );
        assert_eq!(github_owner_repo("https://gitlab.com/foo/bar"), None);
        assert_eq!(github_owner_repo("https://github.com/"), None);
    }
}
