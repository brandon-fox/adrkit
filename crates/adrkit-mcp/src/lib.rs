#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use adrkit_core::config::ResolvedConfig;
use adrkit_core::models::{
    builtin_command_catalog, builtin_rule_catalog, CapabilitiesReport, InvocationPersona,
};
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
                let resp = RpcResponse {
                    jsonrpc: "2.0",
                    id: Value::Null,
                    result: None,
                    error: Some(RpcError {
                        code: -32700,
                        message: format!("Parse error: {err}"),
                    }),
                };
                return serde_json::to_string(&resp).ok();
            }
        };

        // JSON-RPC 2.0 notifications have no `id` and MUST NOT receive a response.
        let id = req.id?;

        let resp = match req.method.as_str() {
            "initialize" => RpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {
                        "tools": {}
                    },
                    "serverInfo": {
                        "name": "adrkit",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                })),
                error: None,
            },
            "ping" => RpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({})),
                error: None,
            },
            "tools/list" => RpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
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
                })),
                error: None,
            },
            "tools/call" => self.handle_tool_call(id, &req.params),
            other => RpcResponse {
                jsonrpc: "2.0",
                id,
                result: None,
                error: Some(RpcError {
                    code: -32601,
                    message: format!("Method not found: {other}"),
                }),
            },
        };

        serde_json::to_string(&resp).ok()
    }

    fn handle_tool_call(&self, id: Value, params: &Value) -> RpcResponse {
        let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
            return RpcResponse {
                jsonrpc: "2.0",
                id,
                result: None,
                error: Some(RpcError {
                    code: -32602,
                    message: "Missing required parameter 'name'".to_string(),
                }),
            };
        };

        match tool_name {
            "adr_capabilities" => {
                let env_map: BTreeMap<String, String> = std::env::vars().collect();
                match ResolvedConfig::load(&self.repo_root, &env_map) {
                    Ok(cfg) => {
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
                        let payload = serde_json::to_string_pretty(&report)
                            .unwrap_or_else(|_| "{}".to_string());
                        RpcResponse {
                            jsonrpc: "2.0",
                            id,
                            result: Some(json!({
                                "content": [
                                    {
                                        "type": "text",
                                        "text": payload
                                    }
                                ],
                                "isError": false
                            })),
                            error: None,
                        }
                    }
                    Err(err) => RpcResponse {
                        jsonrpc: "2.0",
                        id,
                        result: Some(json!({
                            "content": [
                                {
                                    "type": "text",
                                    "text": format!("Configuration resolution failed: {err}")
                                }
                            ],
                            "isError": true
                        })),
                        error: None,
                    },
                }
            }
            "adr_context_for_paths" => RpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
                    "content": [
                        {
                            "type": "text",
                            "text": "Tool 'adr_context_for_paths' is scheduled for Milestone M4."
                        }
                    ],
                    "isError": true
                })),
                error: None,
            },
            "adr_audit" => RpcResponse {
                jsonrpc: "2.0",
                id,
                result: Some(json!({
                    "content": [
                        {
                            "type": "text",
                            "text": "Tool 'adr_audit' is scheduled for Milestone M3."
                        }
                    ],
                    "isError": true
                })),
                error: None,
            },
            unknown => RpcResponse {
                jsonrpc: "2.0",
                id,
                result: None,
                error: Some(RpcError {
                    code: -32602,
                    message: format!("Unknown tool: {unknown}"),
                }),
            },
        }
    }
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

    #[test]
    fn mcp_lifecycle_initialize_notification_tools_and_unknown_method() {
        let dir = TempDir::new().expect("tempdir");
        std::fs::write(
            dir.path().join(".adr.toml"),
            "records_dir = \"arch/adrs\"\n",
        )
        .expect("write .adr.toml");

        let server = McpServer::new(dir.path().to_path_buf());

        // 1. initialize
        let init_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)
            .expect("initialize produces reply");
        let init_json: Value = serde_json::from_str(&init_reply).expect("valid json");
        assert_eq!(init_json["id"], 1);
        assert_eq!(init_json["result"]["serverInfo"]["name"], "adrkit");

        // 2. notifications/initialized produces no response
        assert!(server
            .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());

        // 3. ping
        let ping_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#)
            .expect("ping reply");
        let ping_json: Value = serde_json::from_str(&ping_reply).expect("valid json");
        assert_eq!(ping_json["result"], serde_json::json!({}));

        // 4. tools/list
        let list_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#)
            .expect("tools/list reply");
        let list_json: Value = serde_json::from_str(&list_reply).expect("valid json");
        let tools = list_json["result"]["tools"]
            .as_array()
            .expect("tools array");
        assert!(tools.iter().any(|t| t["name"] == "adr_capabilities"));
        assert!(tools.iter().any(|t| t["name"] == "adr_context_for_paths"));
        assert!(tools.iter().any(|t| t["name"] == "adr_audit"));

        // 5. tools/call adr_capabilities
        let call_reply = server
            .handle_line(
                r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"adr_capabilities","arguments":{}}}"#,
            )
            .expect("tools/call reply");
        let call_json: Value = serde_json::from_str(&call_reply).expect("valid json");
        assert_eq!(call_json["result"]["isError"], false);
        let text = call_json["result"]["content"][0]["text"]
            .as_str()
            .expect("text content");
        let report: Value = serde_json::from_str(text).expect("report json");
        assert_eq!(report["resolved_config"]["records_dir"], "arch/adrs");

        // 6. unknown method returns -32601
        let err_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":5,"method":"nope/method"}"#)
            .expect("error reply");
        let err_json: Value = serde_json::from_str(&err_reply).expect("valid json");
        assert_eq!(err_json["error"]["code"], -32601);
    }
}
