//! `upgrade rust` end to end, offline: the adapter reads pages seeded into the
//! on-disk cache from the fixtures captured from releases.rs.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/releases-rs")
}

/// A clean directory under `target/`, so parallel runs cannot collide.
fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-rust-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Put the fixture pages where `--offline` expects them.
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

fn run(args: &[&str]) -> std::process::Output {
    Command::new(exe())
        .arg("upgrade")
        .arg("rust")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade rust")
}

#[test]
fn offline_build_renders_the_package() {
    let out = work("offline");
    let cache = work("offline-cache");
    seed_cache(&cache);

    let result = run(&[
        "--from",
        "1.99.0",
        "--to",
        "1.100.0",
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
    assert!(skill.contains("# rust: 1.99.0 → 1.100.0"), "{skill}");
    assert!(skill.contains("toolchain version"), "{skill}");
    assert!(out.join("references/versions/1.100.0.md").is_file());
    assert!(out.join("references/availability.md").is_file());
    assert!(out.join("references/compatibility.md").is_file());

    let notes = std::fs::read_to_string(out.join("references/versions/1.100.0.md")).unwrap();
    assert!(notes.contains("### Language"), "{notes}");
    assert!(notes.contains("`#[repr(..)]` attributes"), "{notes}");

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["package"]["name"], "rust");
    assert_eq!(manifest["package"]["kind"], "language");
    assert_eq!(manifest["range"]["from"], "1.99.0");
    assert_eq!(manifest["range"]["to"], "1.100.0");
    assert_eq!(manifest["latest"], "1.100.1");
}

#[test]
fn offline_without_cache_fails_clearly() {
    let out = work("empty");
    let cache = work("empty-cache");
    let result = run(&[
        "--from",
        "1.99.0",
        "--offline",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("not cached"), "{stderr}");
}

#[test]
fn cargo_toml_supplies_the_starting_version() {
    let out = work("msrv");
    let cache = work("msrv-cache");
    seed_cache(&cache);
    let cargo = out.parent().unwrap().join("msrv-cache/Cargo.toml");
    std::fs::write(
        &cargo,
        "[package]\nname = \"x\"\nversion = \"0.1.0\"\nrust-version = \"1.99\"\n",
    )
    .unwrap();

    let result = run(&[
        "--cargo-toml",
        cargo.to_str().unwrap(),
        "--to",
        "1.100.0",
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
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["range"]["from"], "1.99.0");
}

#[test]
fn spec_out_writes_the_neutral_spec() {
    let out = work("spec");
    let cache = work("spec-cache");
    seed_cache(&cache);
    let spec = out.join("rust.json");

    let result = run(&[
        "--from",
        "1.99.0",
        "--to",
        "1.100.0",
        "--offline",
        "--quiet",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
        "--spec-out",
        spec.to_str().unwrap(),
    ]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    let spec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&spec).unwrap()).unwrap();
    assert_eq!(spec["schema"], 1);
    assert_eq!(spec["ecosystem"], "rust");
    assert_eq!(spec["kind"], "language");
    assert_eq!(spec["releases"].as_array().unwrap().len(), 2);

    // The spec is a valid adapter input: rendering it directly works too.
    let out2 = work("spec-render");
    let rendered = Command::new(exe())
        .args(["upgrade"])
        .arg(spec_path(&out))
        .arg("--out")
        .arg(&out2)
        .output()
        .unwrap();
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
}

fn spec_path(dir: &Path) -> PathBuf {
    dir.join("rust.json")
}

#[test]
fn project_pin_supplies_the_starting_version() {
    let out = work("project");
    let cache = work("project-cache");
    let project = work("project-root");
    seed_cache(&cache);
    std::fs::write(
        project.join("rust-toolchain.toml"),
        "[toolchain]\nchannel = \"1.99.0\"\n",
    )
    .unwrap();

    let result = run(&[
        "--project",
        project.to_str().unwrap(),
        "--to",
        "1.100.0",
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
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["range"]["from"], "1.99.0");
    assert_eq!(manifest["range"]["to"], "1.100.0");
}

#[test]
fn project_and_cargo_toml_together_are_a_usage_error() {
    let out = work("both");
    let cache = work("both-cache");
    let project = work("both-root");
    seed_cache(&cache);

    let result = run(&[
        "--project",
        project.to_str().unwrap(),
        "--cargo-toml",
        "Cargo.toml",
        "--offline",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("either --project or --cargo-toml"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn project_without_a_pin_is_a_usage_error() {
    let out = work("no-pin");
    let cache = work("no-pin-cache");
    let project = work("no-pin-root");
    seed_cache(&cache);

    let result = run(&[
        "--project",
        project.to_str().unwrap(),
        "--to",
        "1.100.0",
        "--offline",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("no rust version pin found"),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn unknown_option_is_a_usage_error() {
    let out = work("usage");
    let result = run(&["--nope", "--out", out.to_str().unwrap()]);
    assert_eq!(result.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&result.stderr).contains("unknown option"));
}
