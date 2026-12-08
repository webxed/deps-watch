//! `upgrade dotnet` end to end, offline: the release index is seeded from a fixture.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dotnet")
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-dotnet-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_cache(cache: &Path) {
    let path = deps_watch::upgrade::cache_file(cache, deps_watch::upgrade_dotnet::INDEX_URL);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::copy(fixtures().join("releases-index.json"), &path).unwrap();
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(exe())
        .arg("upgrade")
        .arg("dotnet")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade dotnet")
}

#[test]
fn offline_build_renders_the_package() {
    let out = work("offline");
    let cache = work("offline-cache");
    seed_cache(&cache);

    let result = run(&[
        "--from",
        "8.0",
        "--to",
        "10.0",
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
    assert!(skill.contains("# dotnet: 8.0 → 10.0"), "{skill}");
    assert!(skill.contains("Ecosystem: `dotnet`"), "{skill}");
    assert!(
        skill.contains("runtime version"),
        "runtime wording: {skill}"
    );
    assert!(
        skill.contains("Target .NET 10.0 (LTS)"),
        "highlights: {skill}"
    );

    assert!(out.join("references/versions/9.0.md").is_file());
    let notes = std::fs::read_to_string(out.join("references/versions/10.0.md")).unwrap();
    assert!(notes.contains("Release type:** LTS"), "{notes}");
    assert!(notes.contains("Latest SDK:** 10.0.404"), "{notes}");
    assert!(notes.contains("end of support 2028-11-14"), "{notes}");

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["package"]["ecosystem"], "dotnet");
    assert_eq!(manifest["package"]["kind"], "runtime");
    assert_eq!(manifest["range"]["from"], "8.0");
    assert_eq!(manifest["range"]["to"], "10.0");
    assert_eq!(manifest["latest"], "11.0");
}

#[test]
fn project_pin_supplies_the_start_channel() {
    let out = work("project-out");
    let cache = work("project-cache");
    let project = work("project");
    seed_cache(&cache);
    std::fs::write(
        project.join("global.json"),
        "{\"sdk\":{\"version\":\"10.0.404\"}}",
    )
    .unwrap();

    let result = run(&[
        "--project",
        project.to_str().unwrap(),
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
    assert!(skill.contains("# dotnet: 10.0 → 11.0"), "{skill}");
}

#[test]
fn missing_from_is_reported() {
    let cache = work("missing-from-cache");
    seed_cache(&cache);
    let result = run(&[
        "--offline",
        "--quiet",
        "--cache-dir",
        cache.to_str().unwrap(),
    ]);
    assert!(!result.status.success());
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("--from is required"), "{stderr}");
}
