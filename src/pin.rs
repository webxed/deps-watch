//! Detect the version a project currently pins for a given ecosystem.
//!
//! This is the local half of "scan → plan": given a project root and an
//! ecosystem, find the toolchain/language version the project declares in its
//! own files (no network, no registry). [`detect`] returns the first concrete
//! pin it can find, with the file it came from, so an MCP `upgrade_plan` can
//! show where the project actually starts.
//!
//! Detection is intentionally best-effort: it reads the canonical files at the
//! project root (`rust-toolchain.toml`, `go.mod`, `.nvmrc`, `.python-version`,
//! `pom.xml`, `global.json`, …) and returns `None` when nothing concrete is
//! declared — a range or a channel name is not a pin.

use std::path::Path;

/// A detected pin: the version and where it was declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    /// The declared version, as written (leading `v` stripped).
    pub version: String,
    /// The file it was read from, relative to the project root.
    pub manifest: String,
}

/// Find the version `project` pins for `ecosystem`.
///
/// The ecosystem string matches the upgrade-package ecosystems (`rust`, `go`,
/// `node`, `python`, `java`, `dotnet`, `php`, `ruby`); anything else returns
/// `None`.
pub fn detect(project: &Path, ecosystem: &str) -> Option<Detected> {
    match ecosystem {
        "rust" => rust(project),
        "go" => go(project),
        "node" => node(project),
        "python" => python(project),
        "java" => java(project),
        "dotnet" => dotnet(project),
        "php" => php(project),
        "ruby" => ruby(project),
        _ => None,
    }
}

/// Map an upgrade-package ecosystem to the ecosystem name the manifest
/// scanner uses, so a library package can be looked up in the project files.
fn manifest_ecosystem(ecosystem: &str) -> Option<&'static str> {
    match ecosystem {
        "rust" => Some("cargo"),
        "go" => Some("go"),
        "node" => Some("npm"),
        "python" => Some("pypi"),
        "java" => Some("maven"),
        _ => None,
    }
}

/// Find the version `project` pins for the library `name` in `ecosystem`.
///
/// Unlike [`detect`], which targets the toolchain/language pin, this scans the
/// project manifests for a matching dependency and reports the version and file
/// it was declared in. Direct dependencies win over indirect ones; the first
/// matching entry is returned, else `None`.
pub fn detect_package(project: &Path, ecosystem: &str, name: &str) -> Option<Detected> {
    let ecosystem = manifest_ecosystem(ecosystem)?;
    let deps = crate::manifest::scan(project);
    let mut indirect = None;
    for dep in &deps {
        if dep.ecosystem != ecosystem || !dep.name.eq_ignore_ascii_case(name) {
            continue;
        }
        let found = Detected {
            version: clean(&dep.current),
            manifest: relative_manifest(&dep.file, project),
        };
        if dep.indirect {
            indirect.get_or_insert(found);
        } else {
            return Some(found);
        }
    }
    indirect
}

/// Make a scanner file path relative to the project root when possible.
fn relative_manifest(file: &str, project: &Path) -> String {
    Path::new(file)
        .strip_prefix(project)
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| file.to_string())
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

/// Trim surrounding whitespace and a leading `v`/`V` from a declared version.
fn clean(version: &str) -> String {
    version
        .trim()
        .trim_start_matches(['v', 'V'])
        .trim()
        .to_string()
}

/// True when `version` names a concrete release. `stable`, `beta`, `nightly`
/// and similar aliases are channels that float, so they are not pins.
fn concrete(version: &str) -> bool {
    version.bytes().any(|byte| byte.is_ascii_digit())
}

/// The first numeric `major[.minor[.patch…]]` run inside `text`, if any.
fn first_version(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut start = None;
    for (i, &byte) in bytes.iter().enumerate() {
        if byte.is_ascii_digit() {
            start = Some(i);
            break;
        }
    }
    let start = start?;
    let mut end = start;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
        end += 1;
    }
    let candidate = text[start..end].trim_end_matches('.');
    if candidate.is_empty() {
        None
    } else {
        Some(candidate.to_string())
    }
}

/// True when two versions share the same numeric prefix up to the shorter one,
/// so `1.99` and `1.99.0` match but `1.99` and `1.100` do not.
pub fn same_base(left: &str, right: &str) -> bool {
    let left = numbers(left);
    let right = numbers(right);
    let shared = left.len().min(right.len());
    shared > 0 && left[..shared] == right[..shared]
}

/// The leading numeric components of the first version-like run in `text`.
fn numbers(text: &str) -> Vec<u64> {
    first_version(text)
        .map(|version| {
            version
                .split('.')
                .filter_map(|part| part.parse::<u64>().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn rust(project: &Path) -> Option<Detected> {
    if let Some(text) = read(&project.join("rust-toolchain.toml"))
        && let Ok(value) = toml::from_str::<toml::Value>(&text)
        && let Some(channel) = value
            .get("toolchain")
            .and_then(|toolchain| toolchain.get("channel"))
            .and_then(|channel| channel.as_str())
    {
        let version = clean(channel);
        if concrete(&version) {
            return Some(Detected {
                version,
                manifest: "rust-toolchain.toml".to_string(),
            });
        }
    }
    if let Some(text) = read(&project.join("rust-toolchain"))
        && let Some(line) = text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with('['))
    {
        let version = clean(line);
        if concrete(&version) {
            return Some(Detected {
                version,
                manifest: "rust-toolchain".to_string(),
            });
        }
    }
    if let Some(text) = read(&project.join("Cargo.toml"))
        && let Ok(value) = toml::from_str::<toml::Value>(&text)
        && let Some(version) = value
            .get("package")
            .and_then(|package| package.get("rust-version"))
            .and_then(|version| version.as_str())
        && concrete(version)
    {
        return Some(Detected {
            version: clean(version),
            manifest: "Cargo.toml".to_string(),
        });
    }
    None
}

fn go(project: &Path) -> Option<Detected> {
    let text = read(&project.join("go.mod"))?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("go ") {
            let version = rest.trim();
            if version.starts_with(|c: char| c.is_ascii_digit()) {
                return Some(Detected {
                    version: version.to_string(),
                    manifest: "go.mod".to_string(),
                });
            }
        }
    }
    None
}

fn node(project: &Path) -> Option<Detected> {
    if let Some(text) = read(&project.join(".nvmrc")) {
        let version = clean(text.lines().next().unwrap_or(""));
        if version.starts_with(|c: char| c.is_ascii_digit()) {
            return Some(Detected {
                version,
                manifest: ".nvmrc".to_string(),
            });
        }
    }
    if let Some(text) = read(&project.join("package.json"))
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(range) = value
            .get("engines")
            .and_then(|engines| engines.get("node"))
            .and_then(|node| node.as_str())
    {
        // `engines.node` is a range; take its lower bound as the pin.
        if let Some(version) = first_version(range) {
            return Some(Detected {
                version,
                manifest: "package.json".to_string(),
            });
        }
    }
    None
}

fn python(project: &Path) -> Option<Detected> {
    if let Some(text) = read(&project.join(".python-version")) {
        let version = clean(text.lines().next().unwrap_or(""));
        if version.starts_with(|c: char| c.is_ascii_digit()) {
            return Some(Detected {
                version,
                manifest: ".python-version".to_string(),
            });
        }
    }
    if let Some(text) = read(&project.join("pyproject.toml"))
        && let Ok(value) = toml::from_str::<toml::Value>(&text)
        && let Some(range) = value
            .get("project")
            .and_then(|project| project.get("requires-python"))
            .and_then(|range| range.as_str())
        && let Some(version) = first_version(range)
    {
        return Some(Detected {
            version,
            manifest: "pyproject.toml".to_string(),
        });
    }
    None
}

fn java(project: &Path) -> Option<Detected> {
    let text = read(&project.join("pom.xml"))?;
    for tag in [
        "maven.compiler.release",
        "maven.compiler.target",
        "maven.compiler.source",
        "java.version",
        "release",
    ] {
        if let Some(value) = tag_value(&text, tag) {
            let version = clean(&value);
            if version.starts_with(|c: char| c.is_ascii_digit()) {
                return Some(Detected {
                    version,
                    manifest: "pom.xml".to_string(),
                });
            }
        }
    }
    None
}

/// A .NET channel from a declared version: `10.0.100` → `10.0`, `8` → `8.0`.
fn channel_of(version: &str) -> Option<String> {
    let version = clean(version);
    let mut parts = version.split('.');
    let major = parts.next()?;
    if major.is_empty() || !major.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let minor: String = parts
        .next()
        .unwrap_or("0")
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let minor = if minor.is_empty() {
        "0"
    } else {
        minor.as_str()
    };
    Some(format!("{major}.{minor}"))
}

/// The .NET channel a project targets, from `global.json` then a `.csproj`.
fn dotnet(project: &Path) -> Option<Detected> {
    if let Some(text) = read(&project.join("global.json"))
        && let Ok(value) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(version) = value
            .get("sdk")
            .and_then(|sdk| sdk.get("version"))
            .and_then(|version| version.as_str())
        && let Some(channel) = channel_of(version)
    {
        return Some(Detected {
            version: channel,
            manifest: "global.json".to_string(),
        });
    }
    target_framework(project)
}

/// The `.NET` channel from a project file's `TargetFramework(s)`, if any.
fn target_framework(project: &Path) -> Option<Detected> {
    for entry in std::fs::read_dir(project).ok()?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("csproj") {
            continue;
        }
        let Some(text) = read(&path) else {
            continue;
        };
        let Some(list) =
            tag_value(&text, "TargetFrameworks").or_else(|| tag_value(&text, "TargetFramework"))
        else {
            continue;
        };
        let Some(channel) = list.split(';').map(str::trim).find_map(framework_channel) else {
            continue;
        };
        let manifest = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("project.csproj")
            .to_string();
        return Some(Detected {
            version: channel,
            manifest,
        });
    }
    None
}

/// `net10.0`, `net8.0-windows`, `netcoreapp3.1` → `10.0`, `8.0`, `3.1`.
/// `.NET Framework` monikers such as `net48` have no dot and are ignored.
fn framework_channel(moniker: &str) -> Option<String> {
    let lower = moniker.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("netcoreapp")
        .or_else(|| lower.strip_prefix("net"))?;
    if !rest.contains('.') {
        return None;
    }
    channel_of(rest)
}

/// The PHP minor a project targets, from `.php-version` then `composer.json`.
fn php(project: &Path) -> Option<Detected> {
    if let Some(text) = read(&project.join(".php-version")) {
        let version = clean(text.lines().next().unwrap_or(""));
        if let Some(minor) = channel_of(&version) {
            return Some(Detected {
                version: minor,
                manifest: ".php-version".to_string(),
            });
        }
    }
    let text = read(&project.join("composer.json"))?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let platform = value
        .get("config")
        .and_then(|config| config.get("platform"))
        .and_then(|platform| platform.get("php"))
        .and_then(|version| version.as_str());
    let require = value
        .get("require")
        .and_then(|require| require.get("php"))
        .and_then(|version| version.as_str());
    for raw in platform.into_iter().chain(require) {
        if let Some(version) = first_version(raw)
            && let Some(minor) = channel_of(&version)
        {
            return Some(Detected {
                version: minor,
                manifest: "composer.json".to_string(),
            });
        }
    }
    None
}

/// The Ruby minor a project targets, from `.ruby-version`, `Gemfile` or
/// `.tool-versions`.
fn ruby(project: &Path) -> Option<Detected> {
    if let Some(text) = read(&project.join(".ruby-version"))
        && let Some(version) = first_version(&text)
        && let Some(minor) = channel_of(&version)
    {
        return Some(Detected {
            version: minor,
            manifest: ".ruby-version".to_string(),
        });
    }
    if let Some(text) = read(&project.join("Gemfile"))
        && let Some(minor) = gemfile_ruby(&text)
    {
        return Some(Detected {
            version: minor,
            manifest: "Gemfile".to_string(),
        });
    }
    if let Some(text) = read(&project.join(".tool-versions"))
        && let Some(minor) = tool_versions_ruby(&text)
    {
        return Some(Detected {
            version: minor,
            manifest: ".tool-versions".to_string(),
        });
    }
    None
}

/// The `ruby "3.4.1"` line of a `Gemfile`.
fn gemfile_ruby(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("ruby") else {
            continue;
        };
        let separated = rest.is_empty() || rest.starts_with([' ', '\t', '"', '\'']);
        if !separated {
            continue;
        }
        if let Some(version) = first_version(rest)
            && let Some(minor) = channel_of(&version)
        {
            return Some(minor);
        }
    }
    None
}

/// The `ruby 3.4.1` line of an asdf `.tool-versions`.
fn tool_versions_ruby(text: &str) -> Option<String> {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if parts.next() != Some("ruby") {
            continue;
        }
        if let Some(version) = parts.next()
            && let Some(minor) = channel_of(version)
        {
            return Some(minor);
        }
    }
    None
}

/// The text inside the first `<tag>…</tag>` pair, trimmed.
fn tag_value(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    let value = xml[start..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target/pin-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rust_reads_toolchain_file_before_cargo() {
        let dir = scratch("rust");
        std::fs::write(
            dir.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"1.80.0\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nrust-version = \"1.75.0\"\n",
        )
        .unwrap();
        assert_eq!(
            detect(&dir, "rust"),
            Some(Detected {
                version: "1.80.0".to_string(),
                manifest: "rust-toolchain.toml".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rust_channel_is_not_a_pin() {
        let dir = scratch("rust-channel");
        std::fs::write(
            dir.join("rust-toolchain.toml"),
            "[toolchain]\nchannel = \"stable\"\n",
        )
        .unwrap();
        assert_eq!(detect(&dir, "rust"), None);
        std::fs::write(dir.join("rust-toolchain"), "nightly\n").unwrap();
        assert_eq!(detect(&dir, "rust"), None);
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nrust-version = \"1.75.0\"\n",
        )
        .unwrap();
        assert_eq!(detect(&dir, "rust").unwrap().version, "1.75.0");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rust_reads_plain_toolchain_file() {
        let dir = scratch("rust-plain");
        std::fs::write(dir.join("rust-toolchain"), "v1.75.0\n").unwrap();
        assert_eq!(
            detect(&dir, "rust"),
            Some(Detected {
                version: "1.75.0".to_string(),
                manifest: "rust-toolchain".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rust_falls_back_to_cargo_rust_version() {
        let dir = scratch("rust-cargo");
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nrust-version = \"1.75.0\"\n",
        )
        .unwrap();
        assert_eq!(detect(&dir, "rust").unwrap().version, "1.75.0");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn go_reads_the_go_directive() {
        let dir = scratch("go");
        std::fs::write(
            dir.join("go.mod"),
            "module example.com/x\n\ngo 1.23.4\n\ntoolchain go1.24.0\n",
        )
        .unwrap();
        assert_eq!(detect(&dir, "go").unwrap().version, "1.23.4");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn node_prefers_nvmrc_then_engines() {
        let dir = scratch("node");
        std::fs::write(
            dir.join("package.json"),
            "{\"engines\":{\"node\":\">=20.9\"}}",
        )
        .unwrap();
        assert_eq!(detect(&dir, "node").unwrap().version, "20.9");
        std::fs::write(dir.join(".nvmrc"), "v22.1.0\n").unwrap();
        assert_eq!(detect(&dir, "node").unwrap().version, "22.1.0");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn python_reads_version_file_then_requires_python() {
        let dir = scratch("python");
        std::fs::write(
            dir.join("pyproject.toml"),
            "[project]\nrequires-python = \">=3.12\"\n",
        )
        .unwrap();
        assert_eq!(detect(&dir, "python").unwrap().version, "3.12");
        std::fs::write(dir.join(".python-version"), "3.13.1\n").unwrap();
        assert_eq!(detect(&dir, "python").unwrap().version, "3.13.1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn java_reads_the_release_property() {
        let dir = scratch("java");
        std::fs::write(
            dir.join("pom.xml"),
            "<project><properties><maven.compiler.release>21</maven.compiler.release>\
             </properties></project>",
        )
        .unwrap();
        assert_eq!(detect(&dir, "java").unwrap().version, "21");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn package_pin_reads_cargo_manifest() {
        let dir = scratch("pkg-cargo");
        std::fs::write(
            dir.join("Cargo.toml"),
            "[dependencies]\nserde = \"1.0.200\"\n",
        )
        .unwrap();
        assert_eq!(
            detect_package(&dir, "rust", "serde"),
            Some(Detected {
                version: "1.0.200".to_string(),
                manifest: "Cargo.toml".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn package_pin_reads_requirements() {
        let dir = scratch("pkg-pypi");
        std::fs::write(dir.join("requirements.txt"), "serde==1.0.200").unwrap();
        assert_eq!(
            detect_package(&dir, "python", "serde"),
            Some(Detected {
                version: "1.0.200".to_string(),
                manifest: "requirements.txt".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn package_pin_reads_package_json() {
        let dir = scratch("pkg-npm");
        std::fs::write(
            dir.join("package.json"),
            "{\"dependencies\":{\"react\":\"18.2.0\"}}",
        )
        .unwrap();
        assert_eq!(
            detect_package(&dir, "node", "react"),
            Some(Detected {
                version: "18.2.0".to_string(),
                manifest: "package.json".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dotnet_reads_global_json_sdk_version() {
        let dir = scratch("dotnet-global");
        std::fs::write(
            dir.join("global.json"),
            "{\"sdk\":{\"version\":\"10.0.404\"}}",
        )
        .unwrap();
        assert_eq!(
            detect(&dir, "dotnet"),
            Some(Detected {
                version: "10.0".to_string(),
                manifest: "global.json".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dotnet_falls_back_to_target_framework() {
        let dir = scratch("dotnet-csproj");
        std::fs::write(
            dir.join("app.csproj"),
            "<Project><PropertyGroup>\n  <TargetFramework>net8.0-windows</TargetFramework>\n</PropertyGroup></Project>",
        )
        .unwrap();
        assert_eq!(
            detect(&dir, "dotnet"),
            Some(Detected {
                version: "8.0".to_string(),
                manifest: "app.csproj".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dotnet_ignores_framework_monikers_without_dot() {
        let dir = scratch("dotnet-framework");
        std::fs::write(
            dir.join("old.csproj"),
            "<Project><PropertyGroup><TargetFramework>net48</TargetFramework></PropertyGroup></Project>",
        )
        .unwrap();
        assert_eq!(detect(&dir, "dotnet"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn php_reads_php_version_file() {
        let dir = scratch("php-version");
        std::fs::write(dir.join(".php-version"), "8.3.1\n").unwrap();
        assert_eq!(
            detect(&dir, "php"),
            Some(Detected {
                version: "8.3".to_string(),
                manifest: ".php-version".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn php_reads_composer_constraint() {
        let dir = scratch("php-composer");
        std::fs::write(
            dir.join("composer.json"),
            "{\"require\":{\"php\":\">=8.1\"}}",
        )
        .unwrap();
        assert_eq!(
            detect(&dir, "php"),
            Some(Detected {
                version: "8.1".to_string(),
                manifest: "composer.json".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ruby_reads_ruby_version_file() {
        let dir = scratch("ruby-version");
        std::fs::write(dir.join(".ruby-version"), "3.4.1\n").unwrap();
        assert_eq!(
            detect(&dir, "ruby"),
            Some(Detected {
                version: "3.4".to_string(),
                manifest: ".ruby-version".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ruby_reads_gemfile() {
        let dir = scratch("ruby-gemfile");
        std::fs::write(
            dir.join("Gemfile"),
            "source 'https://rubygems.org'\nruby \"3.3.9\"\n",
        )
        .unwrap();
        assert_eq!(
            detect(&dir, "ruby"),
            Some(Detected {
                version: "3.3".to_string(),
                manifest: "Gemfile".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ruby_reads_tool_versions() {
        let dir = scratch("ruby-tool-versions");
        std::fs::write(dir.join(".tool-versions"), "nodejs 20.0.0\nruby 3.4.1\n").unwrap();
        assert_eq!(
            detect(&dir, "ruby"),
            Some(Detected {
                version: "3.4".to_string(),
                manifest: ".tool-versions".to_string(),
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_ecosystem_and_missing_files_are_none() {
        let dir = scratch("empty");
        assert_eq!(detect(&dir, "rust"), None);
        assert_eq!(detect(&dir, "cobol"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
