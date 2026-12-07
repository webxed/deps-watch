//! `upgrade go` end to end, offline: release page and notes seeded from fixtures.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go")
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-go-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_cache(cache: &Path) {
    let pages = [
        (deps_watch::upgrade_go::RELEASES_URL, "releases.html"),
        ("https://go.dev/doc/go1.23", "go1.23.html"),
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
        .arg("go")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade go")
}

#[test]
fn offline_build_renders_the_package() {
    let out = work("offline");
    let cache = work("offline-cache");
    seed_cache(&cache);

    let result = run(&[
        "--from",
        "1.22",
        "--to",
        "1.23",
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
    assert!(skill.contains("# go: 1.22 → 1.23"), "{skill}");
    assert!(skill.contains("Ecosystem: `go`"), "{skill}");
    assert!(skill.contains("toolchain version"), "{skill}");
    assert!(
        skill.contains("range") && skill.contains("for-range"),
        "language highlights: {skill}"
    );
    assert!(
        !skill.contains("func(func() bool)"),
        "code blocks must not become highlights: {skill}"
    );

    assert!(out.join("references/versions/1.23.md").is_file());
    let notes = std::fs::read_to_string(out.join("references/versions/1.23.md")).unwrap();
    assert!(notes.contains("### Standard library"), "{notes}");
    assert!(!notes.contains("Ports"), "{notes}");

    let availability = std::fs::read_to_string(out.join("references/availability.md")).unwrap();
    assert!(availability.contains("unique"), "{availability}");
    assert!(availability.contains("structs"), "{availability}");

    let compatibility = std::fs::read_to_string(out.join("references/compatibility.md")).unwrap();
    assert!(
        compatibility.contains("No compatibility notes"),
        "{compatibility}"
    );

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["package"]["ecosystem"], "go");
    assert_eq!(manifest["package"]["name"], "go");
    assert_eq!(manifest["range"]["from"], "1.22");
    assert_eq!(manifest["range"]["to"], "1.23");
    assert_eq!(manifest["latest"], "1.23");
}

#[test]
fn cargo_toml_is_not_applicable() {
    let out = work("cargo-toml");
    let result = run(&["--cargo-toml", "Cargo.toml", "--out", out.to_str().unwrap()]);
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("not supported for Go"),
        "clear message expected"
    );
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
