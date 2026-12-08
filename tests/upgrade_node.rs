//! `upgrade node` end to end, offline: index and changelog seeded from fixtures.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/node")
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-node-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_cache(cache: &Path) {
    let pages = [
        (deps_watch::upgrade_node::INDEX_URL, "index.json"),
        (
            "https://raw.githubusercontent.com/nodejs/node/main/doc/changelogs/CHANGELOG_V22.md",
            "CHANGELOG_V22.md",
        ),
    ];
    for (url, file) in pages {
        let path = deps_watch::upgrade::cache_file(cache, url);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(fixtures().join(file), &path).unwrap();
    }
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(exe())
        .arg("upgrade")
        .arg("node")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade node")
}

#[test]
fn offline_build_renders_the_package() {
    let out = work("offline");
    let cache = work("offline-cache");
    seed_cache(&cache);

    let result = run(&[
        "--from",
        "20",
        "--to",
        "22",
        "--offline",
        "--quiet",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);

    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    let skill = std::fs::read_to_string(out.join("SKILL.md")).unwrap();
    assert!(skill.contains("# node: 20 → 22"), "{skill}");
    assert!(skill.contains("Ecosystem: `node`"), "{skill}");
    assert!(
        skill.contains("runtime version"),
        "runtime wording: {skill}"
    );
    assert!(skill.contains("require(esm)"), "highlights: {skill}");
    assert!(
        !skill.contains("a1b2c3d4e5"),
        "commit hashes must be stripped: {skill}"
    );

    assert!(out.join("references/versions/22.md").is_file());
    let notes = std::fs::read_to_string(out.join("references/versions/22.md")).unwrap();
    assert!(notes.contains("#### 22.0.0 (2024-04-24)"), "{notes}");
    assert!(!notes.contains("### Commits"), "{notes}");

    let compatibility = std::fs::read_to_string(out.join("references/compatibility.md")).unwrap();
    assert!(
        compatibility.contains("deps: update V8 to 12.4"),
        "{compatibility}"
    );
    assert!(!compatibility.contains("(SEMVER-MAJOR)"), "{compatibility}");

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["package"]["ecosystem"], "node");
    assert_eq!(manifest["package"]["kind"], "runtime");
    assert_eq!(manifest["range"]["to"], "22");
    assert_eq!(manifest["latest"], "22");
}

#[test]
fn pre_release_majors_are_not_offered() {
    let out = work("pre");
    let cache = work("pre-cache");
    seed_cache(&cache);
    // The fixture index has v27.0.0-alpha; 23..27 have no stable release.
    let result = run(&[
        "--from",
        "22",
        "--to",
        "27",
        "--offline",
        "--quiet",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("no Node.js releases"));
}

#[test]
fn cargo_toml_is_not_applicable() {
    let out = work("cargo-toml");
    let result = run(&["--cargo-toml", "Cargo.toml", "--out", out.to_str().unwrap()]);
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("not supported for Node"),
        "clear message expected"
    );
}

#[test]
fn project_with_cargo_toml_reports_the_unsupported_flag() {
    // The rust-only `--project`/`--cargo-toml` conflict must not mask the
    // adapter-specific "cargo-toml is not supported" reason.
    let out = work("both-flags");
    let result = run(&[
        "--project",
        ".",
        "--cargo-toml",
        "Cargo.toml",
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("not supported for Node"),
        "adapter-specific message expected"
    );
}

#[test]
fn project_pin_supplies_the_starting_version() {
    let out = work("project");
    let cache = work("project-cache");
    let project = work("project-root");
    seed_cache(&cache);
    std::fs::write(project.join(".nvmrc"), "20.11.0\n").unwrap();

    let result = run(&[
        "--project",
        project.to_str().unwrap(),
        "--to",
        "22",
        "--offline",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    // The note reports the raw pin the project carries; the adapter
    // normalizes it to the major the package covers.
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("using node 20.11.0 from .nvmrc"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["range"]["from"], "20");
    assert_eq!(manifest["range"]["to"], "22");
}

#[test]
fn missing_from_is_an_error_before_any_fetch() {
    let out = work("no-from");
    let cache = work("no-from-cache");
    let result = run(&[
        "--offline",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("--from"));
}
