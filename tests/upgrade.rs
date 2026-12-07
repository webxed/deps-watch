//! `upgrade` subcommand: renders the shared upgrade-knowledge layout from a
//! neutral JSON spec produced by an adapter.

use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/upgrade-spec.json")
}

/// A clean output directory under `target/`, so parallel runs cannot collide.
fn out_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/upgrade-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(args: &[&Path]) -> std::process::Output {
    Command::new(exe())
        .arg("upgrade")
        .args(args)
        .output()
        .expect("spawn deps-watch upgrade")
}

#[test]
fn renders_the_package_and_manifest() {
    let out = out_dir("package");
    let result = run(&[&fixture(), Path::new("--out"), &out]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    let skill = std::fs::read_to_string(out.join("SKILL.md")).unwrap();
    assert!(skill.contains("# acme-platform: 2.4.0 → 3.1.0"), "{skill}");
    assert!(skill.contains("Migrate `/v1` callers to `/v2`"), "{skill}");
    assert!(skill.contains("runtime version"), "{skill}");

    assert!(out.join("references/versions/3.0.0.md").is_file());
    assert!(out.join("references/versions/3.1.0.md").is_file());
    assert!(out.join("references/availability.md").is_file());
    assert!(out.join("references/compatibility.md").is_file());

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["schema"], 1);
    assert_eq!(manifest["package"]["name"], "acme-platform");
    assert_eq!(manifest["range"]["from"], "2.4.0");
    let documents = manifest["documents"].as_array().unwrap();
    assert_eq!(documents.len(), 5);
    for document in documents {
        assert_eq!(document["sha256"].as_str().unwrap().len(), 64);
        assert!(out.join(document["path"].as_str().unwrap()).is_file());
    }
}

#[test]
fn rerun_prunes_stale_version_notes() {
    let out = out_dir("prune");
    let stale = out.join("references/versions/1.0.0.md");
    std::fs::create_dir_all(stale.parent().unwrap()).unwrap();
    std::fs::write(&stale, "# stale\n").unwrap();

    let result = run(&[&fixture(), Path::new("--out"), &out]);
    assert!(result.status.success());
    assert!(!stale.exists(), "stale version notes must be pruned");
    assert!(out.join("references/versions/3.0.0.md").is_file());
}

#[test]
fn json_flag_prints_the_manifest() {
    let out = out_dir("json");
    let result = Command::new(exe())
        .arg("upgrade")
        .arg(fixture())
        .arg("--out")
        .arg(&out)
        .arg("--json")
        .output()
        .unwrap();
    assert!(result.status.success());
    let stdout = String::from_utf8_lossy(&result.stdout);
    let manifest: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(manifest["package"]["name"], "acme-platform");
}

#[test]
fn bad_spec_fails_with_exit_1() {
    let out = out_dir("bad");
    let spec = out.join("spec.json");
    std::fs::write(&spec, r#"{"ecosystem": "rust", "surprise": 1}"#).unwrap();

    let result = run(&[&spec, Path::new("--out"), &out]);
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("error:"));
}

#[test]
fn missing_spec_fails_with_usage() {
    let out = out_dir("usage");
    let result = run(&[Path::new("--out"), &out]);
    assert_eq!(result.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("needs a spec file"),
        "usage hint expected"
    );
}

#[test]
fn help_documents_the_upgrade_command() {
    let out = Command::new(exe()).arg("--help").output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("deps-watch upgrade"), "{stdout}");
    assert!(stdout.contains("UPGRADE KNOWLEDGE"), "{stdout}");
}
