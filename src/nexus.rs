//! Discover repository mirrors from a Sonatype Nexus instance.

use crate::http::get_url;
use serde_json::Value;
use std::collections::HashMap;

/// A repository discovered on Nexus.
#[derive(Debug, Clone)]
pub struct Repo {
    pub name: String,
    pub format: String,
    pub kind: String,
    pub url: String,
}

/// Query `<base>/service/rest/v1/repositories`.
pub fn discover(base: &str) -> Result<Vec<Repo>, String> {
    let base = base.trim_end_matches('/');
    let body = get_url(&format!("{base}/service/rest/v1/repositories"))?;
    let list = serde_json::from_str::<Value>(&body).map_err(|e| format!("nexus: json: {e}"))?;
    let arr = list
        .as_array()
        .ok_or("nexus: repositories is not an array")?;
    let mut repos = Vec::new();
    for r in arr {
        let (Some(name), Some(format), Some(kind), Some(url)) = (
            r.get("name").and_then(|x| x.as_str()),
            r.get("format").and_then(|x| x.as_str()),
            r.get("type").and_then(|x| x.as_str()),
            r.get("url").and_then(|x| x.as_str()),
        ) else {
            continue;
        };
        repos.push(Repo {
            name: name.to_string(),
            format: format.to_string(),
            kind: kind.to_string(),
            url: url.to_string(),
        });
    }
    Ok(repos)
}

fn format_to_ecosystem(format: &str) -> Option<&'static str> {
    match format {
        "npm" => Some("npm"),
        "pypi" => Some("pypi"),
        "nuget" => Some("nuget"),
        "rubygems" => Some("ruby"),
        "cargo" => Some("cargo"),
        "go" => Some("go"),
        "maven2" => Some("maven"),
        _ => None,
    }
}

/// Build `ecosystem -> mirror base URL`, preferring proxy over group repositories.
pub fn mirrors(repos: &[Repo]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for r in repos {
        if r.kind == "proxy" {
            if let Some(eco) = format_to_ecosystem(&r.format) {
                map.insert(eco.to_string(), r.url.clone());
            }
        }
    }
    for r in repos {
        if r.kind == "group" {
            if let Some(eco) = format_to_ecosystem(&r.format) {
                map.entry(eco.to_string()).or_insert_with(|| r.url.clone());
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_mapping() {
        assert_eq!(format_to_ecosystem("npm"), Some("npm"));
        assert_eq!(format_to_ecosystem("pypi"), Some("pypi"));
        assert_eq!(format_to_ecosystem("maven2"), Some("maven"));
        assert_eq!(format_to_ecosystem("rubygems"), Some("ruby"));
        assert_eq!(format_to_ecosystem("raw"), None);
    }

    #[test]
    fn mirrors_prefer_proxy_over_group() {
        let repos = vec![
            Repo {
                name: "npm-group".to_string(),
                format: "npm".to_string(),
                kind: "group".to_string(),
                url: "https://nexus/repository/npm-group/".to_string(),
            },
            Repo {
                name: "npm-proxy".to_string(),
                format: "npm".to_string(),
                kind: "proxy".to_string(),
                url: "https://nexus/repository/npm-proxy/".to_string(),
            },
            Repo {
                name: "other".to_string(),
                format: "raw".to_string(),
                kind: "proxy".to_string(),
                url: "https://nexus/repository/raw/".to_string(),
            },
        ];
        let m = mirrors(&repos);
        assert_eq!(
            m.get("npm").map(String::as_str),
            Some("https://nexus/repository/npm-proxy/")
        );
        assert!(!m.contains_key("raw"));
    }
}
