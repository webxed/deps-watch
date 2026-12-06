//! Contract test: the JSON we actually emit must satisfy `report.schema.json`.
//!
//! This validates the subset of JSON Schema the report uses: object properties,
//! `required`, `additionalProperties: false` (by rejecting undeclared keys),
//! arrays, and local `$ref`s into `$defs`. It is enough to catch schema drift
//! without pulling in a full validator dependency.

use deps_watch::scan::{self, Options};
use serde_json::{Value, json};

fn schema() -> Value {
    serde_json::from_str(include_str!("../src/report.schema.json")).expect("schema is valid JSON")
}

fn resolve<'a>(root: &'a Value, reference: &str) -> &'a Value {
    let path = reference.strip_prefix("#/").unwrap_or(reference);
    let mut node = root;
    for part in path.split('/') {
        node = &node[part];
    }
    node
}

fn type_matches(value: &Value, ty: &str) -> bool {
    match ty {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        _ => true,
    }
}

fn validate(value: &Value, spec: &Value, root: &Value, path: &str) {
    if let Some(reference) = spec.get("$ref").and_then(|x| x.as_str()) {
        validate(value, resolve(root, reference), root, path);
        return;
    }
    if let Some(types) = spec.get("type") {
        let ok = match types {
            Value::String(ty) => type_matches(value, ty),
            Value::Array(types) => types
                .iter()
                .filter_map(|x| x.as_str())
                .any(|ty| type_matches(value, ty)),
            _ => true,
        };
        assert!(ok, "{path}: expected type {types}, got {value}");
    }
    if let Some(minimum) = spec.get("minimum").and_then(|x| x.as_i64()) {
        if let Some(number) = value.as_i64() {
            assert!(number >= minimum, "{path}: {number} < minimum {minimum}");
        }
    }
    if let Some(values) = spec.get("enum").and_then(|x| x.as_array()) {
        if !value.is_null() {
            assert!(
                values.contains(value),
                "{path}: {value} is not one of {values:?}"
            );
        }
    }
    match spec.get("type").and_then(|x| x.as_str()) {
        Some("object") => {
            let object = value
                .as_object()
                .unwrap_or_else(|| panic!("{path}: expected an object, got {value}"));
            let properties = spec.get("properties").and_then(|x| x.as_object());
            for key in object.keys() {
                let declared = properties.is_some_and(|p| p.contains_key(key));
                assert!(
                    declared,
                    "{path}: key `{key}` is not declared in report.schema.json"
                );
            }
            if let Some(required) = spec.get("required").and_then(|x| x.as_array()) {
                for key in required.iter().filter_map(|x| x.as_str()) {
                    assert!(
                        object.contains_key(key),
                        "{path}: required key `{key}` is missing"
                    );
                }
            }
            if let Some(properties) = properties {
                for (key, value) in object {
                    if let Some(child) = properties.get(key) {
                        validate(value, child, root, &format!("{path}.{key}"));
                    }
                }
            }
        }
        Some("array") => {
            let array = value
                .as_array()
                .unwrap_or_else(|| panic!("{path}: expected an array, got {value}"));
            if let Some(items) = spec.get("items") {
                for (index, item) in array.iter().enumerate() {
                    validate(item, items, root, &format!("{path}[{index}]"));
                }
            }
        }
        _ => {}
    }
}

fn temp_project() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("deps-watch-schema-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    dir
}

#[test]
fn emitted_report_matches_schema() {
    let dir = temp_project();
    let report = scan::run(
        &dir,
        &Options {
            quiet: true,
            ..Default::default()
        },
    );

    let mut value = scan::to_json(&report);
    value["delta"] = deps_watch::delta::diff(&report, &report).to_json();
    value["aging"] = json!({ "max_age_days": 0, "aged": [] });
    let waivers = deps_watch::waivers::Waivers::parse(
        "[[waiver]]\nfingerprint = \"cargo:demo:GHSA-a\"\nexpires = \"2030-01-01\"\n",
    )
    .unwrap();
    let (active, expired) = waivers.active("2026-01-01");
    value["waivers"] = waivers.report_json(&active, &expired, &[]);
    value["security"] = json!([{
        "ecosystem": "cargo",
        "name": "demo",
        "current": "1.0.0",
        "indirect": false,
        "waived": true,
        "waiver_reason": "test",
        "vulns": [{ "id": "GHSA-a", "summary": "s", "aliases": [], "severity": null }]
    }]);

    let root = schema();
    validate(&value, &root, &root, "$");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_root_key_is_rejected() {
    let root = schema();
    let value = json!({
        "project": "p", "total": "many", "errors": 0, "security_errors": 0,
        "timed_out": false, "outdated": [], "security": [], "unused": [],
        "usage_complete": true, "surprise": 1
    });
    let result = std::panic::catch_unwind(|| validate(&value, &root, &root, "$"));
    assert!(result.is_err(), "undeclared keys must fail the contract");
}

#[test]
fn wrong_type_is_rejected() {
    let root = schema();
    let value = json!({
        "project": "p", "total": "many", "errors": 0, "security_errors": 0,
        "timed_out": false, "outdated": [], "security": [], "unused": [],
        "usage_complete": true
    });
    let result = std::panic::catch_unwind(|| validate(&value, &root, &root, "$"));
    assert!(result.is_err(), "type mismatches must fail the contract");
}
