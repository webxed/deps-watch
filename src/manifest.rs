//! Manifest discovery and parsing for nine ecosystems.

use crate::model::Dep;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

const SKIP_DIRS: &[&str] = &[
    "target",
    ".delta",
    "node_modules",
    ".git",
    ".venv",
    "__pycache__",
    "vendor",
    ".agents",
    ".codegraph",
    ".pytest_cache",
    ".ruff_cache",
    "dist",
    ".tmptest",
];

/// Skip manifests/lockfiles larger than this; a hostile or generated file must
/// not exhaust memory before it is even parsed.
const MAX_MANIFEST_BYTES: u64 = 8 * 1024 * 1024;

type LockMap = HashMap<PathBuf, HashMap<String, String>>;

/// Cargo lockfiles can list several versions of one crate (a project that pins
/// two majors), so the cargo map keeps every version per name.
type CargoLockMap = HashMap<PathBuf, HashMap<String, Vec<String>>>;

fn skipped(p: &Path) -> bool {
    p.components().any(|c| match c {
        Component::Normal(n) => {
            let s = n.to_string_lossy();
            SKIP_DIRS.iter().any(|x| *x == s.as_ref())
        }
        _ => false,
    })
}

fn discover(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if !skipped(&path) {
                    stack.push(path);
                }
            } else if ft.is_file() {
                // Defensive size cap: skip huge files before any parser reads
                // them into memory. Metadata errors keep the file.
                let too_big = e
                    .metadata()
                    .map(|m| m.len() > MAX_MANIFEST_BYTES)
                    .unwrap_or(false);
                if !too_big {
                    out.push(path);
                }
            }
        }
    }
    out
}

fn owner_lock<K>(file: &Path, lock_name: &str, locks: &HashMap<PathBuf, K>) -> Option<PathBuf> {
    let mut dir = file.parent()?;
    loop {
        let cand = dir.join(lock_name);
        if locks.contains_key(&cand) {
            return Some(cand);
        }
        dir = dir.parent()?;
    }
}

fn parse_version(s: &str) -> Option<String> {
    let t = s.trim().trim_start_matches(|c: char| "^~>=< !".contains(c));
    let start = t.find(|c: char| c.is_ascii_digit())?;
    let rest = &t[start..];
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(rest.len());
    if end == 0 {
        None
    } else {
        Some(rest[..end].to_string())
    }
}

// ---- lock collectors ------------------------------------------------------

fn collect_cargo_locks(files: &[PathBuf]) -> CargoLockMap {
    let mut map = CargoLockMap::new();
    for f in files {
        if f.file_name().map(|n| n != "Cargo.lock").unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(v) = toml::from_str::<toml::Value>(&text) else {
            continue;
        };
        let mut resolved: HashMap<String, Vec<String>> = HashMap::new();
        if let Some(pkgs) = v.get("package").and_then(|p| p.as_array()) {
            for p in pkgs {
                let src = p.get("source").and_then(|s| s.as_str()).unwrap_or("");
                if !src.contains("crates.io") {
                    continue;
                }
                if let (Some(n), Some(ver)) = (
                    p.get("name").and_then(|x| x.as_str()),
                    p.get("version").and_then(|x| x.as_str()),
                ) {
                    resolved
                        .entry(n.to_string())
                        .or_default()
                        .push(ver.to_string());
                }
            }
        }
        map.insert(f.clone(), resolved);
    }
    map
}

fn collect_npm_locks(files: &[PathBuf]) -> LockMap {
    let mut map = LockMap::new();
    for f in files {
        if f.file_name()
            .map(|n| n != "package-lock.json")
            .unwrap_or(true)
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let mut resolved = HashMap::new();
        if let Some(pkgs) = v.get("packages").and_then(|p| p.as_object()) {
            for (key, meta) in pkgs {
                let Some(rest) = key.strip_prefix("node_modules/") else {
                    continue;
                };
                if rest.contains("/node_modules/") {
                    continue;
                }
                if let Some(ver) = meta.get("version").and_then(|x| x.as_str()) {
                    resolved.insert(rest.to_string(), ver.to_string());
                }
            }
        }
        if let Some(deps) = v.get("dependencies").and_then(|d| d.as_object()) {
            for (name, meta) in deps {
                if let Some(ver) = meta.get("version").and_then(|x| x.as_str()) {
                    resolved
                        .entry(name.clone())
                        .or_insert_with(|| ver.to_string());
                }
            }
        }
        map.insert(f.clone(), resolved);
    }
    map
}

fn collect_npm_dev(files: &[PathBuf]) -> HashMap<PathBuf, HashMap<String, bool>> {
    let mut map: HashMap<PathBuf, HashMap<String, bool>> = HashMap::new();
    for f in files {
        if f.file_name()
            .map(|n| n != "package-lock.json")
            .unwrap_or(true)
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let mut roles: HashMap<String, bool> = HashMap::new();
        {
            let mut note = |name: String, dev: bool| {
                roles
                    .entry(name)
                    .and_modify(|d| *d = *d && dev)
                    .or_insert(dev);
            };
            if let Some(pkgs) = v.get("packages").and_then(|p| p.as_object()) {
                for (key, meta) in pkgs {
                    let Some(rest) = key.strip_prefix("node_modules/") else {
                        continue;
                    };
                    let name = rest.rsplit("/node_modules/").next().unwrap_or(rest);
                    let dev = meta.get("dev").and_then(|x| x.as_bool()).unwrap_or(false);
                    note(name.to_string(), dev);
                }
            }
            if let Some(deps) = v.get("dependencies").and_then(|d| d.as_object()) {
                for (name, meta) in deps {
                    let dev = meta.get("dev").and_then(|x| x.as_bool()).unwrap_or(false);
                    note(name.clone(), dev);
                }
            }
        }
        map.insert(f.clone(), roles);
    }
    map
}

/// Alias → real package name from `package-lock.json` (v2/v3). npm writes a
/// `name` field on a `node_modules/<alias>` entry only when the package is an
/// alias, so this maps the local key back to the real registry name.
fn collect_npm_aliases(files: &[PathBuf]) -> HashMap<PathBuf, HashMap<String, String>> {
    let mut map: HashMap<PathBuf, HashMap<String, String>> = HashMap::new();
    for f in files {
        if f.file_name()
            .map(|n| n != "package-lock.json")
            .unwrap_or(true)
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let mut aliases: HashMap<String, String> = HashMap::new();
        if let Some(pkgs) = v.get("packages").and_then(|p| p.as_object()) {
            for (key, meta) in pkgs {
                let Some(rest) = key.strip_prefix("node_modules/") else {
                    continue;
                };
                let base = rest.rsplit("/node_modules/").next().unwrap_or(rest);
                if let Some(real) = meta.get("name").and_then(|x| x.as_str())
                    && real != base
                {
                    aliases.insert(base.to_string(), real.to_string());
                }
            }
        }
        map.insert(f.clone(), aliases);
    }
    map
}

fn collect_composer_locks(files: &[PathBuf]) -> LockMap {
    let mut map = LockMap::new();
    for f in files {
        if f.file_name().map(|n| n != "composer.lock").unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let mut resolved = HashMap::new();
        for key in ["packages", "packages-dev"] {
            if let Some(arr) = v.get(key).and_then(|a| a.as_array()) {
                for entry in arr {
                    if let (Some(n), Some(ver)) = (
                        entry.get("name").and_then(|x| x.as_str()),
                        entry.get("version").and_then(|x| x.as_str()),
                    ) {
                        resolved.insert(n.to_string(), ver.trim_start_matches('v').to_string());
                    }
                }
            }
        }
        map.insert(f.clone(), resolved);
    }
    map
}

fn collect_nuget_locks(files: &[PathBuf]) -> LockMap {
    let mut map = LockMap::new();
    for f in files {
        if f.file_name()
            .map(|n| n != "packages.lock.json")
            .unwrap_or(true)
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let mut resolved = HashMap::new();
        if let Some(deps) = v.get("dependencies").and_then(|d| d.as_object()) {
            for pkgs in deps.values() {
                if let Some(pkgs) = pkgs.as_object() {
                    for (name, meta) in pkgs {
                        if let Some(ver) = meta.get("resolved").and_then(|x| x.as_str()) {
                            resolved.insert(name.clone(), ver.to_string());
                        }
                    }
                }
            }
        }
        map.insert(f.clone(), resolved);
    }
    map
}

fn collect_gem_locks(files: &[PathBuf]) -> LockMap {
    let mut map = LockMap::new();
    for f in files {
        if f.file_name().map(|n| n != "Gemfile.lock").unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let mut resolved = HashMap::new();
        let mut in_specs = false;
        for raw in text.lines() {
            if raw.trim() == "specs:" {
                in_specs = true;
                continue;
            }
            if !in_specs {
                continue;
            }
            if !raw.starts_with("    ") {
                in_specs = false;
                continue;
            }
            if raw.starts_with("      ") {
                continue;
            }
            let rest = raw.trim_start_matches(' ');
            if let Some((name, ver)) = rest.split_once(" (") {
                resolved.insert(name.to_string(), ver.trim_end_matches(')').to_string());
            }
        }
        map.insert(f.clone(), resolved);
    }
    map
}

fn collect_props(files: &[PathBuf]) -> LockMap {
    let mut map = LockMap::new();
    for f in files {
        if f.file_name()
            .map(|n| n != "Directory.Packages.props")
            .unwrap_or(true)
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let mut versions = HashMap::new();
        for line in text.lines() {
            let Some(rest) = line.trim().strip_prefix("<PackageVersion") else {
                continue;
            };
            if let (Some(n), Some(v)) =
                (extract_attr(rest, "Include"), extract_attr(rest, "Version"))
            {
                versions.insert(n.to_string(), v.to_string());
            }
        }
        map.insert(f.clone(), versions);
    }
    map
}

fn collect_go_sums(files: &[PathBuf]) -> LockMap {
    let mut map = LockMap::new();
    for f in files {
        if f.file_name().map(|n| n != "go.sum").unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let mut resolved = HashMap::new();
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 2 {
                continue;
            }
            let ver = parts[1];
            if ver.ends_with("/go.mod") {
                continue;
            }
            resolved.insert(parts[0].to_string(), ver.to_string());
        }
        map.insert(f.clone(), resolved);
    }
    map
}

// ---- manifest parsers -----------------------------------------------------

/// Pick the locked version that satisfies the manifest requirement `req` (a
/// semver range). Returns `None` when no locked version matches, so a stale
/// requirement is not silently reported as some other version.
fn resolve_locked(versions: &[String], req: &str) -> Option<String> {
    let range = semver::VersionReq::parse(req).ok()?;
    versions.iter().find_map(|v| {
        semver::Version::parse(v)
            .ok()
            .filter(|ver| range.matches(ver))
            .map(|_| v.clone())
    })
}

fn cargo_deps(f: &Path, locks: &CargoLockMap) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let Ok(v) = toml::from_str::<toml::Value>(&text) else {
        return vec![];
    };
    let lock = owner_lock(f, "Cargo.lock", locks);
    let mut deps = Vec::new();
    let mut sections: Vec<(Option<bool>, toml::Table)> = Vec::new();
    for (key, dev) in [
        ("dependencies", Some(false)),
        ("dev-dependencies", Some(true)),
        ("build-dependencies", None),
    ] {
        if let Some(t) = v.get(key).and_then(|x| x.as_table()) {
            sections.push((dev, t.clone()));
        }
    }
    if let Some(t) = v
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .and_then(|x| x.as_table())
    {
        sections.push((Some(false), t.clone()));
    }
    // `[target.'cfg(...)'.dependencies]` and its dev/build siblings are real
    // dependencies too; their role matches the root sections.
    if let Some(targets) = v.get("target").and_then(|x| x.as_table()) {
        for target in targets.values() {
            for (key, dev) in [
                ("dependencies", Some(false)),
                ("dev-dependencies", Some(true)),
                ("build-dependencies", None),
            ] {
                if let Some(t) = target.get(key).and_then(|x| x.as_table()) {
                    sections.push((dev, t.clone()));
                }
            }
        }
    }
    for (dev, sec) in sections {
        for (name, spec) in sec {
            // A renamed dependency (`alias = { package = "real", ... }`): the
            // registry name is `package`, the local key is only a label. The
            // lockfile also keys the entry by the real name.
            let mut real = name.clone();
            let ver = match spec {
                toml::Value::String(s) => s.clone(),
                toml::Value::Table(t) => {
                    if t.contains_key("path")
                        || t.contains_key("git")
                        || t.get("workspace").and_then(|x| x.as_bool()) == Some(true)
                    {
                        continue;
                    }
                    if let Some(pkg) = t.get("package").and_then(|x| x.as_str()) {
                        real = pkg.to_string();
                    }
                    t.get("version")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string()
                }
                _ => continue,
            };
            let Some(vm) = parse_version(&ver) else {
                continue;
            };
            let alias = if real != name {
                Some(name.clone())
            } else {
                None
            };
            let mut d = Dep {
                ecosystem: "cargo",
                name: real.clone(),
                current: vm,
                file: f.display().to_string(),
                indirect: false,
                dev,
                alias,
            };
            if let Some(l) = &lock
                && let Some(versions) = locks.get(l).and_then(|m| m.get(&real))
                && let Some(rv) = resolve_locked(versions, &ver)
            {
                d.current = rv;
            }
            deps.push(d);
        }
    }
    deps
}

fn requirements_deps(f: &Path) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let mut deps = Vec::new();
    for line in text.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') || s.starts_with('-') {
            continue;
        }
        if let Some((name, ver)) = parse_req(s) {
            deps.push(Dep {
                ecosystem: "pypi",
                name,
                current: ver,
                file: f.display().to_string(),
                indirect: false,
                dev: None,
                alias: None,
            });
        }
    }
    deps
}

fn pyproject_deps(f: &Path) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let Ok(v) = toml::from_str::<toml::Value>(&text) else {
        return vec![];
    };
    let Some(project) = v.get("project") else {
        return vec![];
    };
    let mut deps = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let sections = [
        (Some(false), project.get("dependencies")),
        (
            None,
            project
                .get("optional-dependencies")
                .and_then(|o| o.get("default")),
        ),
    ];
    for (dev, section) in sections {
        let Some(section) = section else { continue };
        let Some(list) = section.as_array() else {
            continue;
        };
        for dep in list {
            let Some(s) = dep.as_str() else { continue };
            if let Some((name, ver)) = parse_req(s)
                && seen.insert(name.to_ascii_lowercase())
            {
                deps.push(Dep {
                    ecosystem: "pypi",
                    name,
                    current: ver,
                    file: f.display().to_string(),
                    indirect: false,
                    dev,
                    alias: None,
                });
            }
        }
    }
    deps
}

/// Parse a PEP 508 requirement into `(name, version)`.
///
/// Supports extras (`pkg[extra]`), environment markers (`; python_version...`)
/// and PEP 440 specifiers. An exact pin (`==`, `===`, `~=`) wins; otherwise the
/// first lower bound (`>=`, `>`) is used — the version a resolver installs at
/// minimum. Requirements with no version at all (bare names, URL dependencies,
/// upper bounds only) are skipped because a bump cannot be computed.
fn parse_req(s: &str) -> Option<(String, String)> {
    let s = s.split(';').next().unwrap_or(s);
    let s = s.split(" #").next().unwrap_or(s).trim();
    if s.is_empty() {
        return None;
    }
    let name_end = s
        .find(|c: char| {
            c == '['
                || c == '('
                || c.is_whitespace()
                || matches!(c, '<' | '>' | '=' | '!' | '~' | '@')
        })
        .unwrap_or(s.len());
    let name = s[..name_end].trim();
    if name.is_empty() {
        return None;
    }
    let rest = &s[name_end..];
    let ver = pinned_version(rest).or_else(|| lower_bound(rest))?;
    Some((name.to_string(), ver))
}

/// Split a requirement tail into individual specifier clauses.
fn specifier_parts(rest: &str) -> Vec<&str> {
    let rest = rest.trim_start();
    let rest = match rest.strip_prefix('[') {
        Some(tail) => tail.find(']').map(|i| &tail[i + 1..]).unwrap_or(rest),
        None => rest,
    };
    rest.trim_start_matches(|c: char| c == '(' || c.is_whitespace())
        .split(',')
        .map(str::trim)
        .collect()
}

fn clean_version(v: &str) -> Option<String> {
    let v = v.trim().trim_matches(['(', ')']);
    let v = v.strip_suffix(".*").unwrap_or(v);
    let v = v
        .split(|c: char| c.is_whitespace() || c == ';' || c == '#')
        .next()
        .unwrap_or("");
    match v.chars().next() {
        Some(c) if c.is_ascii_digit() => Some(v.to_string()),
        _ => None,
    }
}

fn pinned_version(rest: &str) -> Option<String> {
    for part in specifier_parts(rest) {
        for op in ["===", "==", "~="] {
            if let Some(v) = part.strip_prefix(op)
                && let Some(v) = clean_version(v)
            {
                return Some(v);
            }
        }
    }
    None
}

fn lower_bound(rest: &str) -> Option<String> {
    for part in specifier_parts(rest) {
        for op in [">=", ">"] {
            if let Some(v) = part.strip_prefix(op)
                && let Some(v) = clean_version(v)
            {
                return Some(v);
            }
        }
    }
    None
}

fn pubspec_deps(f: &Path) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let Ok(docs) = yaml_rust2::YamlLoader::load_from_str(&text) else {
        return vec![];
    };
    let Some(doc) = docs.first() else {
        return vec![];
    };
    let mut deps = Vec::new();
    for (section, dev) in [
        ("dependencies", Some(false)),
        ("dev_dependencies", Some(true)),
    ] {
        let key = yaml_rust2::Yaml::String(section.to_string());
        let Some(map) = doc
            .as_hash()
            .and_then(|m| m.get(&key))
            .and_then(|d| d.as_hash())
        else {
            continue;
        };
        for (k, val) in map {
            let Some(name) = k.as_str() else { continue };
            if name == "flutter" {
                continue;
            }
            let Some(spec) = val.as_str() else { continue };
            if let Some(ver) = parse_version(spec) {
                deps.push(Dep {
                    ecosystem: "pub",
                    name: name.to_string(),
                    current: ver,
                    file: f.display().to_string(),
                    indirect: false,
                    dev,
                    alias: None,
                });
            }
        }
    }
    deps
}

/// Split an npm alias spec `npm:<real>@<range>` into `(real, range)`. A plain
/// spec returns `(None, spec)`. Split on the last `@` so scoped names
/// (`@scope/name@1.0.0`) work.
fn parse_npm_alias(spec: &str) -> (Option<String>, &str) {
    let Some(rest) = spec.strip_prefix("npm:") else {
        return (None, spec);
    };
    match rest.rsplit_once('@') {
        Some((real, range)) if !real.is_empty() => (Some(real.to_string()), range),
        _ => (Some(rest.to_string()), ""),
    }
}

fn package_json_deps(f: &Path, locks: &LockMap) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return vec![];
    };
    let lock = owner_lock(f, "package-lock.json", locks);
    let mut deps = Vec::new();
    for (sec, dev) in [
        ("dependencies", Some(false)),
        ("devDependencies", Some(true)),
    ] {
        if let Some(map) = v.get(sec).and_then(|m| m.as_object()) {
            for (name, spec) in map {
                let Some(spec) = spec.as_str() else { continue };
                if is_local_spec(spec) {
                    continue;
                }
                let (real, range) = parse_npm_alias(spec);
                let Some(ver) = parse_version(range) else {
                    continue;
                };
                let (pkg, alias) = match real {
                    Some(r) => (r, Some(name.clone())),
                    None => (name.clone(), None),
                };
                let mut d = Dep {
                    ecosystem: "npm",
                    name: pkg,
                    current: ver,
                    file: f.display().to_string(),
                    indirect: false,
                    dev,
                    alias,
                };
                // package-lock keys an alias by its local name, so resolve the
                // version through `name` (the alias), not the real package.
                if let Some(l) = &lock
                    && let Some(rv) = locks.get(l).and_then(|m| m.get(name))
                {
                    d.current = rv.clone();
                }
                deps.push(d);
            }
        }
    }
    deps
}

fn go_mod_deps(f: &Path) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let mut deps = Vec::new();
    let mut in_req = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line.starts_with("require (") || line.starts_with("require(") {
            in_req = true;
            continue;
        }
        if in_req && line == ")" {
            in_req = false;
            continue;
        }
        let (name, ver) = if in_req {
            let mut it = line.split_whitespace();
            match (it.next(), it.next()) {
                (Some(n), Some(v)) => (n, v),
                _ => continue,
            }
        } else if let Some(rest) = line.strip_prefix("require ") {
            let mut it = rest.split_whitespace();
            match (it.next(), it.next()) {
                (Some(n), Some(v)) => (n, v),
                _ => continue,
            }
        } else {
            continue;
        };
        deps.push(Dep {
            ecosystem: "go",
            name: name.to_string(),
            current: ver.to_string(),
            file: f.display().to_string(),
            indirect: line.contains("// indirect"),
            dev: None,
            alias: None,
        });
    }
    deps
}

fn composer_deps(f: &Path, locks: &LockMap) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return vec![];
    };
    let lock = owner_lock(f, "composer.lock", locks);
    let mut deps = Vec::new();
    for (sec, dev) in [("require", Some(false)), ("require-dev", Some(true))] {
        if let Some(map) = v.get(sec).and_then(|m| m.as_object()) {
            for (name, spec) in map {
                let Some(spec) = spec.as_str() else { continue };
                if name == "php" || name.starts_with("ext-") {
                    continue;
                }
                let Some(ver) = parse_version(spec) else {
                    continue;
                };
                let mut d = Dep {
                    ecosystem: "composer",
                    name: name.clone(),
                    current: ver,
                    file: f.display().to_string(),
                    indirect: false,
                    dev,
                    alias: None,
                };
                if let Some(l) = &lock
                    && let Some(rv) = locks.get(l).and_then(|m| m.get(name))
                {
                    d.current = rv.clone();
                }
                deps.push(d);
            }
        }
    }
    deps
}

fn extract_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let pat = format!("{attr}=\"");
    let start = tag.find(&pat)? + pat.len();
    let end = tag[start..].find('"')? + start;
    Some(&tag[start..end])
}

fn csproj_deps(f: &Path, locks: &LockMap, props: &LockMap) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let lock = owner_lock(f, "packages.lock.json", locks);
    let own_props = owner_lock(f, "Directory.Packages.props", props);
    let mut deps = Vec::new();
    let mut idx = 0;
    while let Some(start) = text[idx..].find("<PackageReference") {
        let abs = idx + start;
        let Some(end) = text[abs..].find('>') else {
            break;
        };
        let tag = &text[abs..abs + end + 1];
        if let Some(name) = extract_attr(tag, "Include") {
            let ver = extract_attr(tag, "Version")
                .map(|s| s.to_string())
                .or_else(|| {
                    own_props
                        .as_ref()
                        .and_then(|p| props.get(p))
                        .and_then(|m| m.get(name))
                        .cloned()
                });
            if let Some(ver) = ver {
                let mut d = Dep {
                    ecosystem: "nuget",
                    name: name.to_string(),
                    current: ver,
                    file: f.display().to_string(),
                    indirect: false,
                    dev: None,
                    alias: None,
                };
                if let Some(l) = &lock
                    && let Some(rv) = locks.get(l).and_then(|m| m.get(name))
                {
                    d.current = rv.clone();
                }
                deps.push(d);
            }
        }
        idx = abs + end + 1;
    }
    deps
}

fn take_quoted(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    let q = s.chars().next()?;
    if q != '"' && q != '\'' {
        return None;
    }
    let rest = &s[q.len_utf8()..];
    let end = rest.find(q)?;
    Some((&rest[..end], &rest[end + q.len_utf8()..]))
}

fn gemfile_deps(f: &Path, locks: &LockMap) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let lock = owner_lock(f, "Gemfile.lock", locks);
    let mut deps = Vec::new();
    for line in text.lines() {
        let s = line.trim();
        let Some(rest) = s.strip_prefix("gem ") else {
            continue;
        };
        let Some((name, after)) = take_quoted(rest) else {
            continue;
        };
        let after = after.trim_start();
        let ver = if let Some(after) = after.strip_prefix(',') {
            let Some((spec, _)) = take_quoted(after.trim_start()) else {
                continue;
            };
            parse_version(spec)
        } else {
            None
        };
        let Some(ver) = ver else { continue };
        let mut d = Dep {
            ecosystem: "ruby",
            name: name.to_string(),
            current: ver,
            file: f.display().to_string(),
            indirect: false,
            dev: None,
            alias: None,
        };
        if let Some(l) = &lock
            && let Some(rv) = locks.get(l).and_then(|m| m.get(name))
        {
            d.current = rv.clone();
        }
        deps.push(d);
    }
    deps
}

fn xml_tag<'a>(block: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let end = block[start..].find(&close)? + start;
    Some(block[start..end].trim())
}

/// Expand `${prop}` placeholders; `None` if a property is unknown.
fn resolve(props: &HashMap<String, String>, s: &str) -> Option<String> {
    let mut out = s.to_string();
    // Bounded: a self-referential property (`<a>${a}</a>`) must not hang the scan.
    for _ in 0..32 {
        let Some(start) = out.find("${") else {
            return Some(out);
        };
        let end = out[start..].find('}')? + start;
        let key = &out[start + 2..end];
        let val = props.get(key)?;
        out = format!("{}{}{}", &out[..start], val, &out[end + 1..]);
    }
    None
}

fn strip_block_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("*/") else { break };
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

fn maven_deps(pom: &Path) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(pom) else {
        return vec![];
    };

    // <properties> -> ${name} expansion table.
    let mut props: HashMap<String, String> = HashMap::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("<properties>") {
        let after = &rest[start + "<properties>".len()..];
        let Some(end) = after.find("</properties>") else {
            break;
        };
        let mut b = &after[..end];
        while let Some(lt) = b.find('<') {
            let Some(gt) = b[lt..].find('>') else { break };
            let tag = &b[lt + 1..lt + gt];
            if tag.starts_with('/') {
                b = &b[lt + gt + 1..];
                continue;
            }
            let after_open = &b[lt + gt + 1..];
            let close = format!("</{tag}>");
            let Some(ce) = after_open.find(&close) else {
                break;
            };
            props.insert(tag.to_string(), after_open[..ce].trim().to_string());
            b = &after_open[ce + close.len()..];
        }
        rest = &after[end + "</properties>".len()..];
    }

    // <dependencyManagement>: g:a -> version, stripped from the body so managed
    // entries are not reported as direct dependencies.
    let mut managed: HashMap<String, String> = HashMap::new();
    let mut body = String::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("<dependencyManagement>") {
        body.push_str(&rest[..start]);
        let after = &rest[start + "<dependencyManagement>".len()..];
        let Some(end) = after.find("</dependencyManagement>") else {
            break;
        };
        let mut r = &after[..end];
        while let Some(ds) = r.find("<dependency>") {
            let a2 = &r[ds + "<dependency>".len()..];
            let Some(de) = a2.find("</dependency>") else {
                break;
            };
            let db = &a2[..de];
            if let (Some(g), Some(a), Some(v)) = (
                xml_tag(db, "groupId"),
                xml_tag(db, "artifactId"),
                xml_tag(db, "version"),
            ) && let (Some(g), Some(a), Some(v)) =
                (resolve(&props, g), resolve(&props, a), resolve(&props, v))
            {
                managed.insert(format!("{g}:{a}"), v);
            }
            r = &r[ds + "<dependency>".len()..];
        }
        rest = &after[end + "</dependencyManagement>".len()..];
    }
    body.push_str(rest);

    let mut deps = Vec::new();
    let mut rest = body.as_str();
    while let Some(start) = rest.find("<dependency>") {
        let after = &rest[start + "<dependency>".len()..];
        let Some(end) = after.find("</dependency>") else {
            break;
        };
        let block = &after[..end];
        if let (Some(g), Some(a)) = (xml_tag(block, "groupId"), xml_tag(block, "artifactId"))
            && let (Some(g), Some(a)) = (resolve(&props, g), resolve(&props, a))
        {
            let v = xml_tag(block, "version")
                .and_then(|v| resolve(&props, v))
                .or_else(|| managed.get(&format!("{g}:{a}")).cloned());
            if let Some(v) = v {
                deps.push(Dep {
                    ecosystem: "maven",
                    name: format!("{g}:{a}"),
                    current: v,
                    file: pom.display().to_string(),
                    indirect: false,
                    dev: Some(block.contains("<scope>test</scope>")),
                    alias: None,
                });
            }
        }
        rest = &rest[start + "<dependency>".len()..];
    }
    deps
}

fn parse_ga_v(s: &str) -> Option<(String, String, String)> {
    if s.contains("${") || s.contains('+') {
        return None;
    }
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let (g, a, v) = (parts[0].trim(), parts[1].trim(), parts[2].trim());
    if g.is_empty() || a.is_empty() || v.is_empty() {
        return None;
    }
    if !v.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((g.to_string(), a.to_string(), v.to_string()))
}

fn gradle_deps(build: &Path) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(build) else {
        return vec![];
    };
    let mut deps = Vec::new();
    for line in strip_block_comments(&text).lines() {
        let s = line.trim();
        if s.starts_with("//") {
            continue;
        }
        let mut rest = s;
        while let Some(qi) = rest.find(['"', '\'']) {
            let qc = rest[qi..].chars().next().unwrap();
            let after = &rest[qi + 1..];
            let Some(end) = after.find(qc) else {
                break;
            };
            if let Some((g, a, v)) = parse_ga_v(&after[..end]) {
                deps.push(Dep {
                    ecosystem: "maven",
                    name: format!("{g}:{a}"),
                    current: v,
                    file: build.display().to_string(),
                    indirect: false,
                    dev: None,
                    alias: None,
                });
            }
            rest = &after[end + 1..];
        }
    }
    deps
}

/// A resolved Gradle version catalog (`gradle/libs.versions.toml`).
///
/// Aliases are stored the way accessors spell them: dashes, underscores and
/// dots all collapse to dots (`androidx-appcompat` -> `androidx.appcompat`), so
/// a reference such as `libs.androidx.appcompat` can be looked up verbatim.
#[derive(Debug, Default)]
struct Catalog {
    /// Accessor -> `(group, artifact, version)`.
    libs: HashMap<String, (String, String, String)>,
    /// Accessor -> `(plugin id, version)`.
    plugins: HashMap<String, (String, String)>,
    /// Bundle accessor -> member accessors.
    bundles: HashMap<String, Vec<String>>,
}

/// Accessor spelling of a catalog alias.
fn accessor(alias: &str) -> String {
    alias.replace(['-', '_'], ".")
}

/// An exact version: dynamic (`1.+`), templated (`${...}`) and range (`[1,2)`)
/// forms cannot be compared with a registry, so they are dropped.
fn plain_version(v: &str) -> Option<String> {
    let v = v.trim();
    if !v.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        return None;
    }
    if v.contains(['+', '$', '[', ']', '(', ')', ',', '*']) || v.contains(char::is_whitespace) {
        return None;
    }
    Some(v.to_string())
}

/// Exact version of a catalog entry (`version`, `version.ref`, `strictly`).
fn catalog_version(entry: &toml::Value, versions: Option<&toml::Table>) -> Option<String> {
    let t = entry.as_table()?;
    let v = t.get("version")?;
    if let Some(s) = v.as_str() {
        return plain_version(s);
    }
    let vt = v.as_table()?;
    if let Some(r) = vt.get("ref").and_then(|x| x.as_str()) {
        return versions
            .and_then(|m| m.get(r))
            .and_then(|x| x.as_str())
            .and_then(plain_version);
    }
    vt.get("strictly")
        .and_then(|x| x.as_str())
        .and_then(plain_version)
}

/// `(group, artifact, version)` of a `[libraries]` entry. A version-less entry
/// is BOM-managed, so it yields no comparable version.
fn catalog_lib(
    entry: &toml::Value,
    versions: Option<&toml::Table>,
) -> Option<(String, String, Option<String>)> {
    if let Some(s) = entry.as_str() {
        let parts: Vec<&str> = s.split(':').collect();
        return match parts.as_slice() {
            [g, a] => Some((g.to_string(), a.to_string(), None)),
            [g, a, v] => Some((g.to_string(), a.to_string(), plain_version(v))),
            _ => None,
        };
    }
    let t = entry.as_table()?;
    let (g, a) = if let Some(m) = t.get("module").and_then(|v| v.as_str()) {
        let (g, a) = m.split_once(':')?;
        (g.to_string(), a.to_string())
    } else {
        (
            t.get("group").and_then(|v| v.as_str())?.to_string(),
            t.get("name").and_then(|v| v.as_str())?.to_string(),
        )
    };
    Some((g, a, catalog_version(entry, versions)))
}

/// Walk `[libraries]`, descending into nested alias tables (`[libraries.foo]`).
fn walk_catalog_libs(
    prefix: &str,
    table: &toml::Table,
    versions: Option<&toml::Table>,
    out: &mut HashMap<String, (String, String, String)>,
) {
    for (key, value) in table {
        let alias = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match catalog_lib(value, versions) {
            Some((g, a, Some(v))) => {
                out.insert(accessor(&alias), (g, a, v));
            }
            Some((_, _, None)) => {}
            None => {
                if let Some(t) = value.as_table() {
                    walk_catalog_libs(&alias, t, versions, out);
                }
            }
        }
    }
}

fn parse_catalog(file: &Path) -> Option<Catalog> {
    let text = std::fs::read_to_string(file).ok()?;
    let doc: toml::Value = toml::from_str(&text).ok()?;
    let versions = doc.get("versions").and_then(|v| v.as_table());
    let mut cat = Catalog::default();

    if let Some(libs) = doc.get("libraries").and_then(|v| v.as_table()) {
        walk_catalog_libs("", libs, versions, &mut cat.libs);
    }
    if let Some(plugins) = doc.get("plugins").and_then(|v| v.as_table()) {
        for (alias, entry) in plugins {
            let Some(id) = entry.get("id").and_then(|v| v.as_str()) else {
                continue;
            };
            let Some(v) = catalog_version(entry, versions) else {
                continue;
            };
            cat.plugins.insert(accessor(alias), (id.to_string(), v));
        }
    }
    if let Some(bundles) = doc.get("bundles").and_then(|v| v.as_table()) {
        for (alias, entry) in bundles {
            let Some(items) = entry.as_array() else {
                continue;
            };
            let members = items
                .iter()
                .filter_map(|v| v.as_str())
                .map(accessor)
                .collect();
            cat.bundles.insert(accessor(alias), members);
        }
    }
    Some(cat)
}

/// Directory a catalog applies to: the project root holding `gradle/`.
fn catalog_root(file: &Path) -> &Path {
    let dir = file.parent().unwrap_or(Path::new(""));
    if dir
        .file_name()
        .is_some_and(|n| n.to_string_lossy() == "gradle")
    {
        dir.parent().unwrap_or(Path::new(""))
    } else {
        dir
    }
}

fn collect_catalogs(files: &[PathBuf]) -> Vec<(PathBuf, String, Catalog)> {
    let named = settings_catalog_names(files);
    files
        .iter()
        .filter(|f| {
            f.file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(".versions.toml"))
        })
        .filter_map(|f| {
            let name = named
                .get(&normalize_path(f))
                .cloned()
                .unwrap_or_else(|| catalog_name(f));
            parse_catalog(f).map(|c| (catalog_root(f).to_path_buf(), name, c))
        })
        .collect()
}

/// Explicit accessor name Gradle gives each catalog in `settings.gradle(.kts)`:
///
/// ```kotlin
/// versionCatalogs {
///     create("companyLibs") { from(files("gradle/shared.versions.toml")) }
/// }
/// ```
///
/// Returns catalog path (normalized) -> accessor prefix. Anything not named here
/// falls back to the filename-derived [`catalog_name`].
fn settings_catalog_names(files: &[PathBuf]) -> HashMap<PathBuf, String> {
    let mut out = HashMap::new();
    for f in files {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default();
        if name != "settings.gradle" && name != "settings.gradle.kts" {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let dir = f.parent().unwrap_or(Path::new(""));
        for (path, catalog) in settings_catalogs(&text, dir) {
            out.entry(path).or_insert(catalog);
        }
    }
    out
}

/// Pair each `create("<name>")` block with the catalog file its `from(...)`
/// points at, resolving the path relative to `settings_dir`.
fn settings_catalogs(text: &str, settings_dir: &Path) -> Vec<(PathBuf, String)> {
    let stripped = strip_block_comments(text);
    let mut cleaned = String::with_capacity(stripped.len());
    for line in stripped.lines() {
        cleaned.push_str(cut_line_comment(line));
        cleaned.push('\n');
    }

    let mut out = Vec::new();
    let mut idx = 0;
    while let Some(pos) = cleaned[idx..].find("create(") {
        let at = idx + pos;
        let after = &cleaned[at + "create(".len()..];
        let trimmed = after.trim_start();
        let Some((name, remainder)) = take_quoted(trimmed) else {
            idx = at + "create(".len();
            continue;
        };
        let remainder_off = at
            + "create(".len()
            + (after.len() - trimmed.len())
            + (trimmed.len() - remainder.len());
        let (start, stop) = balanced_block(remainder);
        if let Some(path) = first_quoted_after(&remainder[start..stop], "from(") {
            out.push((normalize_path(&settings_dir.join(path)), name.to_string()));
        }
        idx = (remainder_off + stop).max(at + "create(".len());
    }
    out
}

/// Bounds of the `{ ... }` block following a `create("name")`, or of the rest
/// of the statement when the form is `create("name").from(...)`. Stops before
/// the next `create(` so a later catalog is never paired with this one.
fn balanced_block(s: &str) -> (usize, usize) {
    let next_create = s.find("create(");
    match s.find('{') {
        Some(open) if next_create.is_none_or(|c| open < c) => {
            let mut depth = 0i32;
            for (i, c) in s[open..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return (open, open + i + 1);
                        }
                    }
                    _ => {}
                }
            }
            (open, s.len())
        }
        _ => {
            let mut end = s.find([';', '\n']).unwrap_or(s.len());
            if let Some(c) = next_create {
                end = end.min(c);
            }
            (0, end)
        }
    }
}

/// First quoted string appearing after `needle` in `s`.
fn first_quoted_after<'a>(s: &'a str, needle: &str) -> Option<&'a str> {
    let after = &s[s.find(needle)? + needle.len()..];
    let q = after.find(['"', '\''])?;
    take_quoted(&after[q..]).map(|(v, _)| v)
}

/// Lexically resolve `.`/`..` so a settings-relative path compares equal to a
/// path found by [`discover`].
fn normalize_path(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(_) => {}
                None => out.push(".."),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Accessor prefix derived from a catalog filename: `benchmark-libs` ->
/// `benchmarkLibs`. A fallback for catalogs whose `create("<name>")` in
/// `settings.gradle(.kts)` is not found.
fn catalog_name(file: &Path) -> String {
    let stem = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let stem = stem.strip_suffix(".versions.toml").unwrap_or(&stem);
    let mut out = String::with_capacity(stem.len());
    let mut upper = false;
    for c in stem.chars() {
        if c == '-' || c == '_' || c == '.' {
            upper = true;
            continue;
        }
        if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// Catalogs that apply to `build`, nearest project first.
fn catalogs_for<'a>(
    build: &Path,
    catalogs: &'a [(PathBuf, String, Catalog)],
) -> Vec<(&'a str, &'a Catalog)> {
    let mut scoped: Vec<(usize, &str, &Catalog)> = catalogs
        .iter()
        .filter(|(root, _, _)| build.starts_with(root))
        .map(|(root, name, cat)| (root.components().count(), name.as_str(), cat))
        .collect();
    if scoped.is_empty() {
        // Unusual layout: fall back to every catalog found in the project.
        scoped = catalogs
            .iter()
            .map(|(root, name, cat)| (root.components().count(), name.as_str(), cat))
            .collect();
    }
    scoped.sort_by_key(|a| std::cmp::Reverse(a.0));
    scoped.into_iter().map(|(_, n, c)| (n, c)).collect()
}

/// Strip a trailing `//` comment, ignoring `//` inside a quoted string.
fn cut_line_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                } else if c == '/' && line[i..].starts_with("//") {
                    return &line[..i];
                }
            }
        }
    }
    line
}

/// Dotted identifiers on a build-script line (`libs.foo`, `benchmarkLibs.bar`).
fn dotted_refs(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
            i += 1;
            continue;
        }
        let mut end = i;
        while end < bytes.len()
            && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_' || bytes[end] == b'.')
        {
            end += 1;
        }
        let mut token = &line[i..end];
        while let Some(s) = token.strip_suffix('.') {
            token = s;
        }
        if token.contains('.') {
            out.push(token);
        }
        i = end;
    }
    out
}

/// Dependencies a build script asks for through catalog accessors.
fn gradle_catalog_deps(build: &Path, cats: &[(&str, &Catalog)]) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(build) else {
        return vec![];
    };
    let text = strip_block_comments(&text);
    let mut deps = Vec::new();
    let mut push = |name: String, version: &str| {
        deps.push(Dep {
            ecosystem: "maven",
            name,
            current: version.to_string(),
            file: build.display().to_string(),
            indirect: false,
            dev: None,
            alias: None,
        });
    };
    for line in text.lines() {
        for token in dotted_refs(cut_line_comment(line)) {
            for (prefix, cat) in cats {
                let Some(alias) = token
                    .strip_prefix(*prefix)
                    .and_then(|r| r.strip_prefix('.'))
                else {
                    continue;
                };
                if let Some(plugin) = alias.strip_prefix("plugins.") {
                    if let Some((id, v)) = cat.plugins.get(plugin) {
                        // A plugin is requested through its marker artifact.
                        push(format!("{id}:{id}.gradle.plugin"), v);
                        break;
                    }
                } else if let Some(bundle) = alias.strip_prefix("bundles.") {
                    if let Some(members) = cat.bundles.get(bundle) {
                        for m in members {
                            if let Some((g, a, v)) = cat.libs.get(m) {
                                push(format!("{g}:{a}"), v);
                            }
                        }
                        break;
                    }
                } else if let Some((g, a, v)) = cat.libs.get(alias) {
                    push(format!("{g}:{a}"), v);
                    break;
                }
            }
        }
    }
    deps
}

// ---- entry point ----------------------------------------------------------

/// Does `dir` look like a project root (one of the supported manifests)?
pub fn is_project_root(dir: &Path) -> bool {
    const NAMES: &[&str] = &[
        "Cargo.toml",
        "pyproject.toml",
        "requirements.txt",
        "pubspec.yaml",
        "package.json",
        "go.mod",
        "composer.json",
        "Gemfile",
        "pom.xml",
        "build.gradle",
        "build.gradle.kts",
    ];
    if NAMES.iter().any(|n| dir.join(n).is_file()) {
        return true;
    }
    // C# projects: any *.csproj
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries
        .flatten()
        .any(|e| e.path().extension().map(|x| x == "csproj").unwrap_or(false))
}

/// Whether `name` is a manifest file that [`scan`] parses for dependencies.
///
/// Lockfiles and props files are inputs to those parsers, not manifests, so a
/// changed lockfile on its own never shows up as a changed manifest.
pub fn is_manifest_name(name: &str) -> bool {
    matches!(
        name,
        "Cargo.toml"
            | "pyproject.toml"
            | "pubspec.yaml"
            | "package.json"
            | "go.mod"
            | "composer.json"
            | "Gemfile"
            | "pom.xml"
            | "build.gradle"
            | "build.gradle.kts"
    ) || (name.starts_with("requirements") && name.ends_with(".txt"))
        || name.ends_with(".csproj")
}

/// Manifest files under `root` as project-relative, slash-separated paths.
///
/// The set matches what [`scan`] parses. CI can name the manifests a pull
/// request touched without the tool ever running git.
pub fn manifests(root: &Path) -> Vec<String> {
    let mut out: Vec<String> = discover(root)
        .into_iter()
        .filter(|file| {
            file.file_name()
                .map(|name| is_manifest_name(&name.to_string_lossy()))
                .unwrap_or(false)
        })
        .map(|file| relative_path(root, &file))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Which of the [`manifests`] under `root` appear in `changed`.
///
/// `changed` holds paths exactly as printed by `git diff --name-only` (or an
/// equivalent), relative to `root` or absolute. The caller supplies the list;
/// the tool never runs git. Matching uses canonical paths, so a listing made
/// from the repository root still matches a scan whose `root` is a subdirectory.
pub fn changed_manifests(root: &Path, changed: &[String]) -> Vec<String> {
    if changed.is_empty() {
        return Vec::new();
    }
    let changed: std::collections::HashSet<PathBuf> = changed
        .iter()
        .map(|path| resolve_path(root, path))
        .collect();
    manifests(root)
        .into_iter()
        .filter(|manifest| changed.contains(&resolve_path(root, manifest)))
        .collect()
}

/// Split a `--changed-files` listing into paths.
///
/// Accepts the newline-separated form of `git diff --name-only` and the
/// NUL-separated form of `git diff --name-only -z`; blank lines are dropped.
pub fn parse_changed_files(text: &str) -> Vec<String> {
    let separator = if text.contains('\0') { '\0' } else { '\n' };
    text.split(separator)
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn relative_path(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn resolve_path(root: &Path, path: &str) -> PathBuf {
    let path = Path::new(path.trim());
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    absolute.canonicalize().unwrap_or(absolute)
}

/// Scan `root` recursively and return every direct dependency found.
pub fn scan(root: &Path) -> Vec<Dep> {
    scan_with(root, |_| true)
}

/// Scan and keep only the declarations accepted by `keep`, before
/// de-duplication.
///
/// Filtering declarations rather than merged records matters in two ways: a
/// policy scoped to one manifest cannot hide a dependency of another, and a
/// production declaration survives even when the same package is also declared
/// as a development dependency.
pub fn scan_with<F: FnMut(&Dep) -> bool>(root: &Path, mut keep: F) -> Vec<Dep> {
    let files = discover(root);
    let cargo_locks = collect_cargo_locks(&files);
    let npm_locks = collect_npm_locks(&files);
    let composer_locks = collect_composer_locks(&files);
    let nuget_locks = collect_nuget_locks(&files);
    let gem_locks = collect_gem_locks(&files);
    let catalogs = collect_catalogs(&files);
    let props = collect_props(&files);

    let mut deps = Vec::new();
    for f in &files {
        let name = f
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if name == "Cargo.toml" {
            deps.extend(cargo_deps(f, &cargo_locks));
        } else if name == "pyproject.toml" {
            deps.extend(pyproject_deps(f));
        } else if name.starts_with("requirements") && name.ends_with(".txt") {
            deps.extend(requirements_deps(f));
        } else if name == "pubspec.yaml" {
            deps.extend(pubspec_deps(f));
        } else if name == "package.json" {
            deps.extend(package_json_deps(f, &npm_locks));
        } else if name == "go.mod" {
            deps.extend(go_mod_deps(f));
        } else if name == "composer.json" {
            deps.extend(composer_deps(f, &composer_locks));
        } else if name.ends_with(".csproj") {
            deps.extend(csproj_deps(f, &nuget_locks, &props));
        } else if name == "Gemfile" {
            deps.extend(gemfile_deps(f, &gem_locks));
        } else if name == "pom.xml" {
            deps.extend(maven_deps(f));
        } else if name == "build.gradle" || name == "build.gradle.kts" {
            deps.extend(gradle_deps(f));
            let cats = catalogs_for(f, &catalogs);
            if !cats.is_empty() {
                deps.extend(gradle_catalog_deps(f, &cats));
            }
        }
    }

    deps.retain(|d| keep(d));
    dedupe(deps)
}

/// Collapse identical declarations and merge their roles.
///
/// The key includes the version and the local alias: two declared versions of
/// one package (or two aliases) are distinct installed dependencies and must
/// both be looked up, while repeat declarations of the same version collapse.
fn dedupe(deps: Vec<Dep>) -> Vec<Dep> {
    let mut out: Vec<Dep> = Vec::with_capacity(deps.len());
    let mut index: HashMap<(&'static str, String, String, Option<String>), usize> = HashMap::new();
    for d in deps {
        let key = (
            d.ecosystem,
            d.name.to_lowercase(),
            d.current.clone(),
            d.alias.as_ref().map(|a| a.to_lowercase()),
        );
        match index.get(&key) {
            Some(&i) => {
                let kept = &mut out[i];
                kept.dev = crate::model::merge_dev(kept.dev, d.dev);
                kept.indirect = kept.indirect && d.indirect;
            }
            None => {
                index.insert(key, out.len());
                out.push(d);
            }
        }
    }
    out
}

/// A transitive dependency found in a lockfile.
pub struct TransDep {
    pub ecosystem: &'static str,
    pub name: String,
    pub version: String,
    /// `Some(true)` when the lockfile marks the edge development-only,
    /// `Some(false)` for production, `None` when the ecosystem gives no signal.
    pub dev: Option<bool>,
    /// Lockfile the edge came from, so a directory-scoped policy can tell which
    /// package of a monorepo pulled it in.
    pub file: String,
}

/// Collect the whole dependency graph from the project's lockfiles.
pub fn transitive(root: &Path) -> Vec<TransDep> {
    transitive_with(root, |_| true)
}

/// Collect the graph, keeping only edges from lockfiles accepted by `keep`.
pub fn transitive_with<F: FnMut(&TransDep) -> bool>(root: &Path, mut keep: F) -> Vec<TransDep> {
    let files = discover(root);
    let mut out = Vec::new();

    let mut push = |eco: &'static str, map: LockMap, dev: Option<bool>| {
        for (lock, m) in map {
            let file = lock.display().to_string();
            for (name, version) in m {
                out.push(TransDep {
                    ecosystem: eco,
                    name,
                    version,
                    dev,
                    file: file.clone(),
                });
            }
        }
    };
    // Cargo lockfiles may hold several versions of one crate, so emit every
    // version instead of collapsing them through the single-value `LockMap`.
    push("composer", collect_composer_locks(&files), None);
    push("ruby", collect_gem_locks(&files), None);
    push("nuget", collect_nuget_locks(&files), None);
    push("go", collect_go_sums(&files), None);
    for (lock, m) in collect_cargo_locks(&files) {
        let file = lock.display().to_string();
        for (name, versions) in m {
            for version in versions {
                out.push(TransDep {
                    ecosystem: "cargo",
                    name: name.clone(),
                    version,
                    dev: None,
                    file: file.clone(),
                });
            }
        }
    }

    // npm is the one lockfile that records a per-package dev flag, so it is the
    // one ecosystem whose transitive edges carry a reliable role.
    let npm_dev = collect_npm_dev(&files);
    let npm_aliases = collect_npm_aliases(&files);
    for (lock, m) in collect_npm_locks(&files) {
        let roles = npm_dev.get(&lock);
        let aliases = npm_aliases.get(&lock);
        let file = lock.display().to_string();
        for (name, version) in m {
            let dev = roles.and_then(|r| r.get(&name)).copied();
            let real = aliases.and_then(|a| a.get(&name)).cloned().unwrap_or(name);
            out.push(TransDep {
                ecosystem: "npm",
                name: real,
                version,
                dev,
                file: file.clone(),
            });
        }
    }

    out.retain(|t| keep(t));

    let mut idx: HashMap<(&'static str, String, String), usize> = HashMap::new();
    let mut deduped: Vec<TransDep> = Vec::new();
    for t in out {
        let key = (t.ecosystem, t.name.to_lowercase(), t.version.clone());
        if let Some(&i) = idx.get(&key) {
            deduped[i].dev = crate::model::merge_dev(deduped[i].dev, t.dev);
        } else {
            idx.insert(key, deduped.len());
            deduped.push(t);
        }
    }
    deduped
}

/// Every shortest dependency chain for Cargo packages: for each package
/// reachable from a workspace/local root, all minimum-length chains of package
/// names leading to it (for example `[["reqwest", "h2"], ["hyper", "h2"]]` for
/// `h2`). Keyed by `(lowercased name, version)`; the first path is the one
/// [`cargo_paths`] returns.
///
/// Fan-in is capped at five paths per package and each chain at sixteen names,
/// so a dense graph cannot blow up the report. Cargo-only: other ecosystems'
/// lockfiles do not expose usable edges here. Multiple lockfiles merge
/// first-wins. The result is a hint, not a proof: a package present at several
/// versions resolves to the first matching edge.
pub fn cargo_all_paths(root: &Path) -> HashMap<(String, String), Vec<Vec<String>>> {
    const MAX_PATHS: usize = 5;
    const MAX_LEN: usize = 16;

    let files = discover(root);
    let mut out: HashMap<(String, String), Vec<Vec<String>>> = HashMap::new();
    for f in &files {
        if f.file_name().map(|n| n != "Cargo.lock").unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(v) = toml::from_str::<toml::Value>(&text) else {
            continue;
        };
        let Some(pkgs) = v.get("package").and_then(|p| p.as_array()) else {
            continue;
        };

        struct Node {
            name: String,
            version: String,
            deps: Vec<String>,
            is_root: bool,
        }
        let nodes: Vec<Node> = pkgs
            .iter()
            .filter_map(|p| {
                Some(Node {
                    name: p.get("name")?.as_str()?.to_string(),
                    version: p.get("version")?.as_str()?.to_string(),
                    deps: p
                        .get("dependencies")
                        .and_then(|d| d.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                    // A package without a `source` is local (the workspace root
                    // or a path dependency): a natural BFS root.
                    is_root: p.get("source").is_none(),
                })
            })
            .collect();

        let resolve = |dep: &str| -> Option<usize> {
            let mut parts = dep.split_whitespace();
            let name = parts.next()?;
            let version = parts
                .next()
                .filter(|s| s.chars().next().is_some_and(|c| c.is_ascii_digit()));
            nodes
                .iter()
                .position(|n| n.name == name && version.map(|ver| n.version == ver).unwrap_or(true))
        };

        // Layered BFS from every local root. `dist` pins each node's shortest
        // depth; `paths` collects every shortest chain reaching it. All parents
        // at depth `d` are expanded before any child at `d + 1` is popped, so a
        // node's list is complete by the time it is expanded itself.
        let mut dist: Vec<Option<usize>> = vec![None; nodes.len()];
        let mut paths: Vec<Vec<Vec<String>>> = vec![Vec::new(); nodes.len()];
        let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
        for (i, n) in nodes.iter().enumerate() {
            if n.is_root {
                dist[i] = Some(0);
                paths[i] = vec![Vec::new()];
                queue.push_back(i);
            }
        }
        while let Some(idx) = queue.pop_front() {
            let depth = dist[idx].unwrap_or(0) + 1;
            let deps = nodes[idx].deps.clone();
            for dep in &deps {
                let Some(j) = resolve(dep) else {
                    continue;
                };
                if j == idx {
                    continue;
                }
                let extensions: Vec<Vec<String>> = paths[idx]
                    .iter()
                    .filter(|p| p.len() < MAX_LEN)
                    .map(|p| {
                        let mut next = p.clone();
                        next.push(nodes[j].name.clone());
                        next
                    })
                    .collect();
                match dist[j] {
                    None => {
                        dist[j] = Some(depth);
                        let mut seen = std::collections::HashSet::new();
                        let mut collected: Vec<Vec<String>> = extensions
                            .into_iter()
                            .filter(|p| seen.insert(p.clone()))
                            .collect();
                        collected.truncate(MAX_PATHS);
                        paths[j] = collected;
                        queue.push_back(j);
                    }
                    Some(existing) if existing == depth => {
                        for next in extensions {
                            if paths[j].len() >= MAX_PATHS {
                                break;
                            }
                            if !paths[j].contains(&next) {
                                paths[j].push(next);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        for (idx, ps) in paths.into_iter().enumerate() {
            // A root reached from another root keeps an empty chain; drop it.
            let ps: Vec<Vec<String>> = ps.into_iter().filter(|p| !p.is_empty()).collect();
            if ps.is_empty() {
                continue;
            }
            let node = &nodes[idx];
            out.entry((node.name.to_lowercase(), node.version.clone()))
                .or_insert(ps);
        }
    }
    out
}

/// Best-effort shortest dependency chain for Cargo packages: the first path
/// from [`cargo_all_paths`], i.e. one chain per reachable package. See that
/// function for the graph rules and limits.
pub fn cargo_paths(root: &Path) -> HashMap<(String, String), Vec<String>> {
    cargo_all_paths(root)
        .into_iter()
        .filter_map(|(key, paths)| paths.into_iter().next().map(|path| (key, path)))
        .collect()
}

/// Normalize a Cargo.lock `source` into a compact, human-readable origin.
fn normalize_source(src: &str) -> String {
    if src.is_empty() {
        return "local".to_string();
    }
    if src.contains("crates.io") {
        return "crates.io".to_string();
    }
    if let Some(rest) = src.strip_prefix("registry+") {
        return rest.trim_end_matches('/').to_string();
    }
    if let Some(rest) = src.strip_prefix("sparse+") {
        return rest.trim_end_matches('/').to_string();
    }
    if let Some(rest) = src.strip_prefix("git+") {
        let base = rest.split('#').next().unwrap_or(rest);
        return format!("git {base}");
    }
    src.to_string()
}

/// Package origin and checksum from `Cargo.lock`, keyed by
/// `(lowercased name, version)`. Cargo-only: it is the ecosystem whose lockfile
/// records both a source and a checksum. Packages without a `source` are local
/// (`source = "local"`).
pub fn cargo_provenance(root: &Path) -> HashMap<(String, String), (String, Option<String>)> {
    let files = discover(root);
    let mut out: HashMap<(String, String), (String, Option<String>)> = HashMap::new();
    for f in &files {
        if f.file_name().map(|n| n != "Cargo.lock").unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(v) = toml::from_str::<toml::Value>(&text) else {
            continue;
        };
        let Some(pkgs) = v.get("package").and_then(|p| p.as_array()) else {
            continue;
        };
        for p in pkgs {
            let (Some(name), Some(version)) = (
                p.get("name").and_then(|x| x.as_str()),
                p.get("version").and_then(|x| x.as_str()),
            ) else {
                continue;
            };
            let source = normalize_source(p.get("source").and_then(|s| s.as_str()).unwrap_or(""));
            let checksum = p.get("checksum").and_then(|s| s.as_str()).map(String::from);
            out.entry((name.to_lowercase(), version.to_string()))
                .or_insert((source, checksum));
        }
    }
    out
}

/// A local npm spec that a registry lookup cannot resolve.
fn is_local_spec(spec: &str) -> bool {
    let s = spec.trim();
    s.starts_with("file:")
        || s.starts_with("link:")
        || s.starts_with("workspace:")
        || s.starts_with("portal:")
        || s.starts_with("./")
        || s.starts_with("../")
        || s.starts_with('/')
        // `~/dir` is a path; `~1.2.3` is a version range.
        || s.starts_with("~/")
}

/// Dependency names declared with a local spec (`file:`, `link:`, `workspace:`,
/// `portal:` or a bare path) in any `package.json`. These must never be looked
/// up in a registry.
pub fn local_deps(root: &Path) -> Vec<String> {
    let files = discover(root);
    let mut out = Vec::new();
    for f in &files {
        if f.file_name().map(|n| n != "package.json").unwrap_or(true) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        for sec in ["dependencies", "devDependencies"] {
            if let Some(map) = v.get(sec).and_then(|m| m.as_object()) {
                for (name, spec) in map {
                    if spec.as_str().is_some_and(is_local_spec) {
                        out.push(name.clone());
                    }
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_strips_operators() {
        assert_eq!(parse_version("^1.2.3").as_deref(), Some("1.2.3"));
        assert_eq!(parse_version("~> 7.1").as_deref(), Some("7.1"));
        assert_eq!(parse_version(">= 1.0").as_deref(), Some("1.0"));
        assert_eq!(parse_version("v2.0.1").as_deref(), Some("2.0.1"));
        assert_eq!(parse_version(""), None);
    }

    #[test]
    fn npm_sections_mark_dev_dependencies() {
        let dir = std::env::temp_dir().join(format!("deps-watch-npmdev-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("package.json");
        std::fs::write(
            &p,
            r#"{"dependencies":{"prod-pkg":"1.2.3"},"devDependencies":{"dev-pkg":"4.5.6"}}"#,
        )
        .unwrap();
        let deps = package_json_deps(&p, &LockMap::new());
        let prod = deps.iter().find(|d| d.name == "prod-pkg").unwrap();
        let dev = deps.iter().find(|d| d.name == "dev-pkg").unwrap();
        assert_eq!(prod.dev, Some(false));
        assert_eq!(dev.dev, Some(true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cargo_rename_uses_real_package_name() {
        let dir =
            std::env::temp_dir().join(format!("deps-watch-cargo-alias-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("Cargo.toml");
        std::fs::write(
            &p,
            "[package]\nname = \"x\"\nversion = \"0.1.0\"\n\n[dependencies]\ngetrandom2 = { package = \"getrandom\", version = \"0.2\" }\ngetrandom3 = { package = \"getrandom\", version = \"0.3\" }\nserde = \"1.0\"\n",
        )
        .unwrap();
        let mut locks = CargoLockMap::new();
        locks.insert(
            dir.join("Cargo.lock"),
            HashMap::from([(
                "getrandom".to_string(),
                vec!["0.2.17".to_string(), "0.3.1".to_string()],
            )]),
        );
        let deps = cargo_deps(&p, &locks);

        let g2 = deps
            .iter()
            .find(|d| d.alias.as_deref() == Some("getrandom2"))
            .unwrap();
        assert_eq!(g2.name, "getrandom");
        // The lockfile is keyed by the real name, not the alias.
        assert_eq!(g2.current, "0.2.17");

        let g3 = deps
            .iter()
            .find(|d| d.alias.as_deref() == Some("getrandom3"))
            .unwrap();
        assert_eq!(g3.name, "getrandom");
        // The `0.3` requirement picks the 0.3.1 lock entry, not 0.2.17.
        assert_eq!(g3.current, "0.3.1");

        let serde = deps.iter().find(|d| d.name == "serde").unwrap();
        assert_eq!(serde.alias, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cargo_target_dependencies_are_scanned() {
        let dir =
            std::env::temp_dir().join(format!("deps-watch-cargo-target-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("Cargo.toml");
        std::fs::write(
            &p,
            "[package]\nname = \"x\"\nversion = \"0.1.0\"\n\n[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n\n[target.'cfg(windows)'.build-dependencies]\ncc = \"1.0\"\n",
        )
        .unwrap();
        let mut locks = CargoLockMap::new();
        locks.insert(
            dir.join("Cargo.lock"),
            HashMap::from([
                ("libc".to_string(), vec!["0.2.155".to_string()]),
                ("cc".to_string(), vec!["1.0.90".to_string()]),
            ]),
        );
        let deps = cargo_deps(&p, &locks);

        let libc = deps.iter().find(|d| d.name == "libc").expect("libc");
        assert_eq!(libc.current, "0.2.155");
        assert_eq!(libc.dev, Some(false));

        let cc = deps.iter().find(|d| d.name == "cc").expect("cc");
        assert_eq!(cc.dev, None, "build dependencies have no dev signal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_locked_skips_unmatched_requirements() {
        let versions = vec!["1.0.0".to_string(), "2.5.0".to_string()];
        assert_eq!(resolve_locked(&versions, "2").as_deref(), Some("2.5.0"));
        // A stale requirement must not fall back to an arbitrary locked version.
        assert_eq!(resolve_locked(&versions, "9"), None);
    }

    #[test]
    fn npm_alias_spec_splits_real_name_and_range() {
        assert_eq!(
            parse_npm_alias("npm:typescript@6.0.3"),
            (Some("typescript".to_string()), "6.0.3")
        );
        assert_eq!(
            parse_npm_alias("npm:@openclaw/fs-safe@0.27.1"),
            (Some("@openclaw/fs-safe".to_string()), "0.27.1")
        );
        assert_eq!(parse_npm_alias("^1.0.0"), (None, "^1.0.0"));
    }

    #[test]
    fn local_specs_are_detected() {
        assert!(is_local_spec("file:../x"));
        assert!(is_local_spec("link:../a"));
        assert!(is_local_spec("workspace:*"));
        assert!(is_local_spec("portal:../b"));
        assert!(is_local_spec("../a"));
        assert!(!is_local_spec("^1.2.3"));
        assert!(!is_local_spec("~1.2.3"));
        assert!(!is_local_spec("~0.3"));
        assert!(is_local_spec("~/vendor/pkg"));
        assert!(!is_local_spec("npm:typescript@6.0.3"));
    }

    #[test]
    fn dedupe_keeps_distinct_versions_and_merges_roles() {
        let dep = |name: &str, version: &str, dev: Option<bool>, file: &str| Dep {
            ecosystem: "npm",
            name: name.to_string(),
            current: version.to_string(),
            file: file.to_string(),
            indirect: false,
            alias: None,
            dev,
        };
        let deps = dedupe(vec![
            dep("lodash", "3.10.1", Some(true), "a/package.json"),
            dep("lodash", "4.17.20", Some(false), "b/package.json"),
            dep("lodash", "4.17.20", Some(true), "c/package.json"),
        ]);
        assert_eq!(deps.len(), 2);
        let prod = deps.iter().find(|d| d.current == "4.17.20").unwrap();
        assert_eq!(prod.dev, Some(false));
        assert_eq!(prod.file, "b/package.json");
        assert!(deps.iter().any(|d| d.current == "3.10.1"));
    }

    #[test]
    fn dedupe_keeps_both_alias_names() {
        let make = |alias: &str, version: &str| Dep {
            ecosystem: "npm",
            name: "lodash".to_string(),
            current: version.to_string(),
            file: "package.json".to_string(),
            indirect: false,
            alias: Some(alias.to_string()),
            dev: Some(false),
        };
        let deps = dedupe(vec![make("a", "3.10.1"), make("b", "4.17.20")]);
        assert_eq!(deps.len(), 2);
        assert_eq!(
            deps.iter()
                .filter_map(|d| d.alias.as_deref())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    #[test]
    fn scan_with_filters_declarations_before_merging() {
        let dir = std::env::temp_dir().join(format!("deps-watch-scanwith-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app")).unwrap();
        std::fs::write(
            dir.join("package.json"),
            r#"{"devDependencies":{"lodash":"3.10.1"}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("app/package.json"),
            r#"{"dependencies":{"lodash":"4.17.20"}}"#,
        )
        .unwrap();
        let deps = scan_with(&dir, |d| d.dev != Some(true));
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].current, "4.17.20");
        assert_eq!(deps[0].dev, Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn npm_alias_dependency_uses_real_package() {
        let dir = std::env::temp_dir().join(format!("deps-watch-npmalias-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("package.json");
        std::fs::write(
            &p,
            r#"{"dependencies":{"typescript6":"npm:typescript@6.0.3","plain":"1.0.0"}}"#,
        )
        .unwrap();
        let deps = package_json_deps(&p, &LockMap::new());
        let ts = deps.iter().find(|d| d.name == "typescript").unwrap();
        assert_eq!(ts.alias.as_deref(), Some("typescript6"));
        assert_eq!(ts.current, "6.0.3");
        assert!(deps.iter().all(|d| d.name != "typescript6"));
        let plain = deps.iter().find(|d| d.name == "plain").unwrap();
        assert_eq!(plain.alias, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_attr_reads_xml_attributes() {
        let tag = r#"<PackageReference Include="MediatR" Version="12.2.0" />"#;
        assert_eq!(extract_attr(tag, "Include"), Some("MediatR"));
        assert_eq!(extract_attr(tag, "Version"), Some("12.2.0"));
        assert_eq!(extract_attr(tag, "Missing"), None);
    }

    #[test]
    fn take_quoted_handles_both_quote_styles() {
        assert_eq!(
            take_quoted(r#""rails", "~> 7.1""#),
            Some(("rails", r#", "~> 7.1""#))
        );
        assert_eq!(take_quoted("'puma'"), Some(("puma", "")));
    }

    #[test]
    fn maven_parses_simple_pom() {
        std::fs::create_dir_all("target").unwrap();
        let p = std::path::PathBuf::from("target/test-pom-simple.xml");
        std::fs::write(
            &p,
            "<project><dependencies><dependency><groupId>org.springframework</groupId><artifactId>spring-core</artifactId><version>6.0.0</version></dependency></dependencies></project>",
        )
        .unwrap();
        let deps = maven_deps(&p);
        assert_eq!(deps.len(), 1, "deps: {deps:?}");
        assert_eq!(deps[0].name, "org.springframework:spring-core");
    }

    #[test]
    fn maven_parses_properties_and_management() {
        std::fs::create_dir_all("target").unwrap();
        let p = std::path::PathBuf::from("target/test-pom-mgmt.xml");
        std::fs::write(
            &p,
            r#"<project>
  <properties><spring.version>6.0.0</spring.version></properties>
  <dependencyManagement><dependencies><dependency><groupId>com.google.guava</groupId><artifactId>guava</artifactId><version>33.0.0-jre</version></dependency></dependencies></dependencyManagement>
  <dependencies>
    <dependency><groupId>org.springframework</groupId><artifactId>spring-core</artifactId><version>${spring.version}</version></dependency>
    <dependency><groupId>com.google.guava</groupId><artifactId>guava</artifactId></dependency>
  </dependencies>
</project>"#,
        )
        .unwrap();
        let deps = maven_deps(&p);
        assert_eq!(deps.len(), 2, "deps: {deps:?}");
    }

    // ---- parser coverage ---------------------------------------------------

    fn wf(name: &str, content: &str) -> std::path::PathBuf {
        let dir = std::path::PathBuf::from("target/test-manifests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, content).unwrap();
        p
    }

    #[test]
    fn requirements_parses_pins() {
        let p = wf(
            "requirements.txt",
            "requests==2.31.0\nflask~=3.0.0\nrich>=14.0\n# comment\n-e .\n",
        );
        let deps = requirements_deps(&p);
        assert_eq!(deps.len(), 3, "deps: {deps:?}");
        assert_eq!(deps[0].name, "requests");
        assert_eq!(deps[0].current, "2.31.0");
        assert_eq!(deps[1].name, "flask");
        assert_eq!(deps[2].name, "rich");
        assert_eq!(deps[2].current, "14.0");
    }

    #[test]
    fn pyproject_parses_dependencies() {
        let p = wf(
            "pyproject.toml",
            "[project]\ndependencies = [\"rich==14.3.0\", \"textual~=7.0.0\"]\n",
        );
        let deps = pyproject_deps(&p);
        assert_eq!(deps.len(), 2, "deps: {deps:?}");
        assert_eq!(deps[0].name, "rich");
        assert_eq!(deps[0].current, "14.3.0");
    }

    #[test]
    fn pyproject_parses_ranges_extras_and_default_extra() {
        let p = wf(
            "pyproject-ranges.toml",
            "[project]\ndependencies = [\n  \"requests[socks]>=2.31,<3\",\n  \"certifi==2024.2.*\",\n  \"bare-name\",\n  \"pkg ; python_version < '3.9'\",\n]\n[project.optional-dependencies]\ndefault = [\"websockets>=13.0\", \"requests>=2.31\"]\n",
        );
        let deps = pyproject_deps(&p);
        let got: Vec<(&str, &str)> = deps
            .iter()
            .map(|d| (d.name.as_str(), d.current.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("requests", "2.31"),
                ("certifi", "2024.2"),
                ("websockets", "13.0"),
            ],
            "deps: {deps:?}"
        );
    }

    #[test]
    fn pinned_specifier_wins_over_lower_bound() {
        assert_eq!(
            parse_req("pkg>=1.0,==2.0"),
            Some(("pkg".to_string(), "2.0".to_string()))
        );
        assert_eq!(
            parse_req("pkg~=1.4.2"),
            Some(("pkg".to_string(), "1.4.2".to_string()))
        );
        assert_eq!(parse_req("pkg"), None);
        assert_eq!(parse_req("pkg<2.0"), None);
    }

    #[test]
    fn pubspec_parses_dependencies() {
        let p = wf(
            "pubspec.yaml",
            "dependencies:\n  http: ^1.1.0\n  flutter:\n    sdk: flutter\n",
        );
        let deps = pubspec_deps(&p);
        assert_eq!(deps.len(), 1, "deps: {deps:?}");
        assert_eq!(deps[0].name, "http");
        assert_eq!(deps[0].current, "1.1.0");
    }

    #[test]
    fn package_json_parses_both_sections() {
        let p = wf(
            "package.json",
            r#"{"dependencies":{"react":"^18.2.0"},"devDependencies":{"typescript":"^5.0.0"}}"#,
        );
        let deps = package_json_deps(&p, &LockMap::new());
        assert_eq!(deps.len(), 2, "deps: {deps:?}");
    }

    #[test]
    fn go_mod_parses_require_block() {
        let p = wf(
            "go.mod",
            "module example.com/x\n\ngo 1.22\n\nrequire (\n    github.com/foo/bar v1.2.3\n    github.com/baz/qux v0.1.0 // indirect\n)\n",
        );
        let deps = go_mod_deps(&p);
        assert_eq!(deps.len(), 2, "deps: {deps:?}");
        assert!(!deps[0].indirect);
        assert!(deps[1].indirect);
    }

    #[test]
    fn composer_skips_platform_deps() {
        let p = wf(
            "composer.json",
            r#"{"require":{"php":">=8.0","ext-json":"*","monolog/monolog":"^3.0"}}"#,
        );
        let deps = composer_deps(&p, &LockMap::new());
        assert_eq!(deps.len(), 1, "deps: {deps:?}");
        assert_eq!(deps[0].name, "monolog/monolog");
    }

    #[test]
    fn csproj_parses_package_references() {
        let p = wf(
            "App.csproj",
            r#"<Project Sdk="Microsoft.NET.Sdk">
  <ItemGroup>
    <PackageReference Include="MediatR" Version="12.2.0" />
    <PackageReference Include="Serilog" />
  </ItemGroup>
</Project>"#,
        );
        let deps = csproj_deps(&p, &LockMap::new(), &LockMap::new());
        assert_eq!(deps.len(), 1, "deps: {deps:?}");
        assert_eq!(deps[0].name, "MediatR");
        assert_eq!(deps[0].current, "12.2.0");
    }

    #[test]
    fn gemfile_parses_gems() {
        let p = wf(
            "Gemfile",
            "source \"https://rubygems.org\"\ngem \"rails\", \"~> 7.1\"\ngem \"puma\", \"~> 6.0\"\ngem \"bcrypt\"\n",
        );
        let deps = gemfile_deps(&p, &LockMap::new());
        assert_eq!(deps.len(), 2, "deps: {deps:?}");
        assert_eq!(deps[0].name, "rails");
        assert_eq!(deps[0].current, "7.1");
    }

    #[test]
    fn gradle_parses_and_strips_comments() {
        let p = wf(
            "build.gradle",
            "/* implementation 'com.example:commented:1.0.0' */\ndependencies {\n    implementation 'com.google.guava:guava:33.0.0-jre'\n}\n",
        );
        let deps = gradle_deps(&p);
        assert_eq!(deps.len(), 1, "deps: {deps:?}");
        assert_eq!(deps[0].name, "com.google.guava:guava");
    }

    #[test]
    fn go_sum_versions() {
        let p = wf(
            "go.sum",
            "golang.org/x/sys v0.50.0 h1:abc\ngolang.org/x/sys v0.50.0/go.mod h1:abc\n",
        );
        let locks = collect_go_sums(std::slice::from_ref(&p));
        let m = locks.get(&p).unwrap();
        assert_eq!(m.get("golang.org/x/sys"), Some(&"v0.50.0".to_string()));
    }

    #[test]
    fn strip_block_comments_removes_blocks() {
        assert_eq!(strip_block_comments("a /* x */ b /* y */ c"), "a  b  c");
    }

    #[test]
    fn resolve_expands_properties() {
        let mut props = HashMap::new();
        props.insert("v".to_string(), "1.2.3".to_string());
        assert_eq!(resolve(&props, "${v}"), Some("1.2.3".to_string()));
        assert_eq!(resolve(&props, "plain"), Some("plain".to_string()));
        assert_eq!(resolve(&props, "${missing}"), None);
    }

    #[test]
    fn resolve_stops_on_self_reference() {
        let mut props = HashMap::new();
        props.insert("a".to_string(), "${a}".to_string());
        assert_eq!(resolve(&props, "${a}"), None);
    }

    #[test]
    fn parse_ga_v_filters_dynamic_versions() {
        assert_eq!(
            parse_ga_v("com.google.guava:guava:33.0.0-jre"),
            Some((
                "com.google.guava".to_string(),
                "guava".to_string(),
                "33.0.0-jre".to_string()
            ))
        );
        assert_eq!(parse_ga_v("g:a:${v}"), None);
        assert_eq!(parse_ga_v("g:a:1.0+"), None);
        assert_eq!(parse_ga_v("g:a:latest.release"), None);
        assert_eq!(parse_ga_v("g:a"), None);
    }

    fn tree(files: &[(&str, &str)]) -> std::path::PathBuf {
        // Not under `target/`: `scan` skips that tree. A unique suffix keeps
        // parallel tests from clobbering each other's fixtures.
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "deps-watch-test-gradle-catalog-{}-{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        for (name, content) in files {
            let p = dir.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, content).unwrap();
        }
        dir
    }

    #[test]
    fn manifests_lists_only_manifest_files() {
        let dir = tree(&[
            ("Cargo.toml", "[package]\nname = \"a\"\n"),
            ("package-lock.json", "{}"),
            ("notes.txt", "hi"),
            ("sub/pyproject.toml", "[project]\nname = \"b\"\n"),
        ]);
        assert_eq!(
            manifests(&dir),
            vec!["Cargo.toml".to_string(), "sub/pyproject.toml".to_string()]
        );
    }

    #[test]
    fn changed_manifests_matches_relative_and_absolute_paths() {
        let dir = tree(&[
            ("Cargo.toml", "[package]\nname = \"a\"\n"),
            ("sub/pyproject.toml", "[project]\nname = \"b\"\n"),
            ("sub/notes.txt", "hi"),
        ]);
        let changed = vec![
            "Cargo.toml".to_string(),
            dir.join("sub/pyproject.toml").display().to_string(),
            "sub/notes.txt".to_string(),
            "sub/missing.toml".to_string(),
        ];
        assert_eq!(
            changed_manifests(&dir, &changed),
            vec!["Cargo.toml".to_string(), "sub/pyproject.toml".to_string()]
        );
    }

    #[test]
    fn changed_manifests_without_matches_is_empty() {
        let dir = tree(&[("Cargo.toml", "[package]\nname = \"a\"\n")]);
        assert!(changed_manifests(&dir, &["package-lock.json".to_string()]).is_empty());
        assert!(changed_manifests(&dir, &[]).is_empty());
    }

    #[test]
    fn parse_changed_files_accepts_newlines_and_nuls() {
        assert_eq!(
            parse_changed_files("Cargo.toml\r\n\n sub/package.json \n"),
            vec!["Cargo.toml".to_string(), "sub/package.json".to_string()]
        );
        assert_eq!(
            parse_changed_files("Cargo.toml\0sub/package.json\0"),
            vec!["Cargo.toml".to_string(), "sub/package.json".to_string()]
        );
    }

    const CARGO_LOCK: &str = r#"
version = 3

[[package]]
name = "myapp"
version = "0.1.0"
dependencies = ["reqwest", "shortcut"]

[[package]]
name = "reqwest"
version = "0.11.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "aaa111"
dependencies = ["h2"]

[[package]]
name = "h2"
version = "0.3.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "bbb222"

[[package]]
name = "shortcut"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "deep"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"

[[package]]
name = "gitdep"
version = "0.1.0"
source = "git+https://example.com/x#abcdef"
"#;

    #[test]
    fn cargo_paths_follow_the_shortest_chain() {
        let dir = tree(&[("Cargo.lock", CARGO_LOCK)]);
        let paths = cargo_paths(&dir);
        let key = |n: &str, v: &str| (n.to_string(), v.to_string());
        // A transitive package gets the chain from its direct parent.
        assert_eq!(
            paths.get(&key("h2", "0.3.0")),
            Some(&vec!["reqwest".to_string(), "h2".to_string()])
        );
        // A direct dependency starts the chain.
        assert_eq!(
            paths.get(&key("reqwest", "0.11.0")),
            Some(&vec!["reqwest".to_string()])
        );
        // Unreachable packages are absent.
        assert!(!paths.contains_key(&key("deep", "2.0.0")));
    }

    #[test]
    fn cargo_all_paths_collects_each_shortest_route() {
        let lock = r#"
version = 3

[[package]]
name = "myapp"
version = "0.1.0"
dependencies = ["left", "right"]

[[package]]
name = "left"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["shared"]

[[package]]
name = "right"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
dependencies = ["shared"]

[[package]]
name = "shared"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
"#;
        let dir = tree(&[("Cargo.lock", lock)]);
        let all = cargo_all_paths(&dir);
        let key = |n: &str, v: &str| (n.to_string(), v.to_string());
        // Both equal-length routes to `shared` are kept, discovery order first.
        assert_eq!(
            all.get(&key("shared", "2.0.0")),
            Some(&vec![
                vec!["left".to_string(), "shared".to_string()],
                vec!["right".to_string(), "shared".to_string()],
            ])
        );
        // The single-path API keeps the primary route.
        assert_eq!(
            cargo_paths(&dir).get(&key("shared", "2.0.0")),
            Some(&vec!["left".to_string(), "shared".to_string()])
        );
    }

    #[test]
    fn cargo_provenance_reads_source_and_checksum() {
        let dir = tree(&[("Cargo.lock", CARGO_LOCK)]);
        let prov = cargo_provenance(&dir);
        let key = |n: &str, v: &str| (n.to_string(), v.to_string());
        let h2 = prov.get(&key("h2", "0.3.0")).expect("h2 provenance");
        assert_eq!(h2.0, "crates.io");
        assert_eq!(h2.1.as_deref(), Some("bbb222"));
        let local = prov.get(&key("myapp", "0.1.0")).expect("local root");
        assert_eq!(local.0, "local");
        assert_eq!(local.1, None);
        let git = prov.get(&key("gitdep", "0.1.0")).expect("git dep");
        assert_eq!(git.0, "git https://example.com/x");
    }

    const CATALOG: &str = r#"
[versions]
androidx-appcompat = "1.7.1"
android-gradle-plugin = "8.5.0"

[libraries]
androidx-appcompat = { module = "androidx.appcompat:appcompat", version.ref = "androidx-appcompat" }
guava = "com.google.guava:guava:33.0.0-jre"
compose-ui = { module = "androidx.compose.ui:ui" }
bom = { group = "androidx.compose", name = "compose-bom", version = "2024.06.00" }
dynamic = { module = "g:a", version = "1.+" }

[libraries.kotlinx]
coroutines = { module = "org.jetbrains.kotlinx:kotlinx-coroutines-core", version = "1.8.0" }

[bundles]
core = ["guava", "androidx-appcompat"]

[plugins]
android-application = { id = "com.android.application", version.ref = "android-gradle-plugin" }
"#;

    #[test]
    fn gradle_catalog_resolves_accessors() {
        let dir = tree(&[
            ("gradle/libs.versions.toml", CATALOG),
            (
                "gradle/benchmark-libs.versions.toml",
                "[versions]\nbench = \"1.2.3\"\n\n[libraries]\nbaseline = { module = \"androidx.benchmark:benchmark-macro-junit4\", version.ref = \"bench\" }\n",
            ),
            (
                "app/build.gradle.kts",
                "plugins {\n  alias(libs.plugins.android.application)\n}\n\
                 dependencies {\n\
                 \x20 implementation(libs.androidx.appcompat)\n\
                 \x20 implementation(libs.guava)\n\
                 \x20 implementation(platform(libs.bom))\n\
                 \x20 implementation(libs.bundles.core)\n\
                 \x20 implementation(libs.kotlinx.coroutines)\n\
                 \x20 implementation(libs.compose.ui)\n\
                 \x20 implementation(libs.dynamic)\n\
                 \x20 implementation(libs.versions.buildTools.get)\n\
                 // implementation(libs.commented.out)\n\
                 }\n",
            ),
            (
                "benchmark/build.gradle.kts",
                "dependencies {\n  implementation(benchmarkLibs.baseline)\n}\n",
            ),
        ]);
        let deps = scan(&dir);
        let names: Vec<&str> = deps.iter().map(|d| d.name.as_str()).collect();
        assert!(
            names.contains(&"com.android.application:com.android.application.gradle.plugin"),
            "{names:?}"
        );
        assert!(names.contains(&"androidx.appcompat:appcompat"), "{names:?}");
        assert!(names.contains(&"com.google.guava:guava"), "{names:?}");
        assert!(names.contains(&"androidx.compose:compose-bom"), "{names:?}");
        assert!(
            names.contains(&"org.jetbrains.kotlinx:kotlinx-coroutines-core"),
            "{names:?}"
        );
        assert!(
            names.contains(&"androidx.benchmark:benchmark-macro-junit4"),
            "{names:?}"
        );
        // Version-less (BOM-managed) and dynamic entries have nothing to compare.
        assert!(!names.contains(&"androidx.compose.ui:ui"), "{names:?}");
        assert!(!names.contains(&"g:a"), "{names:?}");
        assert_eq!(deps.len(), 6, "deps: {deps:?}");
        let appcompat = deps
            .iter()
            .find(|d| d.name == "androidx.appcompat:appcompat")
            .unwrap();
        assert_eq!(appcompat.current, "1.7.1");
        assert_eq!(appcompat.ecosystem, "maven");
    }

    #[test]
    fn settings_can_rename_a_catalog() {
        let dir = tree(&[
            (
                "settings.gradle.kts",
                "dependencyResolutionManagement {\n    versionCatalogs {\n        create(\"companyLibs\") {\n            from(files(\"gradle/shared.versions.toml\"))\n        }\n    }\n}\n",
            ),
            (
                "gradle/shared.versions.toml",
                "[versions]\nfoo = \"1.2.3\"\n\n[libraries]\nfoo = { module = \"com.example:foo\", version.ref = \"foo\" }\n",
            ),
            (
                "app/build.gradle.kts",
                "dependencies {\n    implementation(companyLibs.foo)\n}\n",
            ),
        ]);
        let deps = scan(&dir);
        let names: Vec<&str> = deps.iter().map(|d| d.name.as_str()).collect();
        assert!(names.contains(&"com.example:foo"), "{names:?}");
        let dep = deps.iter().find(|d| d.name == "com.example:foo").unwrap();
        assert_eq!(dep.current, "1.2.3");
    }

    #[test]
    fn settings_catalogs_parses_groovy_and_parent_paths() {
        let groovy = "dependencyResolutionManagement {\n    versionCatalogs {\n        create('shared') {\n            from(files('../gradle/shared.versions.toml'))\n        }\n    }\n}\n";
        assert_eq!(
            settings_catalogs(groovy, Path::new("android")),
            vec![(
                PathBuf::from("gradle/shared.versions.toml"),
                "shared".to_string()
            )]
        );

        let same_line =
            "versionCatalogs { create(\"tools\").from(files(\"gradle/tools.versions.toml\")) }";
        assert_eq!(
            settings_catalogs(same_line, Path::new("")),
            vec![(
                PathBuf::from("gradle/tools.versions.toml"),
                "tools".to_string()
            )]
        );
    }

    #[test]
    fn dotted_refs_split_on_boundaries() {
        assert_eq!(
            dotted_refs("implementation(libs.foo.bar)"),
            vec!["libs.foo.bar"]
        );
        assert_eq!(dotted_refs("mylibs.nope"), vec!["mylibs.nope"]);
        assert_eq!(dotted_refs("libs."), Vec::<&str>::new());
        assert_eq!(dotted_refs("libs.a. + libs.b"), vec!["libs.a", "libs.b"]);
    }

    #[test]
    fn catalog_name_matches_the_gradle_accessor() {
        assert_eq!(catalog_name(Path::new("gradle/libs.versions.toml")), "libs");
        assert_eq!(
            catalog_name(Path::new("gradle/benchmark-libs.versions.toml")),
            "benchmarkLibs"
        );
        assert_eq!(
            catalog_name(Path::new("gradle/test_libs.versions.toml")),
            "testLibs"
        );
    }

    #[test]
    fn line_comments_are_cut_outside_strings() {
        assert_eq!(cut_line_comment("x // libs.foo"), "x ");
        assert_eq!(
            cut_line_comment("url = \"https://x\""),
            "url = \"https://x\""
        );
    }
}
