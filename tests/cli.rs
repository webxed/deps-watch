//! CLI integration tests: exit codes, hints and `mcp-config` shapes.

use std::process::Command;

fn exe() -> &'static str {
    env!("CARGO_BIN_EXE_deps-watch")
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(exe())
        .args(args)
        .output()
        .expect("spawn deps-watch")
}

/// A project with a manifest but no dependencies, so scans stay offline.
fn tmp_project() -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/cli-test/proj");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    dir
}

#[test]
fn help_and_version() {
    let out = run(&["--help"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("USAGE"));
    assert!(stdout.contains("mcp-config"));
    assert!(stdout.contains("Config docs"));

    let out = run(&["--version"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("deps-watch"));
}

#[test]
fn bare_invocation_prints_help() {
    let out = run(&[]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("USAGE"));
}

#[test]
fn unknown_option_hints_and_exits_2() {
    let out = run(&["--bogus"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown option"));
}

#[test]
fn missing_project_hints_and_exits_2() {
    let out = run(&["--json"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("missing <project>"));
}

#[test]
fn mcp_config_shapes() {
    let out = run(&["mcp-config"]);
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("context_servers"));
    assert!(s.contains("\"args\""));

    let out = run(&["mcp-config", "--target", "claude"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("mcpServers"));

    let out = run(&["mcp-config", "--target", "opencode"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"servers\""));

    let out = run(&["mcp-config", "--target", "vscode"]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"stdio\""));

    let out = run(&["mcp-config", "--target", "dsh"]);
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("dsh-mcp-client"));
    assert!(s.contains("transport: stdio"));

    let out = run(&["mcp-config", "--target", "bogus"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown --target"));
    assert!(String::from_utf8_lossy(&out.stdout).contains("context_servers"));
}

#[test]
fn missing_flag_value_does_not_swallow_next_flag() {
    let dir = tmp_project();
    let out = Command::new(exe())
        .arg(&dir)
        .args(["--timeout", "--json", "--no-cache"])
        .output()
        .expect("spawn deps-watch");

    assert!(out.status.success(), "status: {:?}", out.status);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("hint: --timeout"), "stderr: {stderr}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.trim_start().starts_with('{'), "stdout: {stdout}");
    assert!(stdout.contains("\"total\""), "stdout: {stdout}");
}

#[test]
fn equals_form_flags_are_supported() {
    let dir = tmp_project();
    let out = Command::new(exe())
        .arg(&dir)
        .args(["--timeout=5", "--json", "--no-cache"])
        .output()
        .expect("spawn deps-watch");

    assert!(out.status.success(), "status: {:?}", out.status);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.trim_start().starts_with('{'), "stdout: {stdout}");

    let out = run(&["mcp-config", "--target=claude"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("mcpServers"));
}
