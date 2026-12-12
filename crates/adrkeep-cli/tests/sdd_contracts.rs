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

fn run_adr_json(args: &[&str]) -> (bool, Value) {
    let output = Command::new(env!("CARGO_BIN_EXE_adrkeep"))
        .args(args)
        .output()
        .expect("run adrkeep binary");
    let json: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "invalid JSON stdout for {args:?}: {e}\nstderr: {}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output.status.success(), json)
}

#[test]
fn capabilities_json_conforms_to_envelope_and_capabilities_schemas() {
    let envelope_schema = load_schema("cli-envelope.schema.json");
    let capabilities_schema = load_schema("capabilities.schema.json");
    let root = workspace_root().to_str().unwrap();

    let (ok, envelope) = run_adr_json(&["--repo-root", root, "capabilities", "--json"]);
    assert!(ok);
    validate_against_schema(&envelope, &envelope_schema, "$");
    assert_eq!(envelope["ok"], true);
    validate_against_schema(&envelope["data"], &capabilities_schema, "$.data");

    let commands = envelope["data"]["commands"]
        .as_array()
        .expect("commands array");
    assert!(commands
        .iter()
        .any(|c| c["name"] == "context" && c["status"] == "ready"));
    assert!(commands.iter().all(|c| c["status"] == "ready"));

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
    let root = workspace_root().to_str().unwrap();

    let (ok, ok_env) = run_adr_json(&["--repo-root", root, "config", "--json"]);
    assert!(ok);
    validate_against_schema(&ok_env, &envelope_schema, "$");
    assert_eq!(ok_env["data"]["config_source"], "toml");

    let (err_ok, err_env) = run_adr_json(&["schema", "nonexistent-schema", "--json"]);
    assert!(!err_ok);
    validate_against_schema(&err_env, &envelope_schema, "$");
    assert_eq!(err_env["ok"], false);
    assert!(!err_env["diagnostics"].as_array().expect("diags").is_empty());
}

#[test]
fn inspect_and_list_conform_to_envelope_and_adr_record_schemas() {
    let envelope_schema = load_schema("cli-envelope.schema.json");
    let record_schema = load_schema("adr-record.schema.json");
    let root = workspace_root().to_str().unwrap();

    let (ok_inspect, inspect_env) =
        run_adr_json(&["--repo-root", root, "inspect", "0001", "--json"]);
    assert!(ok_inspect);
    validate_against_schema(&inspect_env, &envelope_schema, "$");
    validate_against_schema(&inspect_env["data"], &record_schema, "$.data");
    assert_eq!(inspect_env["data"]["numeric_id"], "0001");

    let (ok_inspect_5, inspect_env_5) =
        run_adr_json(&["--repo-root", root, "inspect", "0005", "--json"]);
    assert!(ok_inspect_5);
    validate_against_schema(&inspect_env_5, &envelope_schema, "$");
    validate_against_schema(&inspect_env_5["data"], &record_schema, "$.data");
    assert_eq!(inspect_env_5["data"]["numeric_id"], "0005");
    assert_eq!(
        inspect_env_5["data"]["frontmatter"]["archetype"],
        "vendor-eval"
    );

    let (ok_list, list_env) = run_adr_json(&["--repo-root", root, "list", "--json"]);
    assert!(ok_list);
    validate_against_schema(&list_env, &envelope_schema, "$");
    let records = list_env["data"].as_array().expect("records array");
    // Count ADR files on disk rather than hardcoding, so new dogfood ADRs don't break this test.
    let expected = std::fs::read_dir(workspace_root().join("docs/adr"))
        .expect("docs/adr")
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.ends_with(".md") && name != "index.md"
        })
        .count();
    assert_eq!(records.len(), expected);
    for (idx, rec) in records.iter().enumerate() {
        validate_against_schema(rec, &record_schema, &format!("$.data[{idx}]"));
    }
}

#[test]
fn lifecycle_commands_conform_to_envelope_and_lifecycle_result_schemas() {
    let envelope_schema = load_schema("cli-envelope.schema.json");
    let lifecycle_schema = load_schema("lifecycle-result.schema.json");
    let record_schema = load_schema("adr-record.schema.json");

    let (_, schema_env) = run_adr_json(&["schema", "lifecycle", "--json"]);
    validate_against_schema(&schema_env, &envelope_schema, "$");
    assert_eq!(schema_env["data"]["title"], "AdrLifecycleReport");

    let tmp = tempfile::TempDir::new().expect("tempdir");
    let root = tmp.path().to_str().unwrap();

    let steps: Vec<Vec<&str>> = vec![
        vec!["--repo-root", root, "init", "--format", "v2", "--json"],
        vec![
            "--repo-root",
            root,
            "propose",
            "Adopt SQLite Storage",
            "--json",
        ],
        vec!["--repo-root", root, "accept", "--json"],
        vec!["--repo-root", root, "propose", "Use WAL Mode", "--json"],
        vec![
            "--repo-root",
            root,
            "supersede",
            "0001",
            "XXXX-use-wal-mode",
            "--accept",
            "--json",
        ],
        vec!["--repo-root", root, "index", "--mermaid", "--json"],
    ];

    for args in steps {
        let (ok, env) = run_adr_json(&args);
        assert!(ok, "command {args:?} failed: {env}");
        validate_against_schema(&env, &envelope_schema, "$");
        validate_against_schema(&env["data"], &lifecycle_schema, "$.data");
        if env["data"]["primary_record"].is_object() {
            validate_against_schema(
                &env["data"]["primary_record"],
                &record_schema,
                "$.data.primary_record",
            );
        }
        if env["data"]["secondary_record"].is_object() {
            validate_against_schema(
                &env["data"]["secondary_record"],
                &record_schema,
                "$.data.secondary_record",
            );
        }
    }
}

#[test]
fn companion_binaries_dispatch_and_cli_usage_envelope_conform() {
    let envelope_schema = load_schema("cli-envelope.schema.json");
    let capabilities_schema = load_schema("capabilities.schema.json");
    let root = workspace_root().to_str().unwrap();

    for (bin_path, expected_persona) in [
        (env!("CARGO_BIN_EXE_adrkeep"), "adrkeep"),
        (env!("CARGO_BIN_EXE_pyadr"), "pyadr"),
        (env!("CARGO_BIN_EXE_git-adr"), "git-adr"),
    ] {
        let output = Command::new(bin_path)
            .env_remove("ADRKEEP_INVOKED_AS")
            .args(["--repo-root", root, "capabilities", "--json"])
            .output()
            .unwrap_or_else(|e| panic!("failed to run {expected_persona}: {e}"));
        assert!(
            output.status.success(),
            "{expected_persona} capabilities failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let env: Value = serde_json::from_slice(&output.stdout).expect("valid JSON envelope");
        validate_against_schema(&env, &envelope_schema, "$");
        assert_eq!(env["ok"], true);
        assert_eq!(env["data"]["binary_name"], "adrkeep");
        assert_eq!(env["data"]["invoked_as"], expected_persona);
        validate_against_schema(&env["data"], &capabilities_schema, "$.data");
    }

    let usage_out = Command::new(env!("CARGO_BIN_EXE_adrkeep"))
        .args(["--json", "nonexistent-subcmd"])
        .output()
        .expect("run adrkeep invalid usage");
    assert_eq!(usage_out.status.code(), Some(2));
    let usage_env: Value = serde_json::from_slice(&usage_out.stdout).expect("valid usage JSON");
    validate_against_schema(&usage_env, &envelope_schema, "$");
    assert_eq!(usage_env["ok"], false);
    assert_eq!(usage_env["exit_code"], 2);
    assert_eq!(usage_env["diagnostics"][0]["code"], "CLI_USAGE_ERROR");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::TempDir::new().expect("tempdir");
        let run_git = |args: &[&str]| {
            let out = Command::new("git")
                .current_dir(tmp.path())
                .args(args)
                .output()
                .expect("git");
            assert!(
                out.status.success(),
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run_git(&["init"]);
        run_git(&["symbolic-ref", "HEAD", "refs/heads/main"]);
        run_git(&["config", "user.name", "ADR Test"]);
        run_git(&["config", "user.email", "adr@example.com"]);
        run_git(&["config", "commit.gpgsign", "false"]);
        run_git(&["commit", "--allow-empty", "-m", "init"]);

        let sentinel = tmp.path().join("hook-env-sentinel.txt");
        let hook = tmp.path().join(".git/hooks/post-checkout");
        std::fs::write(
            &hook,
            format!(
                "#!/bin/sh\nprintf '%s' \"${{ADRKEEP_INVOKED_AS:-UNSET}}\" > '{}'\n",
                sentinel.display()
            ),
        )
        .expect("write hook");
        let mut perms = std::fs::metadata(&hook).expect("meta").permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&hook, perms).expect("chmod");

        let out = Command::new(env!("CARGO_BIN_EXE_git-adr"))
            .current_dir(tmp.path())
            .env_remove("ADRKEEP_INVOKED_AS")
            .args(["new", "Check Hook Env"])
            .output()
            .expect("run git-adr new");
        assert!(
            out.status.success(),
            "git-adr new failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let captured = std::fs::read_to_string(&sentinel).expect("sentinel read");
        assert_eq!(captured, "UNSET");
    }
}

#[test]
fn audit_and_sarif_outputs_conform_to_schemas_and_dogfood_repo_passes() {
    let envelope_schema = load_schema("cli-envelope.schema.json");
    let audit_schema = load_schema("audit-report.schema.json");
    let root = workspace_root().to_str().unwrap();

    let (ok_schema, schema_env) = run_adr_json(&["schema", "audit", "--json"]);
    assert!(ok_schema);
    validate_against_schema(&schema_env, &envelope_schema, "$");
    assert_eq!(schema_env["data"]["title"], "AdrAuditReport");

    let (ok_audit, audit_env) = run_adr_json(&[
        "--repo-root",
        root,
        "audit",
        "--pre-merge",
        "--format",
        "json",
    ]);
    assert!(ok_audit, "dogfood audit failed: {audit_env}");
    validate_against_schema(&audit_env, &envelope_schema, "$");
    validate_against_schema(&audit_env["data"], &audit_schema, "$.data");
    assert_eq!(audit_env["data"]["error_count"], 0);
    assert_eq!(audit_env["data"]["warning_count"], 0);

    let (ok_sarif, sarif) = run_adr_json(&["--repo-root", root, "audit", "--format", "sarif"]);
    assert!(ok_sarif);
    assert_eq!(sarif["version"], "2.1.0");
    assert_eq!(sarif["runs"][0]["tool"]["driver"]["name"], "adrkeep");
    assert_eq!(
        sarif["runs"][0]["tool"]["driver"]["rules"]
            .as_array()
            .unwrap()
            .len(),
        11
    );
}

#[test]
fn context_json_conforms_to_envelope_and_context_bundle_schemas_and_migrate_dry_run() {
    let envelope_schema = load_schema("cli-envelope.schema.json");
    let context_schema = load_schema("context-bundle.schema.json");

    let (ok_schema, schema_env) = run_adr_json(&["schema", "context", "--json"]);
    assert!(ok_schema);
    validate_against_schema(&schema_env, &envelope_schema, "$");
    assert_eq!(schema_env["data"]["title"], "AgentContextBundle");

    let dir = tempfile::TempDir::new().expect("tempdir");
    let root = dir.path().to_str().unwrap();

    let (ok_init, _) = run_adr_json(&[
        "--repo-root",
        root,
        "init",
        "--format",
        "v2",
        "--agents",
        "--json",
    ]);
    assert!(ok_init);
    assert!(dir.path().join(".agents/skills/adr/SKILL.md").is_file());
    assert!(dir.path().join("AGENTS.md").is_file());
    assert!(dir.path().join(".mcp.json").is_file());

    let _ = run_adr_json(&[
        "--repo-root",
        root,
        "propose",
        "Use Structured Logging",
        "--affects",
        "src/api/**",
        "--json",
    ]);
    let (ok_acc, _) = run_adr_json(&["--repo-root", root, "accept", "--json"]);
    assert!(ok_acc);

    let _ = run_adr_json(&[
        "--repo-root",
        root,
        "propose",
        "Log Raw Payloads",
        "--affects",
        "src/api/**",
        "--json",
    ]);
    let (ok_rej, _) = run_adr_json(&["--repo-root", root, "reject", "--json"]);
    assert!(ok_rej);

    let (ok_ctx, ctx_env) = run_adr_json(&[
        "--repo-root",
        root,
        "context",
        "src/api/handler.rs",
        "--token-budget",
        "600",
        "--json",
    ]);
    assert!(ok_ctx, "adrkeep context failed: {ctx_env}");
    validate_against_schema(&ctx_env, &envelope_schema, "$");
    assert_eq!(ctx_env["command"], "context");
    assert_eq!(ctx_env["ok"], true);
    validate_against_schema(&ctx_env["data"], &context_schema, "$.data");

    let active = ctx_env["data"]["active_decisions"].as_array().unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0]["id"], "0001");
    assert_eq!(active[0]["status"], "accepted");

    let dnf = ctx_env["data"]["do_not_follow"].as_array().unwrap();
    assert_eq!(dnf.len(), 1);
    assert_eq!(dnf[0]["id"], "0002");
    assert_eq!(dnf[0]["status"], "rejected");

    let legacy_path = dir.path().join("docs/adr/0099-legacy-v1.md");
    let legacy_raw =
        "# 99. Legacy Record\n\n* Status: accepted\n* Date: 2025-01-15\n\n## Context\n\nOld text\n";
    std::fs::write(&legacy_path, legacy_raw).expect("write v1");
    let (ok_dry, dry_env) = run_adr_json(&[
        "--repo-root",
        root,
        "migrate",
        "--all",
        "--dry-run",
        "--json",
    ]);
    assert!(ok_dry, "dry-run failed: {dry_env}");
    assert_eq!(
        std::fs::read_to_string(&legacy_path).expect("read"),
        legacy_raw
    );
}

#[test]
fn openspec_living_specs_conform_to_structure_and_context_budget() {
    let root = workspace_root();
    assert!(
        root.join("openspec/config.yaml").is_file(),
        "openspec/config.yaml must exist"
    );

    for cap in [
        "dual-parser",
        "lifecycle-graph",
        "templates-and-audit",
        "agent-context-mcp",
        "packaging-and-compat",
        "release-readiness-gates",
    ] {
        let path = root.join("openspec/specs").join(cap).join("spec.md");
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("missing OpenSpec spec {}: {err}", path.display()));
        let lines = raw.lines().count();
        assert!(
            lines < 300,
            "OpenSpec capability '{}' exceeds 300-line context budget ({lines} lines)",
            cap
        );
        for required_marker in [
            "## Purpose",
            "## Requirements",
            "### Requirement:",
            "#### Scenario:",
        ] {
            assert!(
                raw.contains(required_marker),
                "OpenSpec capability '{}' missing required section '{}'",
                cap,
                required_marker
            );
        }
    }
}
