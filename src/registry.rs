//! Registry lookups: latest version (and repository URL) for a package.
//! Supports optional mirror base URLs (e.g. discovered from Sonatype Nexus).
//!
//! Every loader returns the cache namespace it actually used, so a fallback to
//! the public registry is cached as `public`, never under the mirror key.

use crate::http::{get_url, https_get};
use serde_json::Value;
use std::collections::HashMap;

/// Sentinel error: the registry document exists but lists no published
/// version (npm returns 200 with empty `versions` and no `dist-tags`). This is
/// not a lookup failure and must not be counted in `errors`.
pub const NOT_PUBLISHED: &str = "not published in this registry";
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

/// `(version, repository, cache source)`.
type Hit = (String, Option<String>, String);

static CARGO_REGISTRY: Mutex<Option<String>> = Mutex::new(None);
static MIRRORS: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
/// Ecosystems whose mirror failed with a *transport-level* error, with the
/// moment it was flagged. The flag expires after `MIRROR_RETRY`, so a long-lived
/// MCP process re-probes the mirror instead of bypassing it forever.
static MIRROR_DEAD: LazyLock<Mutex<HashMap<String, Instant>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// How long a transport failure keeps the mirror switched off.
const MIRROR_RETRY_SECS: u64 = 300;

/// Only a network-layer failure counts as a mirror outage; an HTTP answer
/// (404, 401, 403, 503) means the mirror is alive but has nothing for this
/// package, so it must not disable the mirror for the whole ecosystem.
fn breaks_mirror(err: &str) -> bool {
    crate::http::is_transport_error(err)
}

/// Use a cargo sparse registry (e.g. a Nexus Cargo proxy) instead of crates.io.
pub fn set_cargo_registry(url: Option<String>) {
    let url = url.map(|u| u.trim_end_matches('/').to_string());
    if let Some(base) = &url {
        // A configured registry is in-contour infra: keep it off the proxy.
        crate::http::add_bypass_url(base);
    }
    *CARGO_REGISTRY.lock().unwrap() = url;
}

/// Install per-ecosystem mirror base URLs (e.g. from Nexus discovery).
pub fn set_mirrors(map: HashMap<String, String>) {
    for base in map.values() {
        crate::http::add_bypass_url(base);
    }
    *MIRRORS.lock().unwrap() = map;
}

fn mirror(ecosystem: &str) -> Option<String> {
    MIRRORS.lock().unwrap().get(ecosystem).cloned()
}

fn mirror_alive(ecosystem: &str) -> bool {
    let mut dead = MIRROR_DEAD.lock().unwrap();
    match dead.get(ecosystem) {
        Some(at) => {
            if at.elapsed().as_secs() >= MIRROR_RETRY_SECS {
                dead.remove(ecosystem);
                true
            } else {
                false
            }
        }
        None => true,
    }
}

fn mark_mirror_dead(ecosystem: &str) {
    MIRROR_DEAD
        .lock()
        .unwrap()
        .insert(ecosystem.to_string(), Instant::now());
}

/// Configured mirror for `ecosystem`, unless it already failed in this run.
fn live_mirror(ecosystem: &str) -> Option<String> {
    if mirror_alive(ecosystem) {
        mirror(ecosystem)
    } else {
        None
    }
}

/// Signature of the registry data sources currently configured (cargo registry
/// override plus discovered mirrors), so an incremental state key changes when
/// the registry changes instead of reusing a report from the previous source.
pub fn source_signature() -> String {
    let mut out = String::new();
    if let Some(c) = CARGO_REGISTRY.lock().unwrap().as_ref() {
        out.push_str(c);
    }
    out.push('|');
    let mirrors = MIRRORS.lock().unwrap();
    let mut keys: Vec<&String> = mirrors.keys().collect();
    keys.sort();
    for k in keys {
        out.push_str(k);
        out.push('=');
        out.push_str(&mirrors[k]);
        out.push(';');
    }
    out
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
    // Crate names are ASCII; guard anyway so an exotic manifest key cannot make
    // the byte slices below panic on a non-char boundary.
    if !n.is_ascii() {
        return n;
    }
    match n.len() {
        1 => n,
        2 => format!("2/{n}"),
        3 => format!("3/{}/{}", &n[..1], n),
        _ => format!("{}/{}/{}", &n[..2], &n[2..4], n),
    }
}

pub(crate) fn version_gt(a: &str, b: &str) -> bool {
    let (a, b) = (
        a.trim().trim_start_matches('v'),
        b.trim().trim_start_matches('v'),
    );
    match (semver::Version::parse(a), semver::Version::parse(b)) {
        (Ok(x), Ok(y)) => x > y,
        _ => segments_gt(a, b),
    }
}

/// Compare Maven-style versions that `semver` rejects (`4.12`, `3.8.9.1`,
/// `1.9.kotlin12`) segment by segment: numeric parts compare numerically,
/// anything else lexically. A plain string compare would rank `4.9` above
/// `4.12` and `3.8.9.1` above `3.51.3.0`.
fn segments_gt(a: &str, b: &str) -> bool {
    let pa: Vec<&str> = a
        .split(['.', '-', '_', '+'])
        .filter(|s| !s.is_empty())
        .collect();
    let pb: Vec<&str> = b
        .split(['.', '-', '_', '+'])
        .filter(|s| !s.is_empty())
        .collect();
    for i in 0..pa.len().max(pb.len()) {
        let x = pa.get(i).copied().unwrap_or("0");
        let y = pb.get(i).copied().unwrap_or("0");
        let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(nx), Ok(ny)) => nx.cmp(&ny),
            _ => x.cmp(y),
        };
        if ord.is_ne() {
            return ord.is_gt();
        }
    }
    false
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
        if let Some(vers) = v.get("vers").and_then(|x| x.as_str())
            && best.as_deref().is_none_or(|b| version_gt(vers, b))
        {
            best = Some(vers.to_string());
        }
    }
    let latest = best.ok_or_else(|| format!("cargo mirror: no versions for {name}"))?;
    Ok((latest, None))
}

/// Cache namespace of the public registry for `ecosystem`.
fn public_key(ecosystem: &str) -> &'static str {
    if ecosystem == "cargo" {
        "crates.io"
    } else {
        "public"
    }
}

/// Cache namespace of the configured (non-public) source, if any.
fn configured_source(ecosystem: &str) -> Option<String> {
    match ecosystem {
        "cargo" => {
            if let Some(r) = CARGO_REGISTRY.lock().unwrap().clone() {
                return Some(format!("cargo-registry:{r}"));
            }
            live_mirror("cargo").map(|m| format!("mirror:{m}"))
        }
        _ => live_mirror(ecosystem).map(|m| format!("mirror:{m}")),
    }
}

/// Namespace used for the cache lookup: the configured source, else public.
fn source_key(ecosystem: &str) -> String {
    configured_source(ecosystem).unwrap_or_else(|| public_key(ecosystem).to_string())
}

/// Result of a registry lookup: `(latest version, repository, from_cache)`.
pub type Lookup = Result<(String, Option<String>, bool), String>;

/// In-flight coalescer for registry lookups: the same `(source, ecosystem,
/// name)` asked by several worker threads costs one request.
static FLIGHT: LazyLock<crate::flight::Coalescer<Lookup>> =
    LazyLock::new(crate::flight::Coalescer::default);

/// `(latest version, repository URL, from_cache)` for `name` in `ecosystem`.
pub fn query(ecosystem: &str, name: &str) -> Lookup {
    let lookup_source = source_key(ecosystem);
    let key = format!("{lookup_source}:{ecosystem}:{}", name.to_lowercase());
    FLIGHT.run(&key, || query_uncached(ecosystem, name, &lookup_source))
}

fn query_uncached(ecosystem: &str, name: &str, lookup_source: &str) -> Lookup {
    if let Some((ver, repo)) = crate::cache::get(lookup_source, ecosystem, name) {
        crate::metrics::note_registry_cache_hit();
        return Ok((ver, repo, true));
    }
    // A definitive "not here" answer is remembered briefly, so a repeated
    // portfolio scan does not re-ask the host about a missing package.
    let negative_key = negative_key(lookup_source, ecosystem, name);
    if let Some(message) = crate::negative::get(&negative_key) {
        crate::metrics::note_negative_cache_hit();
        return Err(message);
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
        Ok((ver, repo, source)) => {
            crate::cache::put(&source, ecosystem, name, &ver, repo.as_deref());
            Ok((ver, repo, false))
        }
        Err(e) => {
            if is_not_found(&e) {
                crate::negative::put(&negative_key, &e, crate::negative::DEFAULT_TTL);
            }
            Err(e)
        }
    }
}

/// Negative-cache key, namespaced like the positive cache source.
fn negative_key(source: &str, ecosystem: &str, name: &str) -> String {
    format!("registry:{source}:{ecosystem}:{}", name.to_lowercase())
}

/// A definitive "this package is not here" answer (as opposed to a transport
/// failure or a server error, which must never be cached).
fn is_not_found(err: &str) -> bool {
    err.starts_with("http error: 404") || err.starts_with("http error: 410")
}

fn cargo(name: &str) -> Result<Hit, String> {
    if let Some(base) = CARGO_REGISTRY.lock().unwrap().clone() {
        let (ver, repo) = cargo_sparse(&base, name)?;
        return Ok((ver, repo, format!("cargo-registry:{base}")));
    }
    if let Some(base) = live_mirror("cargo") {
        // Only transport-level failures trip the breaker; a 404 or an empty
        // index means "this crate is not on the mirror", not "mirror is down".
        match cargo_sparse(&base, name) {
            Ok((ver, repo)) => return Ok((ver, repo, format!("mirror:{base}"))),
            Err(e) => {
                if breaks_mirror(&e) {
                    mark_mirror_dead("cargo");
                }
            }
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
    let repo = c
        .get("repository")
        .and_then(|x| x.as_str())
        .map(String::from);
    Ok((ver, repo, "crates.io".to_string()))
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

fn pypi(name: &str) -> Result<Hit, String> {
    if let Some(base) = live_mirror("pypi") {
        let url = format!("{}/simple/{}/", base.trim_end_matches('/'), pep503(name));
        match get_url(&url) {
            Ok(html) => {
                if let Some(latest) = latest_of(&parse_simple_versions(&html, name)) {
                    return Ok((latest, None, format!("mirror:{base}")));
                }
            }
            Err(e) => {
                if breaks_mirror(&e) {
                    mark_mirror_dead("pypi");
                }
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
    Ok((ver, repo, "public".to_string()))
}

fn parse_npm(v: &Value) -> Result<(String, Option<String>), String> {
    if let Some(ver) = v
        .get("dist-tags")
        .and_then(|t| t.get("latest"))
        .and_then(|x| x.as_str())
    {
        return Ok((ver.to_string(), npm_repo(v)));
    }
    // A registered name with nothing published has `versions: {}` and no
    // `dist-tags`; that is `unknown`, not a failure. A packument that does list
    // versions but no `latest` tag, or one shaped like something else entirely,
    // is a broken response and must stay visible as an error.
    let versions = v.get("versions");
    if versions
        .and_then(|x| x.as_object())
        .is_some_and(|m| !m.is_empty())
    {
        return Err("npm: packument lists versions but no latest tag".to_string());
    }
    if v.get("error").is_some() || v.get("name").is_some() || versions.is_some() {
        return Err(NOT_PUBLISHED.to_string());
    }
    Err("npm: malformed packument".to_string())
}

/// `repository` from a manifest or packument: a plain string or `{ url }`.
fn npm_repo(v: &Value) -> Option<String> {
    match v.get("repository") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Object(o)) => o.get("url").and_then(|x| x.as_str()).map(String::from),
        _ => None,
    }
}

/// The version manifest from `/{name}/latest`: `version` plus `repository`.
fn parse_npm_manifest(v: &Value) -> Result<(String, Option<String>), String> {
    if let Some(ver) = v.get("version").and_then(|x| x.as_str()) {
        return Ok((ver.to_string(), npm_repo(v)));
    }
    if v.get("error").is_some()
        || v.get("dist-tags").is_some()
        || matches!(v.get("versions"), Some(Value::Object(m)) if m.is_empty())
    {
        return Err(NOT_PUBLISHED.to_string());
    }
    Err("npm: malformed latest manifest".to_string())
}

/// Latest version and repository for one npm package.
///
/// `/{name}/latest` is the single-version manifest — a few KB even for a package
/// whose full packument (`/{name}`) is tens of megabytes. `vite`'s packument is
/// 39 MB, which used to exceed the response cap and drop the package from the
/// scan. A registry that does not serve the `/latest` route (some proxies) falls
/// back to the packument.
fn npm_at(base: &str, name: &str) -> Result<(String, Option<String>), String> {
    let latest = match json_url(&format!("{base}/{name}/latest")) {
        Ok(v) => parse_npm_manifest(&v),
        Err(e) => Err(e),
    };
    match latest {
        Ok(hit) => Ok(hit),
        Err(e) => {
            // Some proxies do not serve `/latest`; a packument that names a
            // version settles the case either way.
            let v = json_url(&format!("{base}/{name}"))?;
            parse_npm(&v).map_err(|packument| {
                if e == NOT_PUBLISHED || packument == NOT_PUBLISHED {
                    NOT_PUBLISHED.to_string()
                } else {
                    packument
                }
            })
        }
    }
}

fn npm(name: &str) -> Result<Hit, String> {
    if let Some(base) = live_mirror("npm") {
        match npm_at(base.trim_end_matches('/'), name) {
            Ok((ver, repo)) => return Ok((ver, repo, format!("mirror:{base}"))),
            Err(e) => {
                if breaks_mirror(&e) {
                    mark_mirror_dead("npm");
                }
            }
        }
    }
    let (ver, repo) = npm_at("https://registry.npmjs.org", name)?;
    Ok((ver, repo, "public".to_string()))
}

fn pubdev(name: &str) -> Result<Hit, String> {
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
    Ok((ver, repo, "public".to_string()))
}

fn goproxy(module: &str) -> Result<Hit, String> {
    let escaped = go_escape(module);
    if let Some(base) = live_mirror("go") {
        let url = format!("{}/{}/@latest", base.trim_end_matches('/'), escaped);
        match get_url(&url) {
            Ok(body) => {
                if let Ok(v) = serde_json::from_str::<Value>(&body)
                    && let Some(ver) = v.get("Version").and_then(|x| x.as_str())
                {
                    return Ok((ver.to_string(), go_repo(module), format!("mirror:{base}")));
                }
            }
            Err(e) => {
                if breaks_mirror(&e) {
                    mark_mirror_dead("go");
                }
            }
        }
    }
    let body = https_get("proxy.golang.org", &format!("/{escaped}/@latest"))?;
    let v = serde_json::from_str::<Value>(&body).map_err(|e| format!("go: json: {e}"))?;
    let ver = v
        .get("Version")
        .and_then(|x| x.as_str())
        .ok_or("go: no Version")?
        .to_string();
    Ok((ver, go_repo(module), "public".to_string()))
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
    const MARKERS: &[&str] = &["-alpha", "-beta", "-rc", "-snapshot", "-preview", "-dev"];
    if MARKERS.iter().any(|m| l.contains(m)) {
        return true;
    }
    // `-ea` must end the version or be followed by a digit/dot/dash, so
    // "1.0-ea" / "1.0-ea2" count but "1.0-earth" does not.
    if let Some(idx) = l.find("-ea") {
        return l[idx + 3..]
            .chars()
            .next()
            .is_none_or(|c| c.is_ascii_digit() || c == '.' || c == '-');
    }
    false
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

fn maven_latest(body: &str) -> Option<String> {
    let mut all: Vec<String> = Vec::new();
    let mut rest = body;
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
        .filter(|v| !is_prerelease(v) && v.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .cloned()
        .collect();
    max_version(stable.iter())
        .or_else(|| xml_tag(body, "release"))
        .or_else(|| xml_tag(body, "latest"))
        .or_else(|| max_version(all.iter()))
}

/// Public Maven repositories to try, in order, for a coordinate.
///
/// Maven Central is the default. AndroidX and Google's Android artifacts are
/// published to Google's repository only, and Gradle plugin markers live in the
/// plugin portal.
fn maven_public_repos(group: &str, artifact: &str) -> Vec<&'static str> {
    let mut repos = vec!["https://repo1.maven.org/maven2"];
    if group.starts_with("androidx.")
        || group.starts_with("com.android.")
        || group.starts_with("com.google.android.")
        || group.starts_with("com.google.firebase")
        || group.starts_with("com.google.gms")
    {
        repos.push("https://dl.google.com/dl/android/maven2");
    }
    if artifact.ends_with(".gradle.plugin")
        || group.ends_with(".gradle")
        || group.ends_with(".gradle.plugin")
    {
        repos.push("https://plugins.gradle.org/m2");
    }
    repos
}

fn maven(name: &str) -> Result<Hit, String> {
    let Some((group, artifact)) = name.split_once(':') else {
        return Err(format!("maven: bad coordinate {name}"));
    };
    let path = format!(
        "/{}/{}/maven-metadata.xml",
        group.replace('.', "/"),
        artifact
    );
    if let Some(base) = live_mirror("maven") {
        let url = format!("{}{path}", base.trim_end_matches('/'));
        match get_url(&url) {
            Ok(body) => {
                if let Some(latest) = maven_latest(&body) {
                    return Ok((latest, None, format!("mirror:{base}")));
                }
            }
            Err(e) => {
                if breaks_mirror(&e) {
                    mark_mirror_dead("maven");
                }
            }
        }
    }
    let mut last_error = format!("maven: no version for {name}");
    for base in maven_public_repos(group, artifact) {
        match get_url(&format!("{base}{path}")) {
            Ok(body) => {
                if let Some(latest) = maven_latest(&body) {
                    return Ok((latest, None, "public".to_string()));
                }
            }
            Err(e) => last_error = e,
        }
    }
    Err(last_error)
}

fn composer(name: &str) -> Result<Hit, String> {
    let v = json("repo.packagist.org", &format!("/p2/{name}.json"))?;
    let list = v
        .get("packages")
        .and_then(|p| p.get(name))
        .and_then(|x| x.as_array())
        .ok_or("packagist: no package")?;
    for entry in list {
        if let Some(ver) = entry.get("version").and_then(|x| x.as_str())
            && !ver.to_lowercase().contains("dev")
        {
            let repo = entry
                .get("source")
                .and_then(|s| s.get("url"))
                .and_then(|x| x.as_str())
                .map(String::from);
            return Ok((
                ver.trim_start_matches('v').to_string(),
                repo,
                "public".to_string(),
            ));
        }
    }
    Err("packagist: no stable version".into())
}

fn parse_nuget(v: &Value) -> Result<(String, Option<String>), String> {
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

fn nuget(name: &str) -> Result<Hit, String> {
    let path = format!("/v3-flatcontainer/{}/index.json", name.to_lowercase());
    if let Some(base) = live_mirror("nuget") {
        let url = format!("{}{path}", base.trim_end_matches('/'));
        match json_url(&url) {
            Ok(v) => {
                let (ver, repo) = parse_nuget(&v)?;
                return Ok((ver, repo, format!("mirror:{base}")));
            }
            Err(e) => {
                if breaks_mirror(&e) {
                    mark_mirror_dead("nuget");
                }
            }
        }
    }
    let v = json("api.nuget.org", &path)?;
    let (ver, repo) = parse_nuget(&v)?;
    Ok((ver, repo, "public".to_string()))
}

fn parse_rubygems(v: &Value) -> Result<(String, Option<String>), String> {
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

fn rubygems(name: &str) -> Result<Hit, String> {
    let path = format!("/api/v1/versions/{name}.json");
    if let Some(base) = live_mirror("ruby") {
        let url = format!("{}{path}", base.trim_end_matches('/'));
        match json_url(&url) {
            Ok(v) => {
                let (ver, repo) = parse_rubygems(&v)?;
                return Ok((ver, repo, format!("mirror:{base}")));
            }
            Err(e) => {
                if breaks_mirror(&e) {
                    mark_mirror_dead("ruby");
                }
            }
        }
    }
    let v = json("rubygems.org", &path)?;
    let (ver, repo) = parse_rubygems(&v)?;
    Ok((ver, repo, "public".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(v: &str) -> Value {
        serde_json::from_str(v).unwrap()
    }

    #[test]
    fn npm_manifest_gives_version_and_repository() {
        let v = json(
            r#"{"version":"8.4.2","repository":{"type":"git","url":"git+https://github.com/vitejs/vite.git"}}"#,
        );
        assert_eq!(
            parse_npm_manifest(&v).unwrap(),
            (
                "8.4.2".to_string(),
                Some("git+https://github.com/vitejs/vite.git".to_string())
            )
        );
    }

    #[test]
    fn npm_manifest_accepts_a_string_repository_and_rejects_no_version() {
        let v = json(r#"{"version":"1.0.0","repository":"github.com/a/b"}"#);
        assert_eq!(
            parse_npm_manifest(&v).unwrap(),
            ("1.0.0".to_string(), Some("github.com/a/b".to_string()))
        );
        assert!(parse_npm_manifest(&json(r#"{"name":"x"}"#)).is_err());
    }

    #[test]
    fn packument_fallback_still_parses_dist_tags() {
        let v = json(r#"{"dist-tags":{"latest":"2.0.0"},"repository":"https://github.com/a/b"}"#);
        assert_eq!(
            parse_npm(&v).unwrap(),
            (
                "2.0.0".to_string(),
                Some("https://github.com/a/b".to_string())
            )
        );
    }

    #[test]
    fn unpublished_npm_name_is_not_an_error() {
        // What the registry returns for a registered name with no releases.
        assert_eq!(
            parse_npm(&json(r#"{"name":"react-dom-builtin","versions":{}}"#)),
            Err(NOT_PUBLISHED.to_string())
        );
        assert_eq!(
            parse_npm_manifest(&json(r#"{"error":"Not found"}"#)),
            Err(NOT_PUBLISHED.to_string())
        );
    }

    #[test]
    fn broken_npm_responses_stay_errors() {
        // A 200 with published versions but no `latest` tag is a broken
        // packument, not an unpublished package.
        let missing_tag = json(r#"{"name":"x","versions":{"1.0.0":{}}}"#);
        let err = parse_npm(&missing_tag).unwrap_err();
        assert_ne!(err, NOT_PUBLISHED, "{err}");

        let malformed = json(r#"[1,2,3]"#);
        assert!(parse_npm(&malformed).is_err());
        assert_ne!(parse_npm(&malformed).unwrap_err(), NOT_PUBLISHED);

        let empty = json(r#"{"foo":1}"#);
        assert_ne!(parse_npm(&empty).unwrap_err(), NOT_PUBLISHED);
    }

    #[test]
    fn maven_repos_add_google_for_android_artifacts() {
        assert_eq!(
            maven_public_repos("androidx.appcompat", "appcompat"),
            vec![
                "https://repo1.maven.org/maven2",
                "https://dl.google.com/dl/android/maven2"
            ]
        );
        assert!(
            maven_public_repos(
                "com.android.application",
                "com.android.application.gradle.plugin"
            )
            .contains(&"https://dl.google.com/dl/android/maven2")
        );
    }

    #[test]
    fn maven_repos_add_the_plugin_portal_for_markers() {
        let repos = maven_public_repos(
            "org.jlleitschuh.gradle",
            "org.jlleitschuh.gradle.ktlint.gradle.plugin",
        );
        assert_eq!(repos.last(), Some(&"https://plugins.gradle.org/m2"));
        // The ktlint classpath artifact lives in the portal, not Central.
        let repos = maven_public_repos("org.jlleitschuh.gradle", "ktlint-gradle");
        assert_eq!(repos.last(), Some(&"https://plugins.gradle.org/m2"));
    }

    #[test]
    fn maven_repos_stay_on_central_for_plain_coordinates() {
        assert_eq!(
            maven_public_repos("com.google.guava", "guava"),
            vec!["https://repo1.maven.org/maven2"]
        );
    }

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
    fn sparse_path_non_ascii_does_not_panic() {
        // Not a valid crate name, but must not panic on a byte slice.
        assert_eq!(sparse_path("\u{20ac}\u{20ac}"), "\u{20ac}\u{20ac}");
    }

    #[test]
    fn prerelease_detection() {
        assert!(is_prerelease("3.0.0-beta3"));
        assert!(is_prerelease("1.0.0-RC1"));
        assert!(is_prerelease("2.0.0-SNAPSHOT"));
        assert!(is_prerelease("1.0-ea"));
        assert!(is_prerelease("1.0-ea2"));
        assert!(!is_prerelease("1.0-earth"));
        assert!(!is_prerelease("33.8.0-jre"));
        assert!(!is_prerelease("2.26.1"));
    }

    #[test]
    fn version_ordering() {
        assert!(version_gt("2.0.0", "1.9.9"));
        assert!(version_gt("1.0.1", "1.0.0"));
        assert!(!version_gt("1.0.0", "1.0.0"));
        assert!(!version_gt("0.9.0", "1.0.0"));
        // non-semver falls back to a segment compare
        assert!(version_gt("b", "a"));
        // Maven versions semver rejects still order numerically
        assert!(version_gt("4.12", "4.9"));
        assert!(version_gt("3.51.3.0", "3.8.9.1"));
        assert!(!version_gt("1.9.kotlin12", "1.13.17"));
        assert!(version_gt("1.13.17", "1.9.kotlin12"));
        // a prerelease pin must not look like a downgrade target
        assert!(!version_gt("1.9.0", "2.0.0-rc.1"));
        assert!(version_gt("2.0.0", "2.0.0-rc.1"));
    }

    #[test]
    fn max_version_picks_highest() {
        let v = [
            "1.2.0".to_string(),
            "1.10.0".to_string(),
            "1.3.5".to_string(),
        ];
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

    #[test]
    fn maven_latest_prefers_highest_stable() {
        let body = "<metadata><versioning><versions>\
            <version>1.9.0</version>\
            <version>1.10.0</version>\
            <version>2.0.0-SNAPSHOT</version>\
            </versions><release>1.10.0</release></versioning></metadata>";
        assert_eq!(maven_latest(body).as_deref(), Some("1.10.0"));
    }

    #[test]
    fn cache_source_keys_default_to_public() {
        assert_eq!(public_key("cargo"), "crates.io");
        assert_eq!(public_key("npm"), "public");
        // No mirror is configured in tests.
        assert_eq!(source_key("npm"), "public");
        assert_eq!(source_key("cargo"), "crates.io");
    }

    #[test]
    fn mirror_circuit_breaker_flags_ecosystem() {
        assert!(mirror_alive("test-eco"));
        mark_mirror_dead("test-eco");
        assert!(!mirror_alive("test-eco"));
        assert!(live_mirror("test-eco").is_none());
        // Other ecosystems are unaffected.
        assert!(mirror_alive("npm"));
    }

    #[test]
    fn only_transport_failures_break_the_mirror() {
        // Network layer: the mirror is unreachable.
        assert!(breaks_mirror("connect nexus.corp:443: connection refused"));
        assert!(breaks_mirror("read: timed out"));
        // The mirror answered: it is alive, so the breaker stays closed even
        // for 5xx or for a package it does not host.
        assert!(!breaks_mirror("http  error: HTTP/1.1 404 Not Found"));
        assert!(!breaks_mirror("http error: HTTP/1.1 401 Unauthorized"));
        assert!(!breaks_mirror(
            "http error: HTTP/1.1 503 Service Unavailable"
        ));
        assert!(!breaks_mirror("npm: no latest"));
    }

    #[test]
    fn only_definitive_missing_answers_are_negatively_cached() {
        // 404/410 are authoritative "not here" answers.
        assert!(is_not_found("http error: 404"));
        assert!(is_not_found("http error: 4100"));
        // Server/transport failures must never be remembered as "missing".
        assert!(!is_not_found("http error: 503"));
        assert!(!is_not_found("read: timed out"));
        assert!(!is_not_found("json: bad"));
        assert_eq!(
            negative_key("public", "cargo", "Serde"),
            "registry:public:cargo:serde"
        );
    }
}
