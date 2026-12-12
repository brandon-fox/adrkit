#![forbid(unsafe_code)]

//! Offline newline-delimited JSON-RPC 2.0 stdio MCP server (`adr mcp`).
//!
//! `adrkeep-mcp` exposes `adrkeep-core` to AI coding assistants with **zero async
//! runtimes, HTTP servers, or outbound network access** (`ADR-0003`):
//!
//! - **12 Tools (`tools.rs`):** `adr_capabilities`, `adr_get`, `adr_list`,
//!   `adr_list_templates`, `adr_propose`, `adr_accept`, `adr_reject`,
//!   `adr_deprecate`, `adr_supersede`, `adr_audit`, `adr_context_for_paths`, and
//!   `adr_search`.
//! - **Resources & Templates (`resources_prompts.rs`):** Static `adr://index`
//!   plus URI templates `adr://record/{id}` and `adr://schema/{archetype}`.
//! - **Prompts (`resources_prompts.rs`):** `check_architectural_compliance` and
//!   `draft_adr_for_diff`.
//!
//! Malformed requests and unknown methods return JSON-RPC errors (`-32700`,
//! `-32601`, `-32602`, `-32002`), whereas recoverable domain failures inside
//! `tools/call` return `isError: true` content so agent sessions can self-correct.

mod resources_prompts;
mod tools;

use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use adrkeep_core::config::ResolvedConfig;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;

/// Fatal I/O errors encountered by the stdio transport loop [`run_stdio`].
#[derive(Debug, Error)]
pub enum McpError {
    /// Failure reading from stdin or flushing serialized JSON-RPC responses to stdout.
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
pub(crate) struct RpcResponse {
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

/// Constructs a successful JSON-RPC 2.0 response envelope.
pub(crate) fn rpc_ok(id: Value, result: Value) -> RpcResponse {
    RpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(result),
        error: None,
    }
}

/// Constructs a protocol-level JSON-RPC 2.0 error response (`-32700`, `-32601`, `-32602`, etc.).
pub(crate) fn rpc_err(id: Value, code: i32, message: impl Into<String>) -> RpcResponse {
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

/// Wraps plain text into an MCP `tools/call` content result (`isError: true` for domain errors).
pub(crate) fn tool_text(id: Value, text: impl Into<String>, is_error: bool) -> RpcResponse {
    rpc_ok(
        id,
        json!({
            "content": [{ "type": "text", "text": text.into() }],
            "isError": is_error
        }),
    )
}

/// Pretty-prints `value` into an MCP text tool result so coding agents inspect JSON cleanly.
pub(crate) fn tool_json<T: Serialize>(id: Value, value: &T) -> RpcResponse {
    match serde_json::to_string_pretty(value) {
        Ok(payload) => tool_text(id, payload, false),
        Err(err) => tool_text(id, format!("Serialization failed: {err}"), true),
    }
}

pub(crate) fn opt_str_arg<'a>(arguments: &'a Value, key: &str) -> Option<&'a str> {
    arguments.get(key).and_then(Value::as_str)
}

pub(crate) fn string_list_arg(arguments: &Value, key: &str) -> Vec<String> {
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

/// Stateful-per-repo JSON-RPC 2.0 MCP server dispatching tools, resources, and prompts.
pub struct McpServer {
    pub(crate) repo_root: PathBuf,
}

impl McpServer {
    /// Creates an MCP server bound to `repo_root`.
    ///
    /// Configuration (`.adr.toml`, `.adr`, environment overrides) is reloaded per request
    /// so edits made during a live agent session take effect immediately.
    pub fn new(repo_root: PathBuf) -> Self {
        Self { repo_root }
    }

    /// Processes a single JSON-RPC 2.0 request line, returning `None` for blank lines or notifications.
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
                    "capabilities": {
                        "tools": {},
                        "resources": {},
                        "prompts": {}
                    },
                    "serverInfo": {
                        "name": "adrkeep",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            ),
            "ping" | "notifications/initialized" => rpc_ok(id, json!({})),
            "tools/list" => rpc_ok(id, tools::tools_manifest()),
            "tools/call" => tools::handle_tool_call(self, id, &req.params),
            "resources/list" => rpc_ok(id, resources_prompts::resources_list_manifest()),
            "resources/templates/list" => {
                rpc_ok(id, resources_prompts::resources_templates_manifest())
            }
            "resources/read" => resources_prompts::handle_resources_read(self, id, &req.params),
            "prompts/list" => rpc_ok(id, resources_prompts::prompts_manifest()),
            "prompts/get" => resources_prompts::handle_prompts_get(self, id, &req.params),
            other => rpc_err(id, -32601, format!("Method not found: {other}")),
        };

        serde_json::to_string(&resp).ok()
    }

    pub(crate) fn load_config(&self) -> Result<ResolvedConfig, String> {
        let env_map: BTreeMap<String, String> = std::env::vars().collect();
        ResolvedConfig::load(&self.repo_root, &env_map)
            .map_err(|err| format!("Configuration resolution failed: {err}"))
    }
}

/// Runs the blocking line-delimited JSON-RPC 2.0 MCP loop on `stdin`/`stdout`.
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
    use adrkeep_core::config::ResolvedConfig;
    use adrkeep_core::lifecycle::{init_repo, propose_adr, transition_proposed, DraftInput};
    use adrkeep_core::models::{AdrStatus, FormatVersion};
    use serde_json::{json, Value};
    use std::collections::BTreeMap;
    use tempfile::TempDir;

    fn send_rpc(server: &McpServer, id: u64, method: &str, params: Value) -> Value {
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let reply = server
            .handle_line(&req.to_string())
            .expect("RPC request produces reply");
        serde_json::from_str(&reply).expect("valid JSON-RPC reply")
    }

    fn call_tool(server: &McpServer, id: u64, name: &str, args: Value) -> Value {
        send_rpc(
            server,
            id,
            "tools/call",
            json!({ "name": name, "arguments": args }),
        )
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
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        init_repo(dir.path(), &cfg, FormatVersion::V2Frontmatter, false).expect("init");
        propose_adr(dir.path(), &cfg, "Use Rust", &DraftInput::default(), None).expect("p1");
        transition_proposed(dir.path(), &cfg, None, AdrStatus::Accepted).expect("accept 1");
        propose_adr(dir.path(), &cfg, "Draft Mcp", &DraftInput::default(), None).expect("p2");

        let server = McpServer::new(dir.path().to_path_buf());
        let init = send_rpc(
            &server,
            1,
            "initialize",
            json!({ "protocolVersion": "2024-11-05" }),
        );
        assert_eq!(init["result"]["serverInfo"]["name"], "adrkeep");
        assert!(init["result"]["capabilities"]["tools"].is_object());
        assert!(init["result"]["capabilities"]["resources"].is_object());
        assert!(init["result"]["capabilities"]["prompts"].is_object());

        assert!(server
            .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .is_none());

        let list = send_rpc(&server, 2, "tools/list", json!({}));
        let tools = list["result"]["tools"].as_array().expect("tools array");
        assert_eq!(tools.len(), 12);
        for required in [
            "adr_capabilities",
            "adr_get",
            "adr_list",
            "adr_list_templates",
            "adr_propose",
            "adr_accept",
            "adr_reject",
            "adr_deprecate",
            "adr_supersede",
            "adr_audit",
            "adr_context_for_paths",
            "adr_search",
        ] {
            assert!(
                tools.iter().any(|t| t["name"] == required),
                "missing tool {required}"
            );
        }

        let cap = call_tool(&server, 3, "adr_capabilities", json!({}));
        assert_eq!(cap["result"]["isError"], false);

        let templates =
            parse_tool_payload(&call_tool(&server, 10, "adr_list_templates", json!({})));
        assert_eq!(templates.as_array().unwrap().len(), 6);

        let rec = parse_tool_payload(&call_tool(
            &server,
            4,
            "adr_get",
            json!({"id_or_path": "1"}),
        ));
        assert_eq!(rec["title"], "Use Rust");

        let items = parse_tool_payload(&call_tool(
            &server,
            5,
            "adr_list",
            json!({"status": "proposed"}),
        ));
        assert_eq!(items.as_array().unwrap().len(), 1);

        let accepted = parse_tool_payload(&call_tool(
            &server,
            6,
            "adr_accept",
            json!({"id_or_path": "XXXX-draft-mcp"}),
        ));
        assert_eq!(accepted["primary_record"]["numeric_id"], "0002");

        let proposed = parse_tool_payload(&call_tool(
            &server,
            7,
            "adr_propose",
            json!({"title": "Use SQLite Storage"}),
        ));
        assert_eq!(proposed["primary_record"]["is_draft_xxxx"], true);

        let superseded = parse_tool_payload(&call_tool(
            &server,
            8,
            "adr_supersede",
            json!({"old_id": "0002", "new_id": "XXXX-use-sqlite-storage", "accept": true}),
        ));
        assert_eq!(
            superseded["primary_record"]["frontmatter"]["status"],
            "superseded"
        );
        assert_eq!(superseded["secondary_record"]["numeric_id"], "0003");

        let audited = parse_tool_payload(&call_tool(&server, 11, "adr_audit", json!({})));
        assert!(audited["checked_records"].as_u64().unwrap() >= 3);

        let err_reply = server
            .handle_line(r#"{"jsonrpc":"2.0","id":9,"method":"nope/method"}"#)
            .expect("error reply");
        assert_eq!(
            serde_json::from_str::<Value>(&err_reply).unwrap()["error"]["code"],
            -32601
        );

        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"dummy\"\n",
        )
        .expect("write dummy Cargo.toml");
        for bad_target in ["/etc/hostname", "../../Cargo.toml", "Cargo.toml"] {
            let trav = call_tool(
                &server,
                10,
                "adr_get",
                serde_json::json!({"id_or_path": bad_target}),
            );
            assert_eq!(trav["result"]["isError"], true);
            let text = trav["result"]["content"][0]["text"]
                .as_str()
                .expect("error payload string");
            assert!(
                text.contains("outside configured ADR directory")
                    || text.contains("PATH_TRAVERSAL"),
                "unexpected error text for '{bad_target}': {text}"
            );
        }
    }

    #[test]
    fn mcp_context_search_resources_and_prompts_work_end_to_end() {
        let dir = TempDir::new().expect("tempdir");
        let cfg = ResolvedConfig::load(dir.path(), &BTreeMap::new()).expect("cfg");
        init_repo(dir.path(), &cfg, FormatVersion::V2Frontmatter, false).expect("init");
        propose_adr(
            dir.path(),
            &cfg,
            "Idempotent Payment Keys",
            &DraftInput {
                affects: vec!["src/payments/**".to_string()],
                ..DraftInput::default()
            },
            None,
        )
        .expect("p1");
        transition_proposed(dir.path(), &cfg, None, AdrStatus::Accepted).expect("accept 1");

        propose_adr(
            dir.path(),
            &cfg,
            "Shared Mutex Locks",
            &DraftInput {
                affects: vec!["src/payments/**".to_string()],
                ..DraftInput::default()
            },
            None,
        )
        .expect("p2");
        transition_proposed(dir.path(), &cfg, None, AdrStatus::Rejected).expect("reject 2");

        let server = McpServer::new(dir.path().to_path_buf());

        let bundle = parse_tool_payload(&call_tool(
            &server,
            1,
            "adr_context_for_paths",
            json!({ "paths": ["src/payments/retry.rs"], "token_budget": 800 }),
        ));
        assert_eq!(bundle["active_decisions"].as_array().unwrap().len(), 1);
        assert_eq!(bundle["active_decisions"][0]["id"], "0001");
        assert_eq!(bundle["do_not_follow"].as_array().unwrap().len(), 1);
        assert_eq!(bundle["do_not_follow"][0]["id"], "0002");

        let search_hits = parse_tool_payload(&call_tool(
            &server,
            2,
            "adr_search",
            json!({ "query": "Idempotent" }),
        ));
        assert_eq!(search_hits.as_array().unwrap().len(), 1);
        assert_eq!(search_hits[0]["id"], "0001");

        let res_list = send_rpc(&server, 3, "resources/list", json!({}));
        assert_eq!(res_list["result"]["resources"][0]["uri"], "adr://index");

        let tmpl_list = send_rpc(&server, 4, "resources/templates/list", json!({}));
        let templates = tmpl_list["result"]["resourceTemplates"].as_array().unwrap();
        assert_eq!(templates.len(), 2);

        let idx_res = send_rpc(
            &server,
            5,
            "resources/read",
            json!({ "uri": "adr://index" }),
        );
        assert!(idx_res["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Idempotent Payment Keys"));

        let rec_res = send_rpc(
            &server,
            6,
            "resources/read",
            json!({ "uri": "adr://record/0001" }),
        );
        assert!(rec_res["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("# Idempotent Payment Keys"));

        let schema_res = send_rpc(
            &server,
            7,
            "resources/read",
            json!({ "uri": "adr://schema/security-waiver" }),
        );
        assert!(schema_res["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("required_sections"));

        let prompts_list = send_rpc(&server, 8, "prompts/list", json!({}));
        assert_eq!(
            prompts_list["result"]["prompts"].as_array().unwrap().len(),
            2
        );

        let compliance_prompt = send_rpc(
            &server,
            9,
            "prompts/get",
            json!({
                "name": "check_architectural_compliance",
                "arguments": { "paths": "src/payments/retry.rs" }
            }),
        );
        let msg_text = compliance_prompt["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap();
        assert!(msg_text.contains("0001"));
        assert!(msg_text.contains("0002"));

        let draft_prompt = send_rpc(
            &server,
            10,
            "prompts/get",
            json!({
                "name": "draft_adr_for_diff",
                "arguments": { "title": "Use Redis Streams" }
            }),
        );
        assert!(draft_prompt["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("Use Redis Streams"));
        let bad_rec = send_rpc(
            &server,
            11,
            "resources/read",
            json!({ "uri": "adr://record/../../Cargo.toml" }),
        );
        assert_eq!(bad_rec["error"]["code"], -32002);
    }
}
