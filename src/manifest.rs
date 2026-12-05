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

fn owner_lock(file: &Path, lock_name: &str, locks: &LockMap) -> Option<PathBuf> {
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

fn collect_cargo_locks(files: &[PathBuf]) -> LockMap {
    let mut map = LockMap::new();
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
        let mut resolved = HashMap::new();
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
                    resolved.insert(n.to_string(), ver.to_string());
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

fn cargo_deps(f: &Path, locks: &LockMap) -> Vec<Dep> {
    let Ok(text) = std::fs::read_to_string(f) else {
        return vec![];
    };
    let Ok(v) = toml::from_str::<toml::Value>(&text) else {
        return vec![];
    };
    let lock = owner_lock(f, "Cargo.lock", locks);
    let mut deps = Vec::new();
    let mut sections = Vec::new();
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(t) = v.get(key).and_then(|x| x.as_table()) {
            sections.push(t.clone());
        }
    }
    if let Some(t) = v
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .and_then(|x| x.as_table())
    {
        sections.push(t.clone());
    }
    for sec in sections {
        for (name, spec) in sec {
            let ver = match spec {
                toml::Value::String(s) => s.clone(),
                toml::Value::Table(t) => {
                    if t.contains_key("path")
                        || t.contains_key("git")
                        || t.get("workspace").and_then(|x| x.as_bool()) == Some(true)
                    {
                        continue;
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
            let mut d = Dep {
                ecosystem: "cargo",
                name: name.clone(),
                current: vm,
                file: f.display().to_string(),
                indirect: false,
            };
            if let Some(l) = &lock {
                if let Some(rv) = locks.get(l).and_then(|m| m.get(&name)) {
                    d.current = rv.clone();
                }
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
        project.get("dependencies"),
        project
            .get("optional-dependencies")
            .and_then(|o| o.get("default")),
    ];
    for section in sections.into_iter().flatten() {
        let Some(list) = section.as_array() else {
            continue;
        };
        for dep in list {
            let Some(s) = dep.as_str() else { continue };
            if let Some((name, ver)) = parse_req(s) {
                if seen.insert(name.to_ascii_lowercase()) {
                    deps.push(Dep {
                        ecosystem: "pypi",
                        name,
                        current: ver,
                        file: f.display().to_string(),
                        indirect: false,
                    });
                }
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
            if let Some(v) = part.strip_prefix(op) {
                if let Some(v) = clean_version(v) {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn lower_bound(rest: &str) -> Option<String> {
    for part in specifier_parts(rest) {
        for op in [">=", ">"] {
            if let Some(v) = part.strip_prefix(op) {
                if let Some(v) = clean_version(v) {
                    return Some(v);
                }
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
    let key = yaml_rust2::Yaml::String("dependencies".to_string());
    let Some(map) = doc
        .as_hash()
        .and_then(|m| m.get(&key))
        .and_then(|d| d.as_hash())
    else {
        return vec![];
    };
    let mut deps = Vec::new();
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
            });
        }
    }
    deps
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
    for sec in ["dependencies", "devDependencies"] {
        if let Some(map) = v.get(sec).and_then(|m| m.as_object()) {
            for (name, spec) in map {
                let Some(spec) = spec.as_str() else { continue };
                let Some(ver) = parse_version(spec) else {
                    continue;
                };
                let mut d = Dep {
                    ecosystem: "npm",
                    name: name.clone(),
                    current: ver,
                    file: f.display().to_string(),
                    indirect: false,
                };
                if let Some(l) = &lock {
                    if let Some(rv) = locks.get(l).and_then(|m| m.get(name)) {
                        d.current = rv.clone();
                    }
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
    for sec in ["require", "require-dev"] {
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
                };
                if let Some(l) = &lock {
                    if let Some(rv) = locks.get(l).and_then(|m| m.get(name)) {
                        d.current = rv.clone();
                    }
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
                };
                if let Some(l) = &lock {
                    if let Some(rv) = locks.get(l).and_then(|m| m.get(name)) {
                        d.current = rv.clone();
                    }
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
        };
        if let Some(l) = &lock {
            if let Some(rv) = locks.get(l).and_then(|m| m.get(name)) {
                d.current = rv.clone();
            }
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
            ) {
                if let (Some(g), Some(a), Some(v)) =
                    (resolve(&props, g), resolve(&props, a), resolve(&props, v))
                {
                    managed.insert(format!("{g}:{a}"), v);
                }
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
        if let (Some(g), Some(a)) = (xml_tag(block, "groupId"), xml_tag(block, "artifactId")) {
            if let (Some(g), Some(a)) = (resolve(&props, g), resolve(&props, a)) {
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
                    });
                }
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
                });
            }
            rest = &after[end + 1..];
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

/// Scan `root` recursively and return every direct dependency found.
pub fn scan(root: &Path) -> Vec<Dep> {
    let files = discover(root);
    let cargo_locks = collect_cargo_locks(&files);
    let npm_locks = collect_npm_locks(&files);
    let composer_locks = collect_composer_locks(&files);
    let nuget_locks = collect_nuget_locks(&files);
    let gem_locks = collect_gem_locks(&files);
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
        }
    }

    // De-duplicate by (ecosystem, lowercased name).
    let mut seen = std::collections::HashSet::new();
    deps.retain(|d| seen.insert((d.ecosystem, d.name.to_lowercase())));
    deps
}

/// A transitive dependency found in a lockfile.
pub struct TransDep {
    pub ecosystem: &'static str,
    pub name: String,
    pub version: String,
}

/// Collect the whole dependency graph from the project's lockfiles.
pub fn transitive(root: &Path) -> Vec<TransDep> {
    let files = discover(root);
    let mut out = Vec::new();

    let mut push = |eco: &'static str, map: LockMap| {
        for (_, m) in map {
            for (name, version) in m {
                out.push(TransDep {
                    ecosystem: eco,
                    name,
                    version,
                });
            }
        }
    };
    push("cargo", collect_cargo_locks(&files));
    push("npm", collect_npm_locks(&files));
    push("composer", collect_composer_locks(&files));
    push("ruby", collect_gem_locks(&files));
    push("nuget", collect_nuget_locks(&files));
    push("go", collect_go_sums(&files));

    let mut seen = std::collections::HashSet::new();
    out.retain(|t| seen.insert((t.ecosystem, t.name.to_lowercase(), t.version.clone())));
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
}
