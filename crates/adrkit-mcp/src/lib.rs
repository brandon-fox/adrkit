#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use adrkit_core::config::ResolvedConfig;
use adrkit_core::models::{
    builtin_command_catalog, builtin_rule_catalog, AdrStatus, CapabilitiesReport, InvocationPersona,
};
use adrkit_core::parser::{discover_adr_files, parse_adr_file, resolve_adr_target};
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
        let Some(target) = arguments.get("id_or_path").and_then(Value::as_str) else {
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
        let status_filter = match arguments.get("status").and_then(Value::as_str) {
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

    fn handle_tool_call(&self, id: Value, params: &Value) -> RpcResponse {
        let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
            return rpc_err(id, -32602, "Missing required parameter 'name'");
        };
        let arguments = params.get("arguments").unwrap_or(&Value::Null);

        match tool_name {
            "adr_capabilities" => self.call_capabilities(id),
            "adr_get" => self.call_adr_get(id, arguments),
            "adr_list" => self.call_adr_list(id, arguments),
            "adr_context_for_paths" => tool_text(
                id,
                "Tool 'adr_context_for_paths' is scheduled for Milestone M4.",
                true,
            ),
            "adr_audit" => tool_text(id, "Tool 'adr_audit' is scheduled for Milestone M3.", true),
            unknown => rpc_err(id, -32602, format!("Unknown tool: {unknown}")),
        }
    }
}

fn tools_manifest() -> Value {
    json!({
        "tools": [
            {
                "name": "adr_capabilities",
                "description": "Discover active adrkit commands, audit rules, and resolved repo config.",
                "inputSchema": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            },
            {
                "name": "adr_get",
                "description": "Parse and return a full structured ADR record by numeric ID, slug, or path.",
                "inputSchema": {
                    "type": "object",
                    "required": ["id_or_path"],
                    "properties": {
                        "id_or_path": { "type": "string" }
                    },
                    "additionalProperties": false
                }
            },
            {
                "name": "adr_list",
                "description": "List parsed ADR records in the configured records directory, optionally filtered by status.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "status": {
                            "type": "string",
                            "enum": ["proposed", "accepted", "rejected", "deprecated", "superseded"]
                        }
                    },
                    "additionalProperties": false
                }
            },
            {
                "name": "adr_context_for_paths",
                "description": "Return active accepted ADRs and do_not_follow guardrails for file paths (Milestone M4).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "paths": {
                            "type": "array",
                            "items": { "type": "string" }
                        },
                        "diff_base": { "type": ["string", "null"] }
                    }
                }
            },
            {
                "name": "adr_audit",
                "description": "Run ADR001-ADR011 repository compliance audit (Milestone M3).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "pre_merge": { "type": "boolean" }
                    }
                }
            }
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

        // 1. initialize & notification silence & ping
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

        // 2. tools/list advertises adr_get and adr_list
        let list_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)
            .expect("tools/list reply");
        let tools = serde_json::from_str::<Value>(&list_reply).unwrap()["result"]["tools"]
            .as_array()
            .expect("tools array")
            .clone();
        for required in ["adr_capabilities", "adr_get", "adr_list"] {
            assert!(tools.iter().any(|t| t["name"] == required));
        }

        // 3. adr_capabilities
        let cap = call_tool(&server, 3, "adr_capabilities", serde_json::json!({}));
        assert_eq!(cap["result"]["isError"], false);

        // 4. adr_get by numeric shorthand
        let got = call_tool(
            &server,
            4,
            "adr_get",
            serde_json::json!({"id_or_path": "1"}),
        );
        assert_eq!(got["result"]["isError"], false);
        let rec: Value =
            serde_json::from_str(got["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(rec["title"], "Use Rust");

        // 5. adr_list filtered by status=proposed
        let listed = call_tool(
            &server,
            5,
            "adr_list",
            serde_json::json!({"status": "proposed"}),
        );
        assert_eq!(listed["result"]["isError"], false);
        let items: Value =
            serde_json::from_str(listed["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(items.as_array().unwrap().len(), 1);
        assert_eq!(items[0]["format_version"], "v1_madr2");

        // 6. unknown method returns -32601
        let err_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":6,"method":"nope/method"}"#)
            .expect("error reply");
        assert_eq!(
            serde_json::from_str::<Value>(&err_reply).unwrap()["error"]["code"],
            -32601
        );
    }
}
