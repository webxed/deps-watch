//! `upgrade ruby` end to end, offline: the releases table and NEWS from
//! fixtures.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ruby")
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-ruby-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn seed_cache(cache: &Path) {
    let pages = [
        (
            deps_watch::upgrade_ruby::RELEASES_URL.to_string(),
            "releases.html",
        ),
        (deps_watch::upgrade_ruby::news_url("3.4"), "news_3_4.md"),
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
        .arg("ruby")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade ruby")
}

#[test]
fn offline_build_renders_the_package() {
    let out = work("offline");
    let cache = work("offline-cache");
    seed_cache(&cache);

    let result = run(&[
        "--from",
        "3.3",
        "--to",
        "3.4",
        "--offline",
        "--quiet",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );

    let skill = std::fs::read_to_string(out.join("SKILL.md")).unwrap();
    assert!(skill.contains("# ruby: 3.3 → 3.4"), "{skill}");
    assert!(skill.contains("Ecosystem: `ruby`"), "{skill}");
    // The "Language changes" bullets become upgrade actions.
    assert!(skill.contains("block parameter"), "{skill}");

    let version = std::fs::read_to_string(out.join("references/versions/3.4.md")).unwrap();
    assert!(version.contains("# ruby 3.4"), "{version}");
    assert!(version.contains("Released: 2025-12-25"), "{version}");
    assert!(version.contains("Language changes"), "{version}");

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["package"]["ecosystem"], "ruby");
    assert_eq!(manifest["package"]["kind"], "language");
    assert_eq!(manifest["range"]["from"], "3.3");
    assert_eq!(manifest["range"]["to"], "3.4");
    assert_eq!(manifest["latest"], "4.0");
}

#[test]
fn missing_from_is_reported() {
    let out = work("missing-from");
    let cache = work("missing-from-cache");
    seed_cache(&cache);
    let result = run(&[
        "--out",
        out.to_str().unwrap(),
        "--offline",
        "--quiet",
        "--cache-dir",
        cache.to_str().unwrap(),
    ]);
    assert!(!result.status.success());
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("--from is required"), "{stderr}");
}
