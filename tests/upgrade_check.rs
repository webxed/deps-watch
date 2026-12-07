//! `upgrade check`: integrity of a rendered package and drift against the
//! current stable, end to end with the fixture cache.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/releases-rs")
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-check-e2e")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_cache(cache: &Path) {
    let pages = [
        (deps_watch::upgrade_rust::INDEX_URL, "index.html"),
        ("https://releases.rs/docs/1.99.0/", "1.99.0.html"),
        ("https://releases.rs/docs/1.99.1/", "1.99.1.html"),
        ("https://releases.rs/docs/1.100.0/", "1.100.0.html"),
    ];
    for (url, file) in pages {
        let path = deps_watch::upgrade_rust::cache_file(cache, url);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(fixtures().join(file), &path).unwrap();
    }
}

/// Build the package once; the caller then runs `check` variants against it.
fn build_package(out: &Path, cache: &Path) {
    let result = Command::new(exe())
        .args(["upgrade", "rust", "--from", "1.99.0", "--to", "1.100.0"])
        .args(["--offline", "--quiet", "--cache-dir"])
        .arg(cache)
        .arg("--out")
        .arg(out)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

fn check(args: &[&Path]) -> std::process::Output {
    Command::new(exe())
        .arg("upgrade")
        .arg("check")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade check")
}

#[test]
fn drift_is_reported_against_the_covered_range() {
    let out = work("drift");
    let cache = work("drift-cache");
    seed_cache(&cache);
    build_package(&out, &cache);

    let result = check(&[
        Path::new("--dir"),
        &out,
        Path::new("--offline"),
        Path::new("--cache-dir"),
        &cache,
    ]);
    // The package stops at 1.100.0; the index says stable is 1.100.1.
    assert_eq!(result.status.code(), Some(4));
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("current stable: 1.100.1"), "{stdout}");
    assert!(stdout.contains("drift:"), "{stdout}");
}

#[test]
fn local_check_ignores_the_registry() {
    let out = work("local");
    let cache = work("local-cache");
    seed_cache(&cache);
    build_package(&out, &cache);

    let result = check(&[Path::new("--dir"), &out, Path::new("--local")]);
    assert_eq!(result.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("not checked"), "{stdout}");
    assert!(!stdout.contains("drift:"), "{stdout}");
}

#[test]
fn tampering_makes_the_check_fail() {
    let out = work("tamper");
    let cache = work("tamper-cache");
    seed_cache(&cache);
    build_package(&out, &cache);
    std::fs::write(out.join("SKILL.md"), "# hand edited\n").unwrap();

    let result = check(&[Path::new("--dir"), &out, Path::new("--local")]);
    assert_eq!(result.status.code(), Some(4));
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.contains("mismatched: SKILL.md"), "{stdout}");
}

#[test]
fn json_report_is_machine_readable() {
    let out = work("json");
    let cache = work("json-cache");
    seed_cache(&cache);
    build_package(&out, &cache);

    let result = check(&[
        Path::new("--dir"),
        &out,
        Path::new("--local"),
        Path::new("--json"),
    ]);
    assert_eq!(result.status.code(), Some(0));
    let report: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&result.stdout)).unwrap();
    assert_eq!(report["package"]["name"], "rust");
    assert_eq!(report["known"], "1.100.0");
    assert_eq!(report["documents"]["checked"], 5);
    assert_eq!(report["drift"], false);
}

#[test]
fn markdown_report_is_rendered() {
    let out = work("markdown");
    let cache = work("markdown-cache");
    seed_cache(&cache);
    build_package(&out, &cache);

    let result = check(&[
        Path::new("--dir"),
        &out,
        Path::new("--local"),
        Path::new("--format"),
        Path::new("markdown"),
    ]);
    assert_eq!(result.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&result.stdout);
    assert!(stdout.starts_with("### upgrade package: rust"), "{stdout}");
    assert!(
        stdout.contains("| documents | 5 checked, 0 mismatched, 0 missing |"),
        "{stdout}"
    );
    assert!(stdout.contains("| drift | no |"), "{stdout}");
}

#[test]
fn a_missing_manifest_is_an_error() {
    let out = work("missing");
    let result = check(&[Path::new("--dir"), &out, Path::new("--local")]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("manifest.json"));
}

#[test]
fn unknown_option_is_a_usage_error() {
    let result = Command::new(exe())
        .args(["upgrade", "check", "--nope"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&result.stderr).contains("unknown option"));
}
