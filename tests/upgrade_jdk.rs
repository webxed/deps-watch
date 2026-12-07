//! `upgrade jdk` end to end, offline: archive and project pages from fixtures.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/jdk")
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-jdk-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_cache(cache: &Path) {
    let pages = [
        (deps_watch::upgrade_jdk::ARCHIVE_URL, "archive.html"),
        ("https://openjdk.org/projects/jdk/23/", "23.html"),
        ("https://openjdk.org/projects/jdk/24/", "24.html"),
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
        .arg("jdk")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade jdk")
}

#[test]
fn offline_build_renders_the_package() {
    let out = work("offline");
    let cache = work("offline-cache");
    seed_cache(&cache);

    let result = run(&[
        "--from",
        "22",
        "--to",
        "24",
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
    assert!(skill.contains("# openjdk: 22 → 24"), "{skill}");
    assert!(skill.contains("Ecosystem: `java`"), "{skill}");
    assert!(skill.contains("JEP 470"), "highlights carry JEPs: {skill}");
    assert!(
        skill.contains("2024-09-17"),
        "GA date from the schedule: {skill}"
    );

    assert!(out.join("references/versions/23.md").is_file());
    assert!(out.join("references/versions/24.md").is_file());
    let notes = std::fs::read_to_string(out.join("references/versions/23.md")).unwrap();
    assert!(notes.contains("### Features (JEPs)"), "{notes}");
    assert!(notes.contains("JEP 470: PEM Encodings"), "{notes}");

    let compatibility = std::fs::read_to_string(out.join("references/compatibility.md")).unwrap();
    assert!(
        compatibility.contains("Deprecate the Applet API for Removal"),
        "{compatibility}"
    );
    assert!(
        compatibility.contains("Remove the 32-bit"),
        "{compatibility}"
    );

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["package"]["ecosystem"], "java");
    assert_eq!(manifest["package"]["name"], "openjdk");
    assert_eq!(manifest["range"]["from"], "22");
    assert_eq!(manifest["range"]["to"], "24");
    assert_eq!(manifest["latest"], "27");
}

#[test]
fn jdk_8_is_rejected_with_an_explanation() {
    let out = work("old");
    let result = run(&["--from", "8", "--to", "11", "--out", out.to_str().unwrap()]);
    assert_eq!(result.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("expected a JDK major"), "{stderr}");
}

#[test]
fn cargo_toml_is_not_applicable() {
    let out = work("cargo-toml");
    let result = run(&["--cargo-toml", "Cargo.toml", "--out", out.to_str().unwrap()]);
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("not supported for the JDK"),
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
