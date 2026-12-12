//! Contract test: the JSON we actually emit must satisfy `report.schema.json`.
//!
//! This validates the subset of JSON Schema the report uses: object properties,
//! `required`, `additionalProperties: false` (by rejecting undeclared keys),
//! arrays, local `$ref`s into `$defs`, types (including unions), `enum`,
//! `const`, `minimum`, `minLength`, and the `anyOf`/`allOf`/`oneOf`
//! combinators. It is enough to catch schema drift without a validator crate.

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

fn validate(value: &Value, spec: &Value, root: &Value, path: &str) -> Result<(), String> {
    if let Some(reference) = spec.get("$ref").and_then(|x| x.as_str()) {
        return validate(value, resolve(root, reference), root, path);
    }
    if let Some(constant) = spec.get("const")
        && value != constant
    {
        return Err(format!("{path}: expected const {constant}, got {value}"));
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
        if !ok {
            return Err(format!("{path}: expected type {types}, got {value}"));
        }
    }
    if let Some(minimum) = spec.get("minimum").and_then(|x| x.as_i64())
        && let Some(number) = value.as_i64()
        && number < minimum
    {
        return Err(format!("{path}: {number} < minimum {minimum}"));
    }
    if let Some(min_length) = spec.get("minLength").and_then(|x| x.as_u64())
        && let Some(text) = value.as_str()
        && (text.chars().count() as u64) < min_length
    {
        return Err(format!(
            "{path}: string shorter than minLength {min_length}"
        ));
    }
    if let Some(pattern) = spec.get("pattern").and_then(|x| x.as_str())
        && let Some(text) = value.as_str()
    {
        let re =
            regex::Regex::new(pattern).map_err(|e| format!("{path}: bad schema pattern: {e}"))?;
        if !re.is_match(text) {
            return Err(format!("{path}: `{text}` does not match {pattern}"));
        }
    }
    if let Some(values) = spec.get("enum").and_then(|x| x.as_array())
        && !value.is_null()
        && !values.contains(value)
    {
        return Err(format!("{path}: {value} is not one of {values:?}"));
    }
    if let Some(any) = spec.get("anyOf").and_then(|x| x.as_array())
        && !any
            .iter()
            .any(|child| validate(value, child, root, path).is_ok())
    {
        return Err(format!("{path}: no anyOf branch matched"));
    }
    if let Some(all) = spec.get("allOf").and_then(|x| x.as_array()) {
        for child in all {
            validate(value, child, root, path)?;
        }
    }
    if let Some(one) = spec.get("oneOf").and_then(|x| x.as_array()) {
        let matched = one
            .iter()
            .filter(|child| validate(value, child, root, path).is_ok())
            .count();
        if matched != 1 {
            return Err(format!("{path}: {matched} oneOf branches matched"));
        }
    }
    match spec.get("type").and_then(|x| x.as_str()) {
        Some("object") => {
            let object = value
                .as_object()
                .ok_or_else(|| format!("{path}: expected an object, got {value}"))?;
            let properties = spec.get("properties").and_then(|x| x.as_object());
            for key in object.keys() {
                if !properties.is_some_and(|p| p.contains_key(key)) {
                    return Err(format!(
                        "{path}: key `{key}` is not declared in report.schema.json"
                    ));
                }
            }
            if let Some(required) = spec.get("required").and_then(|x| x.as_array()) {
                for key in required.iter().filter_map(|x| x.as_str()) {
                    if !object.contains_key(key) {
                        return Err(format!("{path}: required key `{key}` is missing"));
                    }
                }
            }
            if let Some(properties) = properties {
                for (key, value) in object {
                    if let Some(child) = properties.get(key) {
                        validate(value, child, root, &format!("{path}.{key}"))?;
                    }
                }
            }
        }
        Some("array") => {
            let array = value
                .as_array()
                .ok_or_else(|| format!("{path}: expected an array, got {value}"))?;
            if let Some(items) = spec.get("items") {
                for (index, item) in array.iter().enumerate() {
                    validate(item, items, root, &format!("{path}[{index}]"))?;
                }
            }
        }
        _ => {}
    }
    Ok(())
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
    value["changed_manifests"] = json!(["Cargo.toml"]);
    let waivers = deps_watch::waivers::Waivers::parse(
        "[[waiver]]\nfingerprint = \"cargo:demo:GHSA-a\"\nexpires = \"2030-01-01\"\n",
    )
    .unwrap();
    let (active, expired) = waivers.active("2026-01-01");
    value["waivers"] = waivers.report_json(&active, &expired, &[]);
    value["security"] = json!([{
        "ecosystem": "cargo",
        "name": "demo",
        "purl": "pkg:cargo/demo@1.0.0",
        "current": "1.0.0",
        "indirect": false,
        "dev": false,
        "waived": true,
        "waiver_reason": "test",
        "path": ["demo"],
        "paths": [["demo"]],
        "vulns": [{
            "fingerprint": "cargo:demo:GHSA-a",
            "id": "GHSA-a", "summary": "s", "aliases": [], "severity": null, "severity_normalized": null, "cvss": null, "epss": null
        }]
    }]);

    let root = schema();
    validate(&value, &root, &root, "$").expect("report must satisfy the schema");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_root_key_is_rejected() {
    let root = schema();
    let value = json!({
        "project": "p", "total": 0, "errors": 0, "lookup_errors": [], "security_errors": 0,
        "timed_out": false, "outdated": [], "security": [], "unused": [],
        "usage_complete": true, "security_summary": null, "audit": null, "surprise": 1
    });
    assert!(
        validate(&value, &root, &root, "$").is_err(),
        "undeclared keys must fail the contract"
    );
}

#[test]
fn wrong_type_is_rejected() {
    let root = schema();
    let value = json!({
        "project": "p", "total": "many", "errors": 0, "lookup_errors": [], "security_errors": 0,
        "timed_out": false, "outdated": [], "security": [], "unused": [],
        "usage_complete": true, "security_summary": null, "audit": null
    });
    assert!(
        validate(&value, &root, &root, "$").is_err(),
        "type mismatches must fail the contract"
    );
}

#[test]
fn audit_block_matches_schema() {
    let root = schema();
    let mut value = json!({
        "project": "p", "total": 0, "errors": 0, "lookup_errors": [], "security_errors": 0,
        "timed_out": false, "outdated": [], "security": [], "unused": [],
        "usage_complete": true,
        "security_summary": null,
        "audit": {
            "findings": [{
                "ecosystem": "cargo", "name": "x", "version": "1.0.0",
                "kind": "yanked", "id": null, "detail": "d",
                "severity": null, "indirect": false
            }],
            "licenses": [{
                "ecosystem": "cargo", "name": "x", "version": "1.0.0", "license": "MIT",
                "indirect": false
            }],
            "errors": 0, "truncated": false
        }
    });
    validate(&value, &root, &root, "$").expect("audit block must satisfy the schema");

    // An undeclared key inside the audit block must fail the contract.
    value["audit"]["extra"] = json!(true);
    assert!(
        validate(&value, &root, &root, "$").is_err(),
        "undeclared audit keys must fail the contract"
    );
}

#[test]
fn pattern_is_enforced() {
    let spec = json!({ "type": "string", "pattern": "^[a-z]+$" });
    assert!(validate(&json!("abc"), &spec, &spec, "$").is_ok());
    assert!(validate(&json!("ABC"), &spec, &spec, "$").is_err());
}

#[test]
fn combinators_and_length_are_enforced() {
    let one_of = json!({ "oneOf": [{ "type": "string" }, { "type": "integer" }] });
    assert!(validate(&json!("x"), &one_of, &one_of, "$").is_ok());
    assert!(validate(&json!(true), &one_of, &one_of, "$").is_err());

    let ambiguous = json!({ "oneOf": [{ "type": "string" }, { "type": "string" }] });
    assert!(validate(&json!("x"), &ambiguous, &ambiguous, "$").is_err());

    let any = json!({ "anyOf": [{ "type": "string" }, { "type": "null" }] });
    assert!(validate(&Value::Null, &any, &any, "$").is_ok());
    assert!(validate(&json!(1), &any, &any, "$").is_err());

    let min = json!({ "type": "string", "minLength": 3 });
    assert!(validate(&json!("ab"), &min, &min, "$").is_err());
    assert!(validate(&json!("abc"), &min, &min, "$").is_ok());
}

#[test]
fn emitted_vuln_shape_satisfies_schema_and_carries_a_finding_id() {
    use deps_watch::model::{Risk, SecurityFinding, Vuln};
    use deps_watch::scan::Report;

    let report = Report {
        project: "/p".to_string(),
        total: 1,
        outdated: Vec::new(),
        security: vec![SecurityFinding {
            ecosystem: "cargo",
            name: "demo".to_string(),
            current: "1.0.0".to_string(),
            indirect: false,
            dev: Some(false),
            usage: None,
            path: Vec::new(),
            paths: Vec::new(),
            risk: Risk::default(),
            provenance: None,
            vulns: vec![Vuln {
                id: "GHSA-aaaa".to_string(),
                summary: "s".to_string(),
                aliases: vec!["CVE-2024-1".to_string()],
                severity: Some("high".to_string()),
                fixed: None,
                published: None,
                cvss: None,
                epss: None,
            }],
        }],
        errors: 0,
        lookup_errors: Vec::new(),
        security_errors: 0,
        security_summary: None,
        timed_out: false,
        unused: Vec::new(),
        usage_complete: true,
        audit: None,
        dependabot: None,
    };

    let value = scan::to_json(&report);
    let root = schema();
    validate(&value, &root, &root, "$").expect("the real vuln shape must satisfy the schema");
    assert_eq!(
        value["security"][0]["vulns"][0]["fingerprint"], "cargo:demo:CVE-2024-1",
        "identity is the CVE alias, not the GHSA id"
    );
}

#[test]
fn sla_block_matches_schema() {
    use deps_watch::sla;

    let days = sla::defaults();
    let now = 1_700_000_000u64;
    let breaches = vec![sla::Breach {
        fingerprint: "cargo:demo:CVE-2024-1".to_string(),
        package: "demo".to_string(),
        advisory: "CVE-2024-1".to_string(),
        severity: Some("critical".to_string()),
        age_days: 9,
        sla_days: 7,
        due_in_days: -2,
        first_seen: now - 9 * 86_400,
        last_seen: now,
    }];
    let value = json!({
        "project": "p", "total": 0, "errors": 0, "lookup_errors": [], "security_errors": 0,
        "timed_out": false, "outdated": [], "security": [], "unused": [],
        "usage_complete": true, "security_summary": null, "audit": null,
        "sla": sla::to_json(&days, &breaches, now),
    });
    let root = schema();
    validate(&value, &root, &root, "$").expect("sla block must satisfy the schema");
    assert_eq!(value["sla"]["count"], 1);
    assert_eq!(value["sla"]["days"]["critical"], 7);
}
