#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use adrkit_core::audit::{run_audit, AuditOptions};
use adrkit_core::config::ResolvedConfig;
use adrkit_core::lifecycle::{
    deprecate_adr, propose_adr, supersede_adr, transition_proposed, DraftInput,
};
use adrkit_core::models::{
    builtin_command_catalog, builtin_rule_catalog, AdrStatus, AuditMode, CapabilitiesReport,
    InvocationPersona,
};
use adrkit_core::parser::{discover_adr_files, parse_adr_file, resolve_adr_target};
use adrkit_core::templates::list_archetypes;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum McpError {
    #[error("I/O error in stdio MCP loop: {0}")]
    Io(#[from] io::Error),
}

#[derive(Debug, Deserialize)]
struct RpcRequest {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct RpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<RpcError>,
}

#[derive(Debug, Serialize)]
struct RpcError {
    code: i32,
    message: String,
}

fn rpc_ok(id: Value, result: Value) -> RpcResponse {
    RpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(result),
        error: None,
    }
}

fn rpc_err(id: Value, code: i32, message: impl Into<String>) -> RpcResponse {
    RpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(RpcError {
            code,
            message: message.into(),
        }),
    }
}

fn tool_text(id: Value, text: impl Into<String>, is_error: bool) -> RpcResponse {
    rpc_ok(
        id,
        json!({
            "content": [{ "type": "text", "text": text.into() }],
            "isError": is_error
        }),
    )
}

fn tool_json<T: Serialize>(id: Value, value: &T) -> RpcResponse {
    match serde_json::to_string_pretty(value) {
        Ok(payload) => tool_text(id, payload, false),
        Err(err) => tool_text(id, format!("Serialization failed: {err}"), true),
    }
}

fn opt_str_arg<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str)
}

fn string_list_arg(arguments: &Value, key: &str) -> Vec<String> {
    arguments
        .get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub struct McpServer {
    repo_root: PathBuf,
}

impl McpServer {
    pub fn new(repo_root: PathBuf) -> Self {
        Self { repo_root }
    }

    pub fn handle_line(&self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }

        let req: RpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(err) => {
                let resp = rpc_err(Value::Null, -32700, format!("Parse error: {err}"));
                return serde_json::to_string(&resp).ok();
            }
        };

        // JSON-RPC 2.0 notifications have no `id` and MUST NOT receive a response.
        let id = req.id?;

        let resp = match req.method.as_str() {
            "initialize" => rpc_ok(
                id,
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "adrkit",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            ),
            "ping" => rpc_ok(id, json!({})),
            "tools/list" => rpc_ok(id, tools_manifest()),
            "tools/call" => self.handle_tool_call(id, &req.params),
            other => rpc_err(id, -32601, format!("Method not found: {other}")),
        };

        serde_json::to_string(&resp).ok()
    }

    fn load_config(&self) -> Result<ResolvedConfig, String> {
        let env_map: BTreeMap<String, String> = std::env::vars().collect();
        ResolvedConfig::load(&self.repo_root, &env_map)
            .map_err(|err| format!("Configuration resolution failed: {err}"))
    }

    fn call_capabilities(&self, id: Value) -> RpcResponse {
        let cfg = match self.load_config() {
            Ok(c) => c,
            Err(msg) => return tool_text(id, msg, true),
        };
        let report = CapabilitiesReport {
            binary_name: "adrkit".to_string(),
            invoked_as: InvocationPersona::Adr,
            version: env!("CARGO_PKG_VERSION").to_string(),
            non_interactive: true,
            supported_personas: vec![
                InvocationPersona::Adr,
                InvocationPersona::Pyadr,
                InvocationPersona::GitAdr,
            ],
            supported_formats: vec![
                "text".to_string(),
                "json".to_string(),
                "sarif".to_string(),
                "github".to_string(),
            ],
            commands: builtin_command_catalog(),
            audit_rules: builtin_rule_catalog(),
            resolved_config: cfg.to_summary(),
        };
        tool_json(id, &report)
    }

    fn call_adr_get(&self, id: Value, arguments: &Value) -> RpcResponse {
        let Some(target) = opt_str_arg(arguments, "id_or_path") else {
            return rpc_err(id, -32602, "Missing required argument 'id_or_path'");
        };
        let cfg = match self.load_config() {
            Ok(c) => c,
            Err(msg) => return tool_text(id, msg, true),
        };
        let records_dir = self.repo_root.join(&cfg.records_dir);
        let path = match resolve_adr_target(&self.repo_root, &records_dir, target) {
            Ok(p) => p,
            Err(err) => return tool_text(id, err.to_string(), true),
        };
        match parse_adr_file(&self.repo_root, &path) {
            Ok(record) => tool_json(id, &record),
            Err(err) => tool_text(id, err.to_string(), true),
        }
    }

    fn call_adr_list(&self, id: Value, arguments: &Value) -> RpcResponse {
        let status_filter = match opt_str_arg(arguments, "status") {
            Some(raw) => match AdrStatus::parse_token(raw) {
                Some(parsed) => Some(parsed),
                None => return tool_text(id, format!("Invalid ADR status filter '{raw}'"), true),
            },
            None => None,
        };
        let cfg = match self.load_config() {
            Ok(c) => c,
            Err(msg) => return tool_text(id, msg, true),
        };
        let records_dir = self.repo_root.join(&cfg.records_dir);
        let paths = match discover_adr_files(&records_dir) {
            Ok(p) => p,
            Err(err) => return tool_text(id, format!("Failed to scan records dir: {err}"), true),
        };
        let mut records = Vec::new();
        for path in paths {
            match parse_adr_file(&self.repo_root, &path) {
                Ok(rec) => {
                    if status_filter.is_none() || status_filter == Some(rec.frontmatter.status) {
                        records.push(rec);
                    }
                }
                Err(err) => return tool_text(id, err.to_string(), true),
            }
        }
        tool_json(id, &records)
    }

    fn call_adr_propose(&self, id: Value, arguments: &Value) -> RpcResponse {
        let Some(title) = opt_str_arg(arguments, "title") else {
            return rpc_err(id, -32602, "Missing required argument 'title'");
        };
        let cfg = match self.load_config() {
            Ok(c) => c,
            Err(msg) => return tool_text(id, msg, true),
        };
        let draft = DraftInput {
            archetype: opt_str_arg(arguments, "archetype").map(ToString::to_string),
            review_after: opt_str_arg(arguments, "review_after").map(ToString::to_string),
            context: opt_str_arg(arguments, "context").map(ToString::to_string),
            decision: opt_str_arg(arguments, "decision").map(ToString::to_string),
            consequences: opt_str_arg(arguments, "consequences").map(ToString::to_string),
            owners: string_list_arg(arguments, "owners"),
            deciders: string_list_arg(arguments, "deciders"),
            tags: string_list_arg(arguments, "tags"),
            affects: string_list_arg(arguments, "affects"),
        };
        match propose_adr(&self.repo_root, &cfg, title, &draft, None) {
            Ok(rep) => tool_json(id, &rep),
            Err(err) => tool_text(id, err.to_string(), true),
        }
    }

    fn call_adr_list_templates(&self, id: Value) -> RpcResponse {
        let cfg = match self.load_config() {
            Ok(c) => c,
            Err(msg) => return tool_text(id, msg, true),
        };
        let items = list_archetypes(&self.repo_root, &cfg);
        tool_json(id, &items)
    }

    fn call_adr_audit(&self, id: Value, arguments: &Value) -> RpcResponse {
        let cfg = match self.load_config() {
            Ok(c) => c,
            Err(msg) => return tool_text(id, msg, true),
        };
        let pre_merge = arguments
            .get("pre_merge")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let compat_pyadr = arguments
            .get("compat_pyadr")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let fix = arguments
            .get("fix")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mode = if pre_merge {
            AuditMode::PreMerge
        } else if compat_pyadr {
            AuditMode::CompatPyadr
        } else {
            AuditMode::Full
        };
        match run_audit(
            &self.repo_root,
            &cfg,
            &AuditOptions {
                mode,
                fix,
                today: None,
            },
        ) {
            Ok(rep) => tool_json(id, &rep),
            Err(err) => tool_text(id, err.to_string(), true),
        }
    }

    fn call_adr_transition(&self, id: Value, arguments: &Value, status: AdrStatus) -> RpcResponse {
        let cfg = match self.load_config() {
            Ok(c) => c,
            Err(msg) => return tool_text(id, msg, true),
        };
        let target = opt_str_arg(arguments, "id_or_path");
        match transition_proposed(&self.repo_root, &cfg, target, status) {
            Ok(rep) => tool_json(id, &rep),
            Err(err) => tool_text(id, err.to_string(), true),
        }
    }

    fn call_adr_deprecate(&self, id: Value, arguments: &Value) -> RpcResponse {
        let Some(target) = opt_str_arg(arguments, "id_or_path") else {
            return rpc_err(id, -32602, "Missing required argument 'id_or_path'");
        };
        let cfg = match self.load_config() {
            Ok(c) => c,
            Err(msg) => return tool_text(id, msg, true),
        };
        let reason = opt_str_arg(arguments, "reason");
        match deprecate_adr(&self.repo_root, &cfg, target, reason) {
            Ok(rep) => tool_json(id, &rep),
            Err(err) => tool_text(id, err.to_string(), true),
        }
    }

    fn call_adr_supersede(&self, id: Value, arguments: &Value) -> RpcResponse {
        let Some(old_id) = opt_str_arg(arguments, "old_id") else {
            return rpc_err(id, -32602, "Missing required argument 'old_id'");
        };
        let Some(new_id) = opt_str_arg(arguments, "new_id") else {
            return rpc_err(id, -32602, "Missing required argument 'new_id'");
        };
        let accept = arguments
            .get("accept")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let cfg = match self.load_config() {
            Ok(c) => c,
            Err(msg) => return tool_text(id, msg, true),
        };
        match supersede_adr(&self.repo_root, &cfg, old_id, new_id, accept) {
            Ok(rep) => tool_json(id, &rep),
            Err(err) => tool_text(id, err.to_string(), true),
        }
    }

    fn handle_tool_call(&self, id: Value, params: &Value) -> RpcResponse {
        let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
            return rpc_err(id, -32602, "Missing required parameter 'name'");
        };
        let arguments = params.get("arguments").unwrap_or(&Value::Null);

        match tool_name {
            "adr_capabilities" => self.call_capabilities(id),
            "adr_get" => self.call_adr_get(id, arguments),
            "adr_list" => self.call_adr_list(id, arguments),
            "adr_list_templates" => self.call_adr_list_templates(id),
            "adr_propose" => self.call_adr_propose(id, arguments),
            "adr_accept" => self.call_adr_transition(id, arguments, AdrStatus::Accepted),
            "adr_reject" => self.call_adr_transition(id, arguments, AdrStatus::Rejected),
            "adr_deprecate" => self.call_adr_deprecate(id, arguments),
            "adr_supersede" => self.call_adr_supersede(id, arguments),
            "adr_audit" => self.call_adr_audit(id, arguments),
            "adr_context_for_paths" => tool_text(
                id,
                "Tool 'adr_context_for_paths' is scheduled for Milestone M4.",
                true,
            ),
            unknown => rpc_err(id, -32602, format!("Unknown tool: {unknown}")),
        }
    }
}

fn tool_entry(name: &str, description: &str, required: &[&str], properties: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "required": required,
            "properties": properties,
            "additionalProperties": false
        }
    })
}

fn tools_manifest() -> Value {
    let string_arr = json!({ "type": "array", "items": { "type": "string" } });
    json!({
        "tools": [
            tool_entry(
                "adr_capabilities",
                "Discover active adrkit commands, audit rules, and resolved repo config.",
                &[],
                json!({}),
            ),
            tool_entry(
                "adr_get",
                "Parse and return a full structured ADR record by numeric ID, slug, or path.",
                &["id_or_path"],
                json!({ "id_or_path": { "type": "string" } }),
            ),
            tool_entry(
                "adr_list",
                "List parsed ADR records in the configured records directory, optionally filtered by status.",
                &[],
                json!({
                    "status": {
                        "type": "string",
                        "enum": ["proposed", "accepted", "rejected", "deprecated", "superseded"]
                    }
                }),
            ),
            tool_entry(
                "adr_list_templates",
                "List resolved 3-tier archetypes and schema.yaml requirements.",
                &[],
                json!({}),
            ),
            tool_entry(
                "adr_propose",
                "Create a new proposed ADR draft (XXXX-slug.md or sequential NNNN-slug.md).",
                &["title"],
                json!({
                    "title": { "type": "string" },
                    "archetype": { "type": "string" },
                    "review_after": { "type": "string" },
                    "context": { "type": "string" },
                    "decision": { "type": "string" },
                    "consequences": { "type": "string" },
                    "owners": string_arr,
                    "deciders": string_arr,
                    "tags": string_arr,
                    "affects": string_arr
                }),
            ),
            tool_entry(
                "adr_accept",
                "Accept a proposed ADR and assign its sequential numeric ID.",
                &[],
                json!({ "id_or_path": { "type": "string" } }),
            ),
            tool_entry(
                "adr_reject",
                "Reject a proposed ADR and assign its sequential numeric ID.",
                &[],
                json!({ "id_or_path": { "type": "string" } }),
            ),
            tool_entry(
                "adr_deprecate",
                "Mark an accepted ADR as deprecated with an optional reason.",
                &["id_or_path"],
                json!({
                    "id_or_path": { "type": "string" },
                    "reason": { "type": "string" }
                }),
            ),
            tool_entry(
                "adr_supersede",
                "Atomically supersede an accepted ADR with bidirectional DAG validation.",
                &["old_id", "new_id"],
                json!({
                    "old_id": { "type": "string" },
                    "new_id": { "type": "string" },
                    "accept": { "type": "boolean" }
                }),
            ),
            tool_entry(
                "adr_audit",
                "Run full ADR001-ADR011 repository compliance audit.",
                &[],
                json!({
                    "pre_merge": { "type": "boolean" },
                    "compat_pyadr": { "type": "boolean" },
                    "fix": { "type": "boolean" }
                }),
            ),
            tool_entry(
                "adr_context_for_paths",
                "Return active accepted ADRs and do_not_follow guardrails for file paths (Milestone M4).",
                &[],
                json!({
                    "paths": { "type": "array", "items": { "type": "string" } },
                    "diff_base": { "type": ["string", "null"] }
                }),
            ),
        ]
    })
}

pub fn run_stdio(repo_root: PathBuf) -> Result<(), McpError> {
    let server = McpServer::new(repo_root);
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        if let Some(reply) = server.handle_line(&line) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::McpServer;
    use serde_json::Value;
    use tempfile::TempDir;

    fn call_tool(server: &McpServer, id: u64, name: &str, args: Value) -> Value {
        let req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        });
        let reply = server
            .handle_line(&req.to_string())
            .expect("tool call produces reply");
        serde_json::from_str(&reply).expect("valid JSON-RPC reply")
    }

    fn parse_tool_payload(reply: &Value) -> Value {
        assert_eq!(
            reply["result"]["isError"], false,
            "unexpected error: {reply}"
        );
        serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap())
            .expect("valid JSON tool payload")
    }

    #[test]
    fn mcp_lifecycle_capabilities_get_list_and_errors() {
        let dir = TempDir::new().expect("tempdir");
        std::fs::write(
            dir.path().join(".adr.toml"),
            "records_dir = \"arch/adrs\"\n",
        )
        .expect("write .adr.toml");
        let adr_dir = dir.path().join("arch/adrs");
        std::fs::create_dir_all(&adr_dir).expect("mkdir");
        std::fs::write(
            adr_dir.join("0001-use-rust.md"),
            "---\nstatus: accepted\ndate: 2026-12-11\n---\n\n# Use Rust\n\n## Decision\n\nStatic binary.\n",
        )
        .expect("write 0001");
        std::fs::write(
            adr_dir.join("XXXX-draft-mcp.md"),
            "# Draft MCP\n\n* Status: proposed\n* Date: 2026-12-11\n\n## Context\n\nDraft.\n",
        )
        .expect("write XXXX");

        let server = McpServer::new(dir.path().to_path_buf());

        let init_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
            .expect("initialize reply");
        assert_eq!(
            serde_json::from_str::<Value>(&init_reply).unwrap()["result"]["serverInfo"]["name"],
            "adrkit"
        );
        assert!(server
            .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());

        let list_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)
            .expect("tools/list reply");
        let tools = serde_json::from_str::<Value>(&list_reply).unwrap()["result"]["tools"]
            .as_array()
            .expect("tools array")
            .clone();
        for required in [
            "adr_capabilities",
            "adr_get",
            "adr_list",
            "adr_list_templates",
            "adr_propose",
            "adr_accept",
            "adr_supersede",
            "adr_audit",
        ] {
            assert!(tools.iter().any(|t| t["name"] == required));
        }

        let cap = call_tool(&server, 3, "adr_capabilities", serde_json::json!({}));
        assert_eq!(cap["result"]["isError"], false);

        let templates = parse_tool_payload(&call_tool(
            &server,
            10,
            "adr_list_templates",
            serde_json::json!({}),
        ));
        assert_eq!(templates.as_array().unwrap().len(), 6);

        let rec = parse_tool_payload(&call_tool(
            &server,
            4,
            "adr_get",
            serde_json::json!({"id_or_path": "1"}),
        ));
        assert_eq!(rec["title"], "Use Rust");

        let items = parse_tool_payload(&call_tool(
            &server,
            5,
            "adr_list",
            serde_json::json!({"status": "proposed"}),
        ));
        assert_eq!(items.as_array().unwrap().len(), 1);

        // Propose -> accept -> supersede -> audit roundtrip over MCP
        let accepted = parse_tool_payload(&call_tool(
            &server,
            6,
            "adr_accept",
            serde_json::json!({"id_or_path": "XXXX-draft-mcp"}),
        ));
        assert_eq!(accepted["primary_record"]["numeric_id"], "0002");

        let proposed = parse_tool_payload(&call_tool(
            &server,
            7,
            "adr_propose",
            serde_json::json!({"title": "Use SQLite Storage"}),
        ));
        assert_eq!(proposed["primary_record"]["is_draft_xxxx"], true);

        let superseded = parse_tool_payload(&call_tool(
            &server,
            8,
            "adr_supersede",
            serde_json::json!({"old_id": "0002", "new_id": "XXXX-use-sqlite-storage", "accept": true}),
        ));
        assert_eq!(
            superseded["primary_record"]["frontmatter"]["status"],
            "superseded"
        );
        assert_eq!(superseded["secondary_record"]["numeric_id"], "0003");

        let audited =
            parse_tool_payload(&call_tool(&server, 11, "adr_audit", serde_json::json!({})));
        assert!(audited["checked_records"].as_u64().unwrap() >= 3);

        let err_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":9,"method":"nope/method"}"#)
            .expect("error reply");
        assert_eq!(
            serde_json::from_str::<Value>(&err_reply).unwrap()["error"]["code"],
            -32601
        );
    }
}
