//! Registry lookups: latest version (and repository URL) for a package.
//! Supports optional mirror base URLs (e.g. discovered from Sonatype Nexus).

use crate::http::{get_url, https_get};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

static CARGO_REGISTRY: Mutex<Option<String>> = Mutex::new(None);
static MIRRORS: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Use a cargo sparse registry (e.g. a Nexus Cargo proxy) instead of crates.io.
pub fn set_cargo_registry(url: Option<String>) {
    *CARGO_REGISTRY.lock().unwrap() = url.map(|u| u.trim_end_matches('/').to_string());
}

/// Install per-ecosystem mirror base URLs (e.g. from Nexus discovery).
pub fn set_mirrors(map: HashMap<String, String>) {
    *MIRRORS.lock().unwrap() = map;
}

fn mirror(ecosystem: &str) -> Option<String> {
    MIRRORS.lock().unwrap().get(ecosystem).cloned()
}

fn json(host: &str, path: &str) -> Result<Value, String> {
    let body = https_get(host, path)?;
    serde_json::from_str(&body).map_err(|e| format!("{host}{path}: json: {e}"))
}

fn json_url(url: &str) -> Result<Value, String> {
    let body = get_url(url)?;
    serde_json::from_str(&body).map_err(|e| format!("{url}: json: {e}"))
}

fn go_escape(module: &str) -> String {
    let mut out = String::with_capacity(module.len());
    for c in module.chars() {
        if c.is_ascii_uppercase() {
            out.push('!');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn go_repo(module: &str) -> Option<String> {
    let mut parts = module.split('/');
    let host = parts.next()?;
    let owner = parts.next()?;
    let name = parts.next()?;
    if host == "github.com" {
        Some(format!("https://github.com/{owner}/{name}"))
    } else {
        None
    }
}

/// Path of a crate in a cargo sparse index.
fn sparse_path(name: &str) -> String {
    let n = name.to_lowercase();
    match n.len() {
        1 => n,
        2 => format!("2/{n}"),
        3 => format!("3/{}/{}", &n[..1], n),
        _ => format!("{}/{}/{}", &n[..2], &n[2..4], n),
    }
}

fn version_gt(a: &str, b: &str) -> bool {
    let pa = semver::Version::parse(a.trim_start_matches('v'));
    let pb = semver::Version::parse(b.trim_start_matches('v'));
    match (pa, pb) {
        (Ok(x), Ok(y)) => x > y,
        _ => a > b,
    }
}

fn latest_of(versions: &[String]) -> Option<String> {
    let mut best: Option<&String> = None;
    for v in versions {
        match best {
            None => best = Some(v),
            Some(b) if version_gt(v, b) => best = Some(v),
            _ => {}
        }
    }
    best.cloned()
}

fn cargo_sparse(base: &str, name: &str) -> Result<(String, Option<String>), String> {
    let base = base.trim_start_matches("sparse+");
    let url = format!("{}/{}", base.trim_end_matches('/'), sparse_path(name));
    let body = get_url(&url)?;
    let mut best: Option<String> = None;
    for line in body.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if v.get("yanked").and_then(|x| x.as_bool()).unwrap_or(false) {
            continue;
        }
        if let Some(vers) = v.get("vers").and_then(|x| x.as_str()) {
            if best.as_deref().is_none_or(|b| version_gt(vers, b)) {
                best = Some(vers.to_string());
            }
        }
    }
    let latest = best.ok_or_else(|| format!("cargo mirror: no versions for {name}"))?;
    Ok((latest, None))
}

/// Cache namespace for `ecosystem`: which source the answer comes from.
fn source_key(ecosystem: &str) -> String {
    match ecosystem {
        "cargo" => {
            if let Some(r) = CARGO_REGISTRY.lock().unwrap().clone() {
                return format!("cargo-registry:{r}");
            }
            match mirror("cargo") {
                Some(m) => format!("mirror:{m}"),
                None => "crates.io".to_string(),
            }
        }
        _ => match mirror(ecosystem) {
            Some(m) => format!("mirror:{m}"),
            None => "public".to_string(),
        },
    }
}

/// `(latest version, repository URL, from_cache)` for `name` in `ecosystem`.
pub fn query(ecosystem: &str, name: &str) -> Result<(String, Option<String>, bool), String> {
    let source = source_key(ecosystem);
    if let Some((ver, repo)) = crate::cache::get(&source, ecosystem, name) {
        return Ok((ver, repo, true));
    }
    let result = match ecosystem {
        "cargo" => cargo(name),
        "pypi" => pypi(name),
        "pub" => pubdev(name),
        "npm" => npm(name),
        "go" => goproxy(name),
        "composer" => composer(name),
        "nuget" => nuget(name),
        "ruby" => rubygems(name),
        "maven" => maven(name),
        _ => Err(format!("unknown ecosystem: {ecosystem}")),
    };
    match result {
        Ok((ver, repo)) => {
            crate::cache::put(&source, ecosystem, name, &ver, repo.as_deref());
            Ok((ver, repo, false))
        }
        Err(e) => Err(e),
    }
}

fn cargo(name: &str) -> Result<(String, Option<String>), String> {
    if let Some(base) = CARGO_REGISTRY.lock().unwrap().clone() {
        return cargo_sparse(&base, name);
    }
    if let Some(base) = mirror("cargo") {
        if let Ok(r) = cargo_sparse(&base, name) {
            return Ok(r);
        }
    }
    let v = json("crates.io", &format!("/api/v1/crates/{name}"))?;
    let c = v.get("crate").ok_or("crates.io: no crate field")?;
    let ver = c
        .get("max_stable_version")
        .and_then(|x| x.as_str())
        .or_else(|| c.get("max_version").and_then(|x| x.as_str()))
        .ok_or("crates.io: no version")?
        .to_string();
    let repo = c.get("repository").and_then(|x| x.as_str()).map(String::from);
    Ok((ver, repo))
}

/// PEP 503 normalized project name (lowercase, runs of `-_.` collapse to `-`).
fn pep503(name: &str) -> String {
    let mut out = String::new();
    let mut sep = false;
    for c in name.to_lowercase().chars() {
        if c == '-' || c == '_' || c == '.' {
            if !sep {
                out.push('-');
                sep = true;
            }
        } else {
            out.push(c);
            sep = false;
        }
    }
    out
}

/// Separator-normalized form used by wheel/sdist file names (`-_.` → `_`).
fn norm_sep(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c == '-' || c == '.' { '_' } else { c })
        .collect()
}

/// Parse the HTML simple index and extract versions of `name`.
fn parse_simple_versions(html: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    let name_n = norm_sep(name);
    while let Some(idx) = rest.find("href=\"") {
        let after = &rest[idx + 6..];
        let Some(end) = after.find('"') else { break };
        let href = &after[..end];
        let fname = href.split('#').next().unwrap_or(href);
        let fname = fname.rsplit('/').next().unwrap_or(fname);
        let stem = fname
            .strip_suffix(".tar.gz")
            .or_else(|| fname.strip_suffix(".tar.bz2"))
            .or_else(|| fname.strip_suffix(".whl"))
            .or_else(|| fname.strip_suffix(".zip"))
            .or_else(|| fname.strip_suffix(".egg"))
            .unwrap_or(fname);
        let stem_n = norm_sep(stem);
        // `name_n.len()` bytes match the original prefix one-to-one (ASCII).
        if stem_n.starts_with(&name_n) && stem_n.as_bytes().get(name_n.len()) == Some(&b'_') {
            let ver = &stem[name_n.len() + 1..];
            let ver = ver.split('-').next().unwrap_or(ver);
            if !ver.is_empty() && ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                out.push(ver.to_string());
            }
        }
        rest = &rest[idx + 6..];
    }
    out
}

fn pypi(name: &str) -> Result<(String, Option<String>), String> {
    if let Some(base) = mirror("pypi") {
        let url = format!("{}/simple/{}/", base.trim_end_matches('/'), pep503(name));
        if let Ok(html) = get_url(&url) {
            let versions = parse_simple_versions(&html, name);
            if let Some(latest) = latest_of(&versions) {
                return Ok((latest, None));
            }
        }
    }
    let v = json("pypi.org", &format!("/pypi/{name}/json"))?;
    let info = v.get("info").ok_or("pypi: no info")?;
    let ver = info
        .get("version")
        .and_then(|x| x.as_str())
        .ok_or("pypi: no version")?
        .to_string();
    let repo = info
        .get("project_urls")
        .and_then(|u| {
            u.get("Source")
                .or_else(|| u.get("Repository"))
                .or_else(|| u.get("Homepage"))
        })
        .and_then(|x| x.as_str())
        .map(String::from);
    Ok((ver, repo))
}

fn npm(name: &str) -> Result<(String, Option<String>), String> {
    let v = match mirror("npm") {
        Some(base) => json_url(&format!("{}/{}", base.trim_end_matches('/'), name))
            .or_else(|_| json("registry.npmjs.org", &format!("/{name}")))?,
        None => json("registry.npmjs.org", &format!("/{name}"))?,
    };
    let ver = v
        .get("dist-tags")
        .and_then(|t| t.get("latest"))
        .and_then(|x| x.as_str())
        .ok_or("npm: no latest")?
        .to_string();
    let repo = match v.get("repository") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Object(o)) => o.get("url").and_then(|x| x.as_str()).map(String::from),
        _ => None,
    };
    Ok((ver, repo))
}

fn pubdev(name: &str) -> Result<(String, Option<String>), String> {
    let v = json("pub.dev", &format!("/api/packages/{name}"))?;
    let latest = v.get("latest").ok_or("pub.dev: no latest")?;
    let ver = latest
        .get("version")
        .and_then(|x| x.as_str())
        .ok_or("pub.dev: no version")?
        .to_string();
    let repo = latest
        .get("pubspec")
        .and_then(|p| p.get("repository").or_else(|| p.get("homepage")))
        .and_then(|x| x.as_str())
        .map(String::from);
    Ok((ver, repo))
}

fn goproxy(module: &str) -> Result<(String, Option<String>), String> {
    let body = match mirror("go") {
        Some(base) => {
            let url = format!(
                "{}/{}/@latest",
                base.trim_end_matches('/'),
                go_escape(module)
            );
            match get_url(&url) {
                Ok(b) => b,
                Err(_) => https_get(
                    "proxy.golang.org",
                    &format!("/{}/@latest", go_escape(module)),
                )?,
            }
        }
        None => https_get(
            "proxy.golang.org",
            &format!("/{}/@latest", go_escape(module)),
        )?,
    };
    let v = serde_json::from_str::<Value>(&body).map_err(|e| format!("go: json: {e}"))?;
    let ver = v
        .get("Version")
        .and_then(|x| x.as_str())
        .ok_or("go: no Version")?
        .to_string();
    Ok((ver, go_repo(module)))
}

fn xml_tag(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    Some(block[start..end].trim().to_string())
}

fn is_prerelease(v: &str) -> bool {
    let l = v.to_lowercase();
    [
        "-alpha", "-beta", "-rc", "-snapshot", "-preview", "-ea", "-dev",
    ]
    .iter()
    .any(|m| l.contains(m))
}

fn max_version<'a, I: Iterator<Item = &'a String>>(iter: I) -> Option<String> {
    let mut best: Option<&String> = None;
    for v in iter {
        match best {
            None => best = Some(v),
            Some(b) if version_gt(v, b) => best = Some(v),
            _ => {}
        }
    }
    best.cloned()
}

fn maven(name: &str) -> Result<(String, Option<String>), String> {
    let Some((group, artifact)) = name.split_once(':') else {
        return Err(format!("maven: bad coordinate {name}"));
    };
    let base = mirror("maven").unwrap_or_else(|| "https://repo1.maven.org/maven2".to_string());
    let url = format!(
        "{}/{}/{}/maven-metadata.xml",
        base.trim_end_matches('/'),
        group.replace('.', "/"),
        artifact
    );
    let body = get_url(&url)?;
    let mut all: Vec<String> = Vec::new();
    let mut rest = body.as_str();
    while let Some(s) = rest.find("<version>") {
        let a = &rest[s + 9..];
        let Some(e) = a.find("</version>") else {
            break;
        };
        all.push(a[..e].trim().to_string());
        rest = &a[e + 10..];
    }
    let stable: Vec<String> = all
        .iter()
        .filter(|v| {
            !is_prerelease(v) && v.chars().next().is_some_and(|c| c.is_ascii_digit())
        })
        .cloned()
        .collect();
    let latest = max_version(stable.iter())
        .or_else(|| xml_tag(&body, "release"))
        .or_else(|| xml_tag(&body, "latest"))
        .or_else(|| max_version(all.iter()))
        .ok_or_else(|| format!("maven: no version for {name}"))?;
    Ok((latest, None))
}

fn composer(name: &str) -> Result<(String, Option<String>), String> {
    let v = json("repo.packagist.org", &format!("/p2/{name}.json"))?;
    let list = v
        .get("packages")
        .and_then(|p| p.get(name))
        .and_then(|x| x.as_array())
        .ok_or("packagist: no package")?;
    for entry in list {
        if let Some(ver) = entry.get("version").and_then(|x| x.as_str()) {
            if !ver.to_lowercase().contains("dev") {
                let repo = entry
                    .get("source")
                    .and_then(|s| s.get("url"))
                    .and_then(|x| x.as_str())
                    .map(String::from);
                return Ok((ver.trim_start_matches('v').to_string(), repo));
            }
        }
    }
    Err("packagist: no stable version".into())
}

fn nuget(name: &str) -> Result<(String, Option<String>), String> {
    let v = match mirror("nuget") {
        Some(base) => json_url(&format!(
            "{}/v3-flatcontainer/{}/index.json",
            base.trim_end_matches('/'),
            name.to_lowercase()
        ))
        .or_else(|_| {
            json(
                "api.nuget.org",
                &format!("/v3-flatcontainer/{}/index.json", name.to_lowercase()),
            )
        })?,
        None => json(
            "api.nuget.org",
            &format!("/v3-flatcontainer/{}/index.json", name.to_lowercase()),
        )?,
    };
    let versions = v
        .get("versions")
        .and_then(|x| x.as_array())
        .ok_or("nuget: no versions")?;
    let stable: Vec<&str> = versions
        .iter()
        .filter_map(|x| x.as_str())
        .filter(|s| !s.contains('-'))
        .collect();
    let ver = stable
        .last()
        .copied()
        .or_else(|| versions.last().and_then(|x| x.as_str()))
        .ok_or("nuget: empty versions")?
        .to_string();
    Ok((ver, None))
}

fn rubygems(name: &str) -> Result<(String, Option<String>), String> {
    let v = match mirror("ruby") {
        Some(base) => json_url(&format!(
            "{}/api/v1/versions/{name}.json",
            base.trim_end_matches('/')
        ))
        .or_else(|_| json("rubygems.org", &format!("/api/v1/versions/{name}.json")))?,
        None => json("rubygems.org", &format!("/api/v1/versions/{name}.json"))?,
    };
    for entry in v.as_array().ok_or("rubygems: not an array")? {
        let pre = entry
            .get("prerelease")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        if !pre {
            let ver = entry
                .get("number")
                .and_then(|x| x.as_str())
                .ok_or("rubygems: no number")?
                .to_string();
            return Ok((ver, None));
        }
    }
    Err("rubygems: no stable version".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pep503_normalizes_separators() {
        assert_eq!(pep503("typing_extensions"), "typing-extensions");
        assert_eq!(pep503("Zope.Interface"), "zope-interface");
        assert_eq!(pep503("a--b__c..d"), "a-b-c-d");
        assert_eq!(pep503("rich"), "rich");
    }

    #[test]
    fn simple_index_matches_underscore_filenames() {
        let html = r#"<a href="../../packages/x/typing_extensions-4.12.2-py3-none-any.whl#sha256=ab">typing_extensions-4.12.2-py3-none-any.whl</a>"#;
        assert_eq!(
            parse_simple_versions(html, "typing-extensions"),
            vec!["4.12.2".to_string()]
        );
        let html2 = r#"<a href="../../packages/r/rich-14.3.0.tar.gz">rich-14.3.0.tar.gz</a>"#;
        assert_eq!(
            parse_simple_versions(html2, "rich"),
            vec!["14.3.0".to_string()]
        );
    }

    #[test]
    fn sparse_path_shapes() {
        assert_eq!(sparse_path("a"), "a");
        assert_eq!(sparse_path("ab"), "2/ab");
        assert_eq!(sparse_path("abc"), "3/a/abc");
        assert_eq!(sparse_path("serde"), "se/rd/serde");
    }

    #[test]
    fn prerelease_detection() {
        assert!(is_prerelease("3.0.0-beta3"));
        assert!(is_prerelease("1.0.0-RC1"));
        assert!(is_prerelease("2.0.0-SNAPSHOT"));
        assert!(!is_prerelease("33.8.0-jre"));
        assert!(!is_prerelease("2.26.1"));
    }

    #[test]
    fn version_ordering() {
        assert!(version_gt("2.0.0", "1.9.9"));
        assert!(version_gt("1.0.1", "1.0.0"));
        assert!(!version_gt("1.0.0", "1.0.0"));
        assert!(!version_gt("0.9.0", "1.0.0"));
        // non-semver falls back to string comparison
        assert!(version_gt("b", "a"));
    }

    #[test]
    fn max_version_picks_highest() {
        let v = vec!["1.2.0".to_string(), "1.10.0".to_string(), "1.3.5".to_string()];
        assert_eq!(max_version(v.iter()).as_deref(), Some("1.10.0"));
        let empty: Vec<String> = vec![];
        assert_eq!(max_version(empty.iter()), None);
    }

    #[test]
    fn go_escape_upper_cases() {
        assert_eq!(go_escape("github.com/Foo/Bar"), "github.com/!foo/!bar");
        assert_eq!(go_escape("github.com/foo/bar"), "github.com/foo/bar");
    }

    #[test]
    fn go_repo_only_github() {
        assert_eq!(
            go_repo("github.com/foo/bar"),
            Some("https://github.com/foo/bar".to_string())
        );
        assert_eq!(go_repo("golang.org/x/sys"), None);
    }

    #[test]
    fn xml_tag_reads_simple_tags() {
        let block = "<release>1.2.3</release><latest>1.2.4</latest>";
        assert_eq!(xml_tag(block, "release").as_deref(), Some("1.2.3"));
        assert_eq!(xml_tag(block, "latest").as_deref(), Some("1.2.4"));
        assert_eq!(xml_tag(block, "missing"), None);
    }
}
