//! Adversarial inputs: hostile or oversized manifests must never panic the
//! scanner, and oversized files are skipped before they are read into memory.

use std::path::PathBuf;

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("adversarial")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, body) in files {
        let full = dir.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(full, body).unwrap();
    }
    dir
}

#[test]
fn hostile_cargo_manifest_does_not_panic() {
    let dir = project(
        "cargo",
        &[(
            "Cargo.toml",
            r#"
[package]
name = "x"
version = "0.1.0"

[dependencies]
"é" = "1.0"
"€€" = { version = "😀" }
weird = { path = "../x" }
serde = { version = "999999999999999999999999.0.0.0-beta" }
empty = ""
"#,
        )],
    );
    let deps = deps_watch::manifest::scan(&dir);
    // No panic is the point; the one plain ASCII dependency is still parsed.
    assert!(
        deps.iter().any(|d| d.name == "serde"),
        "serde should be parsed, got {:?}",
        deps.iter().map(|d| &d.name).collect::<Vec<_>>()
    );
}

#[test]
fn hostile_package_json_does_not_panic() {
    let dir = project(
        "npm",
        &[(
            "package.json",
            r#"{
  "name": "x",
  "dependencies": {
    "@scope/pkg": "^1.0.0",
    "юникод": "1.0",
    "num": 42,
    "nested": { "version": "1.0" },
    "bad": null,
    "": "1.0"
  }
}"#,
        )],
    );
    let _ = deps_watch::manifest::scan(&dir);
}

#[test]
fn hostile_mixed_manifests_do_not_panic() {
    let dir = project(
        "mixed",
        &[
            (
                "pom.xml",
                "<project><dependencyManagement><dependency><groupId>g</groupId>\
                 <artifactId>a</artifactId><version>1.0</version></dependency>\
                 </dependencyManagement><dependencies><dependency><groupId>g2</groupId>\
                 <artifactId>a2</artifactId><version>$(bad)</version></dependency></dependencies></project>",
            ),
            (
                "requirements.txt",
                "requests>=2.0\nflask==2.0.1\nweird===x\n===\n😀==1.0\n",
            ),
            (
                "pubspec.yaml",
                "dependencies:\n  http: ^0.13.0\n  weïrd: 1.0\n",
            ),
            (
                "go.mod",
                "module x\nrequire (\n\ty.io/z v1.2.3 // indirect\n\tbad\n)\n",
            ),
            (
                "composer.json",
                r#"{"require": {"a/b": "^1.0", "x": {"version": "1"}}}"#,
            ),
            (
                "a.csproj",
                "<Project><ItemGroup><PackageReference Include=\"\u{1F600}\" Version=\"1.0\" />\
                 <PackageReference Include=\"x\" Version=\"\" </ItemGroup>",
            ),
        ],
    );
    let _ = deps_watch::manifest::scan(&dir);
}

#[test]
fn empty_and_missing_manifests_do_not_panic() {
    let dir = project("empty", &[("Cargo.toml", ""), ("package.json", "{}")]);
    let _ = deps_watch::manifest::scan(&dir);
}

#[test]
fn oversized_manifest_is_skipped() {
    let dir = project("oversized", &[("Cargo.toml", "[package]\nname = \"x\"\n")]);
    let big = format!(
        "[dependencies]\nserde = \"1.0\"\n#{}",
        "x".repeat(9 * 1024 * 1024)
    );
    std::fs::write(dir.join("Cargo.toml"), big).unwrap();
    let deps = deps_watch::manifest::scan(&dir);
    assert!(
        deps.is_empty(),
        "an oversized manifest must be skipped, got {:?}",
        deps.iter().map(|d| &d.name).collect::<Vec<_>>()
    );
}

#[test]
fn report_from_json_survives_hostile_shapes() {
    for raw in [
        "",
        "null",
        "[]",
        "{}",
        r#"{"outdated":"nope"}"#,
        r#"{"outdated":[]}"#,
        r#"{"outdated":[],"security":"x"}"#,
    ] {
        let value: serde_json::Value = serde_json::from_str(raw).unwrap_or(serde_json::Value::Null);
        let _ = deps_watch::scan::report_from_json(&value);
    }
}

#[test]
fn fingerprint_handles_unicode() {
    let v = deps_watch::model::Vuln {
        id: "GHSA-😀".to_string(),
        summary: String::new(),
        aliases: vec!["CVE-😀".to_string()],
        severity: None,
        fixed: None,
        published: None,
        cvss: None,
        epss: None,
    };
    let fp = deps_watch::delta::vuln_fingerprint("npm", "pkg-ü", &v);
    assert!(fp.starts_with("npm:"), "unexpected fingerprint: {fp}");
}
