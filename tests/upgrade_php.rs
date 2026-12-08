//! `upgrade php` end to end, offline: overview and a major map from fixtures.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/php")
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-php-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_cache(cache: &Path) {
    let pages = [
        (
            deps_watch::upgrade_php::RELEASES_URL.to_string(),
            "overview.json",
        ),
        (deps_watch::upgrade_php::major_url("8"), "8.json"),
    ];
    for (url, file) in pages {
        let path = deps_watch::upgrade::cache_file(cache, &url);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(fixtures().join(file), &path).unwrap();
    }
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(exe())
        .arg("upgrade")
        .arg("php")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade php")
}

#[test]
fn offline_build_renders_the_package() {
    let out = work("offline");
    let cache = work("offline-cache");
    seed_cache(&cache);

    let result = run(&[
        "--from",
        "8.2",
        "--to",
        "8.4",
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
    assert!(skill.contains("# php: 8.2 → 8.4"), "{skill}");
    assert!(skill.contains("Ecosystem: `php`"), "{skill}");
    assert!(skill.contains("Target PHP 8.4"), "highlights: {skill}");

    assert!(out.join("references/versions/8.3.md").is_file());
    let notes = std::fs::read_to_string(out.join("references/versions/8.4.md")).unwrap();
    assert!(
        notes.contains("Latest release:** 8.4.1 (2024-12-19)"),
        "{notes}"
    );
    assert!(notes.contains("security fixes"), "{notes}");
    assert!(notes.contains("8_4_1.php"), "release page: {notes}");

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["package"]["ecosystem"], "php");
    assert_eq!(manifest["package"]["kind"], "language");
    assert_eq!(manifest["range"]["from"], "8.2");
    assert_eq!(manifest["range"]["to"], "8.4");
    assert_eq!(manifest["latest"], "8.6");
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
