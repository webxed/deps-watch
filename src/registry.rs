//! Registry lookups: latest version (and repository URL) for a package.

use crate::http::https_get;
use serde_json::Value;

fn json(host: &str, path: &str) -> Option<Value> {
    let body = https_get(host, path).ok()?;
    serde_json::from_str(&body).ok()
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

/// `(latest version, repository URL)` for `name` in `ecosystem`.
pub fn query(ecosystem: &str, name: &str) -> Option<(String, Option<String>)> {
    match ecosystem {
        "cargo" => cargo(name),
        "pypi" => pypi(name),
        "pub" => pubdev(name),
        "npm" => npm(name),
        "go" => goproxy(name),
        "composer" => composer(name),
        "nuget" => nuget(name),
        "ruby" => rubygems(name),
        _ => None,
    }
}

fn cargo(name: &str) -> Option<(String, Option<String>)> {
    let v = json("crates.io", &format!("/api/v1/crates/{name}"))?;
    let c = v.get("crate")?;
    let ver = c
        .get("max_stable_version")
        .and_then(|x| x.as_str())
        .or_else(|| c.get("max_version").and_then(|x| x.as_str()))?
        .to_string();
    let repo = c.get("repository").and_then(|x| x.as_str()).map(String::from);
    Some((ver, repo))
}

fn pypi(name: &str) -> Option<(String, Option<String>)> {
    let v = json("pypi.org", &format!("/pypi/{name}/json"))?;
    let info = v.get("info")?;
    let ver = info.get("version")?.as_str()?.to_string();
    let repo = info
        .get("project_urls")
        .and_then(|u| {
            u.get("Source")
                .or_else(|| u.get("Repository"))
                .or_else(|| u.get("Homepage"))
        })
        .and_then(|x| x.as_str())
        .map(String::from);
    Some((ver, repo))
}

fn pubdev(name: &str) -> Option<(String, Option<String>)> {
    let v = json("pub.dev", &format!("/api/packages/{name}"))?;
    let latest = v.get("latest")?;
    let ver = latest.get("version")?.as_str()?.to_string();
    let repo = latest
        .get("pubspec")
        .and_then(|p| p.get("repository").or_else(|| p.get("homepage")))
        .and_then(|x| x.as_str())
        .map(String::from);
    Some((ver, repo))
}

fn npm(name: &str) -> Option<(String, Option<String>)> {
    let v = json("registry.npmjs.org", &format!("/{name}"))?;
    let ver = v.get("dist-tags")?.get("latest")?.as_str()?.to_string();
    let repo = match v.get("repository") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Object(o)) => o.get("url").and_then(|x| x.as_str()).map(String::from),
        _ => None,
    };
    Some((ver, repo))
}

fn goproxy(module: &str) -> Option<(String, Option<String>)> {
    let v = json("proxy.golang.org", &format!("/{}/@latest", go_escape(module)))?;
    let ver = v.get("Version")?.as_str()?.to_string();
    Some((ver, go_repo(module)))
}

fn composer(name: &str) -> Option<(String, Option<String>)> {
    let v = json("repo.packagist.org", &format!("/p2/{name}.json"))?;
    let list = v.get("packages")?.get(name)?.as_array()?;
    for entry in list {
        if let Some(ver) = entry.get("version").and_then(|x| x.as_str()) {
            if !ver.to_lowercase().contains("dev") {
                let repo = entry
                    .get("source")
                    .and_then(|s| s.get("url"))
                    .and_then(|x| x.as_str())
                    .map(String::from);
                return Some((ver.trim_start_matches('v').to_string(), repo));
            }
        }
    }
    None
}

fn nuget(name: &str) -> Option<(String, Option<String>)> {
    let v = json(
        "api.nuget.org",
        &format!("/v3-flatcontainer/{}/index.json", name.to_lowercase()),
    )?;
    let versions = v.get("versions")?.as_array()?;
    let stable: Vec<&str> = versions
        .iter()
        .filter_map(|x| x.as_str())
        .filter(|s| !s.contains('-'))
        .collect();
    let ver = stable
        .last()
        .copied()
        .or_else(|| versions.last().and_then(|x| x.as_str()))?
        .to_string();
    Some((ver, None))
}

fn rubygems(name: &str) -> Option<(String, Option<String>)> {
    let v = json("rubygems.org", &format!("/api/v1/versions/{name}.json"))?;
    for entry in v.as_array()? {
        let pre = entry
            .get("prerelease")
            .and_then(|x| x.as_bool())
            .unwrap_or(false);
        if !pre {
            let ver = entry.get("number")?.as_str()?.to_string();
            return Some((ver, None));
        }
    }
    None
}
