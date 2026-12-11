#![forbid(unsafe_code)]

use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn workspace_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
}

fn load_schema(filename: &str) -> Value {
    let path = workspace_root().join("schemas").join(filename);
    let raw = std::fs::read_to_string(&path).expect("schema file readable");
    serde_json::from_str(&raw).expect("valid schema JSON")
}

fn value_matches_type(val: &Value, expected: &str) -> bool {
    match expected {
        "object" => val.is_object(),
        "array" => val.is_array(),
        "string" => val.is_string(),
        "integer" => val.as_i64().is_some() || val.as_u64().is_some(),
        "number" => val.is_number(),
        "boolean" => val.is_boolean(),
        "null" => val.is_null(),
        other => panic!("unsupported schema type in contract checker: {other}"),
    }
}

fn validate_against_schema(val: &Value, schema: &Value, path: &str) {
    if let Some(const_val) = schema.get("const") {
        assert_eq!(
            val, const_val,
            "at {path}: expected const {const_val}, got {val}"
        );
    }

    if let Some(enum_vals) = schema.get("enum").and_then(Value::as_array) {
        assert!(
            enum_vals.contains(val),
            "at {path}: value {val} not in enum {enum_vals:?}"
        );
    }

    if let Some(type_node) = schema.get("type") {
        let matched = match type_node {
            Value::String(t) => value_matches_type(val, t),
            Value::Array(arr) => arr
                .iter()
                .filter_map(Value::as_str)
                .any(|t| value_matches_type(val, t)),
            _ => panic!("invalid type node at {path}"),
        };
        assert!(
            matched,
            "at {path}: value {val} failed type constraint {type_node}"
        );
    }

    if let Some(min_val) = schema.get("minimum").and_then(Value::as_i64) {
        if let Some(n) = val.as_i64() {
            assert!(n >= min_val, "at {path}: {n} < minimum {min_val}");
        }
    }

    if let Some(obj) = val.as_object() {
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for req in required {
                let key = req.as_str().expect("required key string");
                assert!(
                    obj.contains_key(key),
                    "at {path}: missing required key '{key}'"
                );
            }
        }

        let props = schema.get("properties").and_then(Value::as_object);
        let allow_additional = schema
            .get("additionalProperties")
            .and_then(Value::as_bool)
            .unwrap_or(true);

        for (k, v) in obj {
            if let Some(prop_schema) = props.and_then(|p| p.get(k)) {
                validate_against_schema(v, prop_schema, &format!("{path}.{k}"));
            } else if !allow_additional {
                panic!("at {path}: unexpected additional property '{k}'");
            }
        }
    }

    if let Some(arr) = val.as_array() {
        if let Some(item_schema) = schema.get("items") {
            for (idx, item) in arr.iter().enumerate() {
                validate_against_schema(item, item_schema, &format!("{path}[{idx}]"));
            }
        }
    }
}

#[test]
fn capabilities_json_conforms_to_envelope_and_capabilities_schemas() {
    let envelope_schema = load_schema("cli-envelope.schema.json");
    let capabilities_schema = load_schema("capabilities.schema.json");

    let output = Command::new(env!("CARGO_BIN_EXE_adr"))
        .args([
            "--repo-root",
            workspace_root().to_str().unwrap(),
            "capabilities",
            "--json",
        ])
        .output()
        .expect("run adr capabilities --json");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let envelope: Value = serde_json::from_slice(&output.stdout).expect("valid JSON envelope");
    validate_against_schema(&envelope, &envelope_schema, "$");
    assert_eq!(envelope["ok"], true);
    validate_against_schema(&envelope["data"], &capabilities_schema, "$.data");

    let rules = envelope["data"]["audit_rules"]
        .as_array()
        .expect("rules array");
    assert_eq!(rules.len(), 11);
    for rule in rules {
        let id = rule["rule_id"].as_str().expect("rule_id");
        assert!(id.starts_with("ADR") && id.len() == 6);
    }
}

#[test]
fn config_json_and_error_envelopes_conform_to_cli_envelope_schema() {
    let envelope_schema = load_schema("cli-envelope.schema.json");

    let ok_out = Command::new(env!("CARGO_BIN_EXE_adr"))
        .args([
            "--repo-root",
            workspace_root().to_str().unwrap(),
            "config",
            "--json",
        ])
        .output()
        .expect("run adr config --json");
    assert!(ok_out.status.success());
    let ok_env: Value = serde_json::from_slice(&ok_out.stdout).expect("valid JSON");
    validate_against_schema(&ok_env, &envelope_schema, "$");
    assert_eq!(ok_env["data"]["config_source"], "toml");

    let err_out = Command::new(env!("CARGO_BIN_EXE_adr"))
        .args(["schema", "nonexistent-schema", "--json"])
        .output()
        .expect("run adr schema nonexistent --json");
    assert!(!err_out.status.success());
    let err_env: Value = serde_json::from_slice(&err_out.stdout).expect("valid failure JSON");
    validate_against_schema(&err_env, &envelope_schema, "$");
    assert_eq!(err_env["ok"], false);
    assert!(!err_env["diagnostics"].as_array().expect("diags").is_empty());
}
