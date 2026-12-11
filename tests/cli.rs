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
fn project_in(name: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/cli-test")
        .join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"x\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    dir
}

fn tmp_project() -> std::path::PathBuf {
    project_in("proj")
}

fn cache_dir(name: &str) -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/cli-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn replay_scans_without_network() {
    let dir = cache_dir("replay-project");
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"x\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"1.0.0\"\n",
    )
    .unwrap();
    let work = cache_dir("replay-work");
    let body = r#"{"crate":{"max_stable_version":"1.0.219","max_version":"1.0.219"}}"#;
    let bundle = work.join("recording.json");
    let json = serde_json::json!({
        "format": "deps-watch-replay",
        "version": 1,
        "responses": {"GET https://crates.io:443/api/v1/crates/serde": body},
    });
    std::fs::write(&bundle, serde_json::to_string(&json).unwrap()).unwrap();

    let out = run(&[
        dir.to_str().unwrap(),
        "--replay",
        bundle.to_str().unwrap(),
        "--no-cache",
        "--cache-dir",
        work.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("1.0.219"), "{stdout}");

    // A recording that lacks the key fails loudly instead of hitting the network.
    let miss = work.join("miss.json");
    let json = serde_json::json!({
        "format": "deps-watch-replay",
        "version": 1,
        "responses": {"GET https://other.test:443/x": "nope"},
    });
    std::fs::write(&miss, serde_json::to_string(&json).unwrap()).unwrap();
    let out = run(&[
        dir.to_str().unwrap(),
        "--replay",
        miss.to_str().unwrap(),
        "--no-cache",
        "--cache-dir",
        work.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("replay:"), "{stderr}");
}

#[test]
fn policy_flag_errors_on_a_missing_file() {
    let dir = tmp_project();
    let out = run(&[
        dir.to_str().unwrap(),
        "--security",
        "--offline",
        "--policy",
        "/definitely/not/a/policy.toml",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--policy"), "{stderr}");
}

#[test]
fn policy_file_with_no_findings_exits_zero() {
    let dir = tmp_project();
    let policy = dir.join("policy.toml");
    std::fs::write(&policy, "[[rule]]\nstate = \"fail\"\nseverity = \"low\"\n").unwrap();
    let out = run(&[
        dir.to_str().unwrap(),
        "--security",
        "--offline",
        "--policy",
        policy.to_str().unwrap(),
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cache_export_and_import_round_trip() {
    let src = cache_dir("cache-src");
    std::fs::write(
        src.join("registry-cache.json"),
        r#"{"npm:public:react":{"version":"19.0.0","repo":null,"ts":100}}"#,
    )
    .unwrap();
    let bundle = src.join("bundle.json");
    let out = run(&[
        "cache",
        "export",
        "--cache-dir",
        src.to_str().unwrap(),
        "--out",
        bundle.to_str().unwrap(),
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(bundle.exists());

    // Without --out the bundle is the stdout payload.
    let out = run(&["cache", "export", "--cache-dir", src.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("bundle JSON");
    assert_eq!(parsed["format"], "deps-watch-cache");

    let dst = cache_dir("cache-dst");
    let out = run(&[
        "cache",
        "import",
        bundle.to_str().unwrap(),
        "--cache-dir",
        dst.to_str().unwrap(),
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let merged = std::fs::read_to_string(dst.join("registry-cache.json")).unwrap();
    assert!(merged.contains("19.0.0"), "{merged}");
}

#[test]
fn cache_help_and_bad_action() {
    let out = run(&["cache"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("CACHE SNAPSHOTS"));

    let out = run(&["cache", "frobnicate"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown cache action"));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("CACHE SNAPSHOTS"),
        "unknown action also prints the help"
    );
}

#[test]
fn metadata_only_requires_record() {
    let dir = tmp_project();
    let out = run(&[dir.to_str().unwrap(), "--metadata-only"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--metadata-only only applies to --record"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn config_explain_reports_values_and_sources() {
    let dir = project_in("config-explain");
    std::fs::write(
        dir.join(".deps-watch.toml"),
        "format = \"sarif\"\nhost_gap_ms = 50\n",
    )
    .unwrap();

    let out = run(&["config", "explain", "--project", dir.to_str().unwrap()]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("CONFIG EXPLAIN"), "{stdout}");
    assert!(stdout.contains(".deps-watch.toml"), "{stdout}");
    assert!(stdout.contains("host_gap_ms"), "{stdout}");
    assert!(stdout.contains("config"), "{stdout}");

    let out = run(&[
        "config",
        "explain",
        "--project",
        dir.to_str().unwrap(),
        "--json",
    ]);
    assert!(out.status.success());
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        value["settings"].as_array().unwrap().iter().any(|setting| {
            setting["key"] == "format"
                && setting["value"] == "sarif"
                && setting["source"] == "config"
        }),
        "{value}"
    );
}

#[test]
fn config_bad_action_and_missing_file() {
    let out = run(&["config", "frobnicate"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown config action"));

    let out = run(&["config", "explain", "--config", "does-not-exist.toml"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("does-not-exist.toml"));
}

#[test]
fn plan_reads_a_real_scan_report() {
    let dir = project_in("plan-empty");
    let scan = run(&[dir.to_str().unwrap(), "--json"]);
    assert!(scan.status.success(), "scan failed");
    let report = dir.join("report.json");
    std::fs::write(&report, &scan.stdout).unwrap();

    let out = run(&["plan", report.to_str().unwrap(), "--json"]);
    assert!(out.status.success());
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["summary"]["security"], 0);
    assert_eq!(value["summary"]["safe"], 0);
    assert!(value["steps"].as_array().unwrap().is_empty(), "{value}");

    let out = run(&["plan", report.to_str().unwrap()]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("PLAN"), "{stdout}");
    assert!(stdout.contains("nothing to update"), "{stdout}");
}

#[test]
fn plan_rejects_input_that_is_not_a_report() {
    let dir = project_in("plan-bad");
    let path = dir.join("not-a-report.json");
    std::fs::write(&path, "{\"hello\":1}").unwrap();
    let out = run(&["plan", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a deps-watch scan report"));

    let out = run(&["plan"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("needs a report file"));
}

#[test]
fn watch_once_writes_a_snapshot_event() {
    let dir = project_in("watch-once");
    let event_file = cache_dir("watch-once-out").join("events.jsonl");
    let out = run(&[
        "watch",
        dir.to_str().unwrap(),
        "--once",
        "--quiet",
        "--jsonl",
        event_file.to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::fs::read_to_string(&event_file).unwrap();
    let line = text.lines().next().expect("one event line");
    let value: serde_json::Value = serde_json::from_str(line).expect("event JSON");
    assert_eq!(value["type"], "snapshot");
    assert!(value["project"].as_str().unwrap().contains("watch-once"));
}

#[test]
fn openvex_format_emits_a_vex_document() {
    let dir = project_in("openvex-empty");
    let out = run(&[dir.to_str().unwrap(), "--format", "openvex"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).expect("VEX JSON");
    assert_eq!(value["@context"], "https://openvex.dev/ns/v0.2.0");
    assert!(value["statements"].is_array(), "{value}");
    assert!(
        value["tooling"]
            .as_str()
            .unwrap()
            .starts_with("deps-watch ")
    );
}

#[test]
fn help_and_version() {
    let out = run(&["--help"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("USAGE"));
    assert!(stdout.contains("mcp-config"));
    assert!(stdout.contains("deps-watch skill"));
    assert!(stdout.contains("Config docs"));

    let out = run(&["--version"]);
    assert!(out.status.success());
    let version = String::from_utf8_lossy(&out.stdout);
    assert!(version.contains("deps-watch"));
    // Brand mark + tagline, and no escape codes when the output is piped.
    assert!(version.starts_with("●→ deps-watch "), "{version}");
    assert!(version.contains("9 ecosystems"), "{version}");
    assert!(
        !version.contains('\x1b'),
        "no ANSI codes outside a TTY: {version}"
    );
    assert!(stdout.contains("●→"), "help carries the mark: {stdout}");
}

#[test]
fn usage_flag_is_documented_and_accepted() {
    let out = run(&["--help"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("--usage"), "help must document --usage");

    // A project with a dependency-free manifest: the scan stays offline, and
    // --usage must be accepted (exit 2 would mean "unknown option").
    let dir = tmp_project();
    let out = run(&[
        dir.to_str().unwrap(),
        "--usage",
        "--no-cache",
        "--quiet",
        "--json",
    ]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out.status);
    let report: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).expect("valid JSON report");
    assert_eq!(report["errors"], 0);
    assert_eq!(report["outdated"].as_array().unwrap().len(), 0);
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

    let out = run(&["mcp-config", "--target", "codex"]);
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("[mcp_servers.deps-watch]"), "{s}");
    assert!(s.contains("command = "), "{s}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("codex mcp add"));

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

#[test]
fn markdown_format_is_accepted_and_summarises() {
    let dir = tmp_project();
    let out = run(&[
        dir.to_str().unwrap(),
        "--format",
        "markdown",
        "--no-cache",
        "--quiet",
    ]);
    assert!(out.status.success(), "{:?}", out.status);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.starts_with("## deps-watch — `"), "{stdout}");
    assert!(stdout.contains("| dependencies | 0 |"), "{stdout}");

    // `md` is accepted as a shorthand.
    let out = run(&[
        dir.to_str().unwrap(),
        "--format",
        "md",
        "--no-cache",
        "--quiet",
    ]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("## deps-watch"));
}

#[test]
fn mcp_protocol_and_default_cache() {
    use std::io::Write;
    use std::process::Stdio;

    let dir = tmp_project();
    let cache_dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/cli-test/mcp-cache");
    let _ = std::fs::remove_dir_all(&cache_dir);

    let project_json = serde_json::to_string(&dir.display().to_string()).unwrap();
    let input = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}}\n\
         {{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}}\n\
         {{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"server/discover\"}}\n\
         {{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"tools/call\",\"params\":{{\"name\":\"scan_dependencies\",\"arguments\":{{\"project\":{project_json}}}}}}}\n"
    );

    let mut child = Command::new(exe())
        .arg("mcp")
        .env("DEPS_WATCH_CACHE_DIR", &cache_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn deps-watch mcp");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "status: {:?}", out.status);

    // Responses may arrive in any order (threaded server): index them by id.
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut by_id = std::collections::HashMap::new();
    for line in stdout.lines() {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line)
            && let Some(id) = v.get("id").and_then(|x| x.as_i64())
        {
            by_id.insert(id, v);
        }
    }
    assert_eq!(by_id.len(), 4, "responses: {stdout}");
    assert!(by_id[&1].to_string().contains("serverInfo"));
    let tools = by_id[&2].to_string();
    assert!(tools.contains("scan_dependencies"), "{tools}");
    assert!(tools.contains("include_transitive"), "{tools}");
    assert!(tools.contains("max_time_secs"), "{tools}");
    assert_eq!(by_id[&3]["error"]["code"], -32601, "{}", by_id[&3]);
    // The report is embedded as a JSON string, so its quotes arrive escaped.
    let report = by_id[&4].to_string();
    assert!(report.contains("total"), "{report}");
    assert!(!report.contains("isError"), "{report}");

    // tools/call must persist the cache file (cache is on by default in MCP).
    assert!(
        cache_dir.join("registry-cache.json").exists(),
        "cache file not created in {}",
        cache_dir.display()
    );
}

#[test]
fn dashdash_shields_positional_from_global_flags() {
    // After `--`, even a token named like a global flag is a project path.
    let out = run(&["scan", "--", "--version"]);
    assert!(out.status.success(), "status: {:?}", out.status);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("scanned: 0"), "stdout: {stdout}");
    assert!(
        !stdout.contains("deps-watch 0."),
        "version must not print: {stdout}"
    );
}

#[test]
fn portfolio_mode_aggregates_projects() {
    // A workspace with two dependency-free projects: stays fully offline.
    let root =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/cli-test/portfolio");
    let _ = std::fs::remove_dir_all(&root);
    for name in ["one", "two"] {
        std::fs::create_dir_all(root.join(name)).unwrap();
        std::fs::write(
            root.join(name).join("Cargo.toml"),
            format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n"),
        )
        .unwrap();
    }
    // Build noise must not be discovered as a project.
    std::fs::create_dir_all(root.join("target/fake")).unwrap();
    std::fs::write(root.join("target/fake/Cargo.toml"), "[package]\n").unwrap();

    let out = run(&[
        "--portfolio",
        root.to_str().unwrap(),
        "--no-cache",
        "--quiet",
    ]);
    assert_eq!(out.status.code(), Some(0), "status: {:?}", out.status);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("portfolio: 2 project(s)"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("one"), "stdout: {stdout}");
    assert!(stdout.contains("two"), "stdout: {stdout}");

    // JSON shape
    let out = run(&[
        "--portfolio",
        root.to_str().unwrap(),
        "--no-cache",
        "--quiet",
        "--json",
    ]);
    let v: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).expect("valid JSON");
    assert_eq!(v["projects"].as_array().unwrap().len(), 2);
    assert!(v["shared"].is_array());
    assert!(v["outdated"].is_array());
}

#[test]
fn incremental_state_reuses_and_invalidates() {
    // Dedicated project: the manifest mutation below must not race with the
    // many tests that rewrite the shared `target/cli-test/proj` manifest.
    let dir = project_in("proj-incremental");
    let state =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/cli-test/inc-state.json");
    let _ = std::fs::remove_file(&state);
    let state_s = state.to_str().unwrap();
    let proj = dir.to_str().unwrap();

    // Cold run: nothing stored yet (the project has no deps, so this is offline).
    let out = run(&[proj, "--state", state_s]);
    assert!(out.status.success());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("reusing"));
    assert!(state.is_file(), "state file must be written");

    // Warm run: inputs unchanged, the stored report is reused.
    let out = run(&[proj, "--state", state_s]);
    assert!(out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("reusing the stored report"),
        "second run should reuse: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // Changing the manifest invalidates the entry.
    let manifest = dir.join("Cargo.toml");
    let original = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, format!("{original}\n# touched\n")).unwrap();
    let out = run(&[proj, "--state", state_s]);
    assert!(out.status.success());
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("reusing the stored report"),
        "manifest change must force a rescan"
    );
    std::fs::write(&manifest, original).unwrap();
}

#[test]
fn no_cache_bypasses_state_and_ttl_zero_disables_reuse() {
    // A dedicated project: other tests mutate `target/cli-test/proj`, and a
    // shared directory would race on the fingerprint.
    let dir =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/cli-test/proj-nocache");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"nocache\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let state = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target/cli-test/inc-nocache.json");
    let _ = std::fs::remove_file(&state);
    let state_s = state.to_str().unwrap();
    let proj = dir.to_str().unwrap();

    // Populate the state, then prove reuse works.
    assert!(run(&[proj, "--state", state_s]).status.success());
    let warm = run(&[proj, "--state", state_s]);
    assert!(String::from_utf8_lossy(&warm.stderr).contains("reusing the stored report"));

    // `--no-cache` means "ask the network": reuse is bypassed with a hint.
    let fresh = run(&[proj, "--state", state_s, "--no-cache"]);
    let err = String::from_utf8_lossy(&fresh.stderr);
    assert!(err.contains("--no-cache disables"), "hint expected: {err}");
    assert!(!err.contains("reusing the stored report"), "{err}");

    // `--state-ttl 0` disables reuse even for an unchanged fingerprint.
    let no_ttl = run(&[proj, "--state", state_s, "--state-ttl", "0"]);
    assert!(
        !String::from_utf8_lossy(&no_ttl.stderr).contains("reusing the stored report"),
        "--state-ttl 0 must not reuse"
    );
}

#[test]
fn exit_code_1_on_registry_errors() {
    // Fully offline: a dead proxy makes every registry lookup fail fast.
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/cli-test/dep-proj");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"y\"\nversion = \"0.1.0\"\n\n[dependencies]\negui = \"0.37\"\n",
    )
    .unwrap();

    let out = Command::new(exe())
        .arg(&dir)
        .args([
            "--no-cache",
            "--timeout",
            "2",
            "--proxy",
            "http://127.0.0.1:1",
        ])
        .output()
        .expect("spawn deps-watch");

    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("ERROR"), "stderr: {stderr}");
    assert!(stderr.contains("1 errors"), "stderr: {stderr}");
}

#[test]
fn skill_prints_the_embedded_document() {
    let out = run(&["skill"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.starts_with("---\n"),
        "skill starts with YAML frontmatter: {}",
        &stdout[..stdout.len().min(40)]
    );
    assert!(stdout.contains("name: deps-watch"));
    assert!(stdout.contains("description:"));
    assert!(stdout.contains("whenToUse:"));
    // The document promises the flags an agent will actually call.
    assert!(stdout.contains("--json"));
    assert!(stdout.contains("--audit"));
    assert!(stdout.contains("--fail-on-new"));
    assert!(stdout.contains("scan_dependencies"));
}

#[test]
fn audit_with_portfolio_is_rejected() {
    let dir = tmp_project();
    let path = dir.to_str().unwrap();
    let out = run(&[path, "--audit", "--portfolio", path]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--audit is not supported with --portfolio"),
        "stderr: {stderr}"
    );
}

#[test]
fn changelogs_without_json_hints() {
    let dir = tmp_project();
    let out = run(&[dir.to_str().unwrap(), "--changelogs", "--no-cache"]);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--changelogs only appears in JSON output"),
        "stderr: {stderr}"
    );
}

#[test]
fn transitive_without_security_hints() {
    let dir = tmp_project();
    let out = run(&[dir.to_str().unwrap(), "--transitive", "--no-cache"]);
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("--transitive has no effect without --security or --audit"),
        "stderr: {stderr}"
    );
}

#[test]
fn missing_project_prints_usage() {
    let out = run(&["--json"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("missing <project>"), "stderr: {stderr}");
    assert!(
        stderr.contains("usage: deps-watch [scan] <project> [options]"),
        "stderr: {stderr}"
    );
}

#[test]
fn upgrade_without_spec_prints_usage() {
    let out = run(&["upgrade"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("upgrade <spec.json>"), "stderr: {stderr}");
    assert!(stderr.contains("upgrade check"), "stderr: {stderr}");
}

#[test]
fn update_offline_prints_instructions() {
    let out = run(&["--update", "--offline"]);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("cargo install deps-watch"), "{stdout}");
    assert!(
        stdout.contains("git clone https://github.com/webxed/deps-watch"),
        "{stdout}"
    );
    assert!(stdout.contains("skipped (--offline)"), "{stdout}");
}

#[test]
fn update_json_reports_versions_and_instructions() {
    let out = run(&["--update", "--json", "--offline"]);
    assert_eq!(out.status.code(), Some(0));
    let value: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("update --json is valid JSON");
    assert_eq!(value["current"], env!("CARGO_PKG_VERSION"));
    assert_eq!(value["cargo"]["status"], "unknown");
    assert!(
        value["instructions"]["cargo"]
            .as_str()
            .unwrap()
            .contains("cargo install")
    );
}

// ---- dev/production, alias and Dependabot policy (GitHub #3–#6) ----------

/// A project outside the repository: `discover` skips anything under
/// `target/`, so a multi-directory fixture cannot live in `target/cli-test`.
fn temp_project(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("deps-watch-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn npm_replay(dir: &std::path::Path, responses: &[(&str, &str)]) -> std::path::PathBuf {
    let mut map = serde_json::Map::new();
    for (path, body) in responses {
        map.insert(
            format!("GET https://registry.npmjs.org:443/{path}"),
            serde_json::Value::String((*body).to_string()),
        );
    }
    let bundle = serde_json::json!({
        "format": "deps-watch-replay",
        "version": 1,
        "responses": map,
    });
    let file = dir.join("replay.json");
    std::fs::write(&file, serde_json::to_string(&bundle).unwrap()).unwrap();
    file
}

fn scan_json(
    dir: &std::path::Path,
    replay: &std::path::Path,
    extra: &[&str],
) -> (i32, serde_json::Value) {
    let cache = dir.join("cache");
    let mut args: Vec<&str> = vec![
        dir.to_str().unwrap(),
        "--replay",
        replay.to_str().unwrap(),
        "--no-cache",
        "--cache-dir",
        cache.to_str().unwrap(),
        "--json",
        "--quiet",
    ];
    args.extend_from_slice(extra);
    let out = run(&args);
    let value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "invalid JSON: {e}\n{}",
            String::from_utf8_lossy(&out.stdout)
        )
    });
    (out.status.code().unwrap_or(-1), value)
}

fn lodash_latest() -> (&'static str, &'static str) {
    (
        "lodash/latest",
        r#"{"name":"lodash","version":"4.18.1","repository":"https://github.com/lodash/lodash"}"#,
    )
}

/// `outdated` as an order-independent set: lookup order is scheduler-defined.
fn outdated_set(value: &serde_json::Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = value["outdated"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|o| {
                    (
                        o["name"].as_str().unwrap_or_default().to_string(),
                        o["current"].as_str().unwrap_or_default().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

#[test]
fn production_only_keeps_a_production_version_of_a_dev_package() {
    let dir = temp_project("dev-prod-versions");
    std::fs::write(
        dir.join("package.json"),
        r#"{"devDependencies":{"lodash":"3.10.1"}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/package.json"),
        r#"{"dependencies":{"lodash":"4.17.20"}}"#,
    )
    .unwrap();
    let replay = npm_replay(&dir, &[lodash_latest()]);
    let (code, value) = scan_json(&dir, &replay, &["--production-only"]);
    assert_eq!(code, 0);
    let outdated = value["outdated"].as_array().unwrap();
    assert_eq!(outdated.len(), 1, "{outdated:?}");
    assert_eq!(outdated[0]["current"], "4.17.20");
    assert_eq!(outdated[0]["dev"], false);
}

#[test]
fn two_aliases_of_one_package_are_both_checked() {
    let dir = temp_project("npm-two-aliases");
    std::fs::write(
        dir.join("package.json"),
        r#"{"dependencies":{"a":"npm:lodash@3.10.1","b":"npm:lodash@4.17.20"}}"#,
    )
    .unwrap();
    let replay = npm_replay(&dir, &[lodash_latest()]);
    let (code, value) = scan_json(&dir, &replay, &[]);
    assert_eq!(code, 0);
    let mut aliases: Vec<&str> = value["outdated"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|o| o["alias"].as_str())
        .collect();
    aliases.sort_unstable();
    assert_eq!(aliases, vec!["a", "b"]);
}

#[test]
fn tilde_range_is_looked_up_and_local_spec_is_skipped() {
    let dir = temp_project("npm-tilde-local");
    std::fs::write(
        dir.join("package.json"),
        r#"{"dependencies":{"lodash":"~3.10.1","localpkg":"file:../shared"}}"#,
    )
    .unwrap();
    let replay = npm_replay(&dir, &[lodash_latest()]);
    let (code, value) = scan_json(&dir, &replay, &[]);
    assert_eq!(code, 0);
    assert_eq!(value["errors"], 0);
    let outdated = value["outdated"].as_array().unwrap();
    assert_eq!(outdated.len(), 1, "{outdated:?}");
    assert_eq!(outdated[0]["current"], "3.10.1");
    let skipped: Vec<&serde_json::Value> = value["lookup_errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["name"] == "localpkg")
        .collect();
    assert_eq!(skipped.len(), 1);
    assert_eq!(skipped[0]["status"], "skipped");
    assert_eq!(skipped[0]["source"], "local");
}

#[test]
fn dependabot_versions_do_not_swallow_another_update() {
    let dir = temp_project("dependabot-versions");
    std::fs::write(
        dir.join("package.json"),
        r#"{"dependencies":{"lodash":"3.10.1"}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(dir.join(".github")).unwrap();
    std::fs::write(
        dir.join(".github/dependabot.yml"),
        "version: 2\nupdates:\n  - package-ecosystem: npm\n    directory: /\n    ignore:\n      - dependency-name: lodash\n        versions: [\"99.0.0\"]\n",
    )
    .unwrap();
    let replay = npm_replay(&dir, &[lodash_latest()]);
    let (code, value) = scan_json(&dir, &replay, &["--respect-dependabot", "--max-major", "0"]);
    assert_eq!(code, 4, "a different version must not be suppressed");
    assert_eq!(value["dependabot"]["applied_rules"], 0);
}

#[test]
fn dependabot_ignore_suppresses_the_gate_and_scopes_to_its_directory() {
    let dir = temp_project("dependabot-directory");
    // The root manifest declares the update; the policy only manages `/app`.
    std::fs::write(
        dir.join("package.json"),
        r#"{"dependencies":{"lodash":"4.17.20"}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(
        dir.join("app/package.json"),
        r#"{"dependencies":{"lodash":"3.10.1"}}"#,
    )
    .unwrap();
    let replay = npm_replay(&dir, &[lodash_latest()]);
    let (_, before) = scan_json(&dir, &replay, &["--max-major", "0"]);

    std::fs::create_dir_all(dir.join(".github")).unwrap();
    std::fs::write(
        dir.join(".github/dependabot.yml"),
        "version: 2\nupdates:\n  - package-ecosystem: npm\n    directory: /app\n    schedule: {interval: weekly}\n    ignore:\n      - dependency-name: lodash\n        update-types: [version-update:semver-major]\n",
    )
    .unwrap();

    let (code_plain, plain) = scan_json(&dir, &replay, &["--max-major", "0"]);
    assert_eq!(
        outdated_set(&before),
        outdated_set(&plain),
        "a policy file must not change the default report"
    );
    assert!(
        before.get("dependabot").is_none() && plain.get("dependabot").is_none(),
        "the block appears only when the flag is set"
    );
    assert_eq!(code_plain, 4);
    assert_eq!(plain["total"], 2);

    let (code_flag, filtered) =
        scan_json(&dir, &replay, &["--max-major", "0", "--respect-dependabot"]);
    assert_eq!(filtered["total"], 1, "only the /app manifest is configured");
    assert_eq!(filtered["outdated"].as_array().unwrap().len(), 0);
    assert_eq!(code_flag, 0);
    assert_eq!(filtered["dependabot"]["applied_rules"], 1);
    assert_eq!(filtered["dependabot"]["not_applicable"][0], "schedule");
}

// ---- pr-check -------------------------------------------------------------

#[test]
fn pr_check_reports_gated_with_reasons() {
    let dir = temp_project("prcheck-gated");
    std::fs::create_dir_all(dir.join(".github")).unwrap();
    std::fs::write(
        dir.join(".github/PULL_REQUEST_TEMPLATE.md"),
        "- [ ] A maintainer explicitly asked me to open this PR\n- [ ] I included the CLA text\n\nFixes #\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("CONTRIBUTING.md"),
        "Pull requests must target `dev`.\n",
    )
    .unwrap();
    let out = run(&["pr-check", dir.to_str().unwrap(), "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["verdict"], "gated");
    assert_eq!(v["source"], "local");
    let reasons = v["reasons"].as_array().unwrap();
    for kind in [
        "invitation-required",
        "cla-required",
        "base-branch",
        "issue-link-required",
    ] {
        assert!(
            reasons.iter().any(|r| r["kind"] == kind),
            "missing {kind}: {reasons:?}"
        );
    }
    assert!(
        reasons
            .iter()
            .any(|r| r["kind"] == "base-branch" && r["value"] == "dev")
    );
    assert!(
        v["requirements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r.as_str().unwrap_or("").contains("CLA"))
    );
}

#[test]
fn pr_check_reports_open_and_unknown() {
    let open = temp_project("prcheck-open");
    std::fs::create_dir_all(open.join(".github")).unwrap();
    std::fs::write(
        open.join(".github/PULL_REQUEST_TEMPLATE.md"),
        "- [ ] Describe the change\n",
    )
    .unwrap();
    let out = run(&["pr-check", open.to_str().unwrap(), "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["verdict"], "open", "{v}");

    let unknown = temp_project("prcheck-unknown");
    let out = run(&["pr-check", unknown.to_str().unwrap(), "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["verdict"], "unknown", "{v}");
    assert_eq!(v["reasons"][0]["kind"], "no-policy");
}

#[test]
fn pr_check_usage_and_schema() {
    let out = run(&["pr-check"]);
    assert_eq!(out.status.code(), Some(2));

    let out = run(&["pr-check", "./definitely/not/here"]);
    assert_eq!(out.status.code(), Some(2));

    let out = run(&["pr-check", "--bogus"]);
    assert_eq!(out.status.code(), Some(2));

    let out = run(&["pr-check", "--schema"]);
    assert_eq!(out.status.code(), Some(0));
    let schema: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(schema["title"], "deps-watch pr-check report");
}

#[test]
fn pr_check_offline_reports_unknown_without_network() {
    let out = run(&["pr-check", "open-webui/open-webui", "--offline", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["verdict"], "unknown");
    assert_eq!(v["source"], "github");
}

#[test]
fn pr_check_reads_a_nested_local_path_instead_of_github() {
    let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("prcheck-rel-{}", std::process::id()));
    let nested = base.join("repo"); // one slash: spells like owner/repo
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(nested.join(".github")).unwrap();
    std::fs::write(
        nested.join(".github/PULL_REQUEST_TEMPLATE.md"),
        "- [ ] A maintainer explicitly asked me to open this PR\n",
    )
    .unwrap();
    let rel = format!("{}/repo", base.file_name().unwrap().to_string_lossy());
    let out = run(&["pr-check", &rel, "--offline", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{:?}", out.status);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["source"], "local", "{v}");
    assert_eq!(v["verdict"], "gated", "{v}");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn pr_check_treats_a_cla_file_as_a_gate() {
    let dir = temp_project("prcheck-cla-file");
    std::fs::write(
        dir.join("CLA.md"),
        "By submitting a pull request you agree to the terms below.\n",
    )
    .unwrap();
    let out = run(&["pr-check", dir.to_str().unwrap(), "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["verdict"], "gated", "{v}");
    assert!(
        v["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["kind"] == "cla-required")
    );
}
