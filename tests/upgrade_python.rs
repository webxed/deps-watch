//! `upgrade python` end to end, offline: pages seeded into the cache from the
//! python.org fixtures.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/python")
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-python-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_cache(cache: &Path) {
    let pages = [
        (deps_watch::upgrade_python::RELEASES_URL, "releases.json"),
        (
            deps_watch::upgrade_python::WHATSNEW_INDEX_URL,
            "whatsnew-index.html",
        ),
        (
            "https://docs.python.org/3/whatsnew/3.13.html",
            "whatsnew-3.13.html",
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
        .arg("python")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade python")
}

#[test]
fn offline_build_renders_the_package() {
    let out = work("offline");
    let cache = work("offline-cache");
    seed_cache(&cache);

    let result = run(&[
        "--from",
        "3.12",
        "--to",
        "3.13",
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
    assert!(skill.contains("# cpython: 3.12 → 3.13"), "{skill}");
    assert!(skill.contains("Ecosystem: `python`"), "{skill}");
    assert!(out.join("references/versions/3.13.md").is_file());

    let notes = std::fs::read_to_string(out.join("references/versions/3.13.md")).unwrap();
    assert!(
        notes.contains("### A better interactive interpreter"),
        "{notes}"
    );
    assert!(!notes.contains("Porting to Python"), "porting is separate");

    let availability = std::fs::read_to_string(out.join("references/availability.md")).unwrap();
    assert!(availability.contains("dbm.sqlite3"), "{availability}");

    let compatibility = std::fs::read_to_string(out.join("references/compatibility.md")).unwrap();
    assert!(compatibility.contains("locals()"), "{compatibility}");

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["package"]["ecosystem"], "python");
    assert_eq!(manifest["package"]["name"], "cpython");
    assert_eq!(manifest["range"]["from"], "3.12");
    assert_eq!(manifest["range"]["to"], "3.13");
    assert_eq!(manifest["latest"], "3.13");
}

#[test]
fn offline_without_cache_fails_clearly() {
    let out = work("empty");
    let cache = work("empty-cache");
    let result = run(&[
        "--from",
        "3.12",
        "--offline",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("not cached"));
}

#[test]
fn cargo_toml_is_not_applicable() {
    let out = work("cargo-toml");
    let result = run(&["--cargo-toml", "Cargo.toml", "--out", out.to_str().unwrap()]);
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("not supported for Python"),
        "clear messsage expected"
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
