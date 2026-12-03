//! Registry lookups: latest version (and repository URL) for a package.

use crate::http::https_get;
use serde_json::Value;
use std::sync::Mutex;

static CARGO_REGISTRY: Mutex<Option<String>> = Mutex::new(None);

/// Use a cargo sparse registry (e.g. a Nexus Cargo proxy) instead of crates.io.
pub fn set_cargo_registry(url: Option<String>) {
    *CARGO_REGISTRY.lock().unwrap() = url.map(|u| u.trim_end_matches('/').to_string());
}

fn json(host: &str, path: &str) -> Result<Value, String> {
    let body = https_get(host, path)?;
    serde_json::from_str(&body).map_err(|e| format!("{host}{path}: json: {e}"))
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

fn cargo_sparse(base: &str, name: &str) -> Result<(String, Option<String>), String> {
    let base = base.trim_start_matches("sparse+");
    let url = format!("{}/{}", base.trim_end_matches('/'), sparse_path(name));
    let body = crate::http::get_url(&url)?;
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
pub fn query(ecosystem: &str, name: &str) -> Result<(String, Option<String>), String> {
    match ecosystem {
        "cargo" => cargo(name),
        "pypi" => pypi(name),
        "pub" => pubdev(name),
        "npm" => npm(name),
        "go" => goproxy(name),
        "composer" => composer(name),
        "nuget" => nuget(name),
        "ruby" => rubygems(name),
        _ => Err(format!("unknown ecosystem: {ecosystem}")),
    }
}

fn cargo(name: &str) -> Result<(String, Option<String>), String> {
    if let Some(base) = CARGO_REGISTRY.lock().unwrap().clone() {
        return cargo_sparse(&base, name);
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

fn pypi(name: &str) -> Result<(String, Option<String>), String> {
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

fn npm(name: &str) -> Result<(String, Option<String>), String> {
    let v = json("registry.npmjs.org", &format!("/{name}"))?;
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

fn goproxy(module: &str) -> Result<(String, Option<String>), String> {
    let v = json(
        "proxy.golang.org",
        &format!("/{}/@latest", go_escape(module)),
    )?;
    let ver = v
        .get("Version")
        .and_then(|x| x.as_str())
        .ok_or("go: no Version")?
        .to_string();
    Ok((ver, go_repo(module)))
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
    let v = json(
        "api.nuget.org",
        &format!("/v3-flatcontainer/{}/index.json", name.to_lowercase()),
    )?;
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
    let v = json("rubygems.org", &format!("/api/v1/versions/{name}.json"))?;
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
