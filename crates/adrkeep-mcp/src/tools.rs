//! MCP `tools/list` schema manifest and `tools/call` handlers for all 12 `adrkeep` tools.
//!
//! Missing required tool arguments return JSON-RPC `-32602`, whereas domain or I/O errors
//! (invalid transitions, DAG cycles, parse failures) return recoverable `isError: true` text.

use adrkeep_core::audit::{run_audit, AuditOptions};
use adrkeep_core::context::{resolve_context, search_adrs, ContextQuery, DEFAULT_TOKEN_BUDGET};
use adrkeep_core::lifecycle::{
    deprecate_adr, propose_adr, supersede_adr, transition_proposed, DraftInput,
};
use adrkeep_core::models::{
    builtin_command_catalog, builtin_rule_catalog, AdrStatus, AuditMode, CapabilitiesReport,
    InvocationPersona,
};
use adrkeep_core::parser::{discover_adr_files, parse_adr_file, resolve_adr_target};
use adrkeep_core::templates::list_archetypes;
use serde_json::{json, Value};

use crate::{opt_str_arg, rpc_err, string_list_arg, tool_json, tool_text, McpServer, RpcResponse};

/// Routes an MCP `tools/call` invocation to its `adrkeep-core` handler.
pub(crate) fn handle_tool_call(server: &McpServer, id: Value, params: &Value) -> RpcResponse {
    let Some(tool_name) = params.get("name").and_then(Value::as_str) else {
        return rpc_err(id, -32602, "Missing required parameter 'name'");
    };
    let arguments = params.get("arguments").unwrap_or(&Value::Null);

    match tool_name {
        "adr_capabilities" => call_capabilities(server, id),
        "adr_get" => call_adr_get(server, id, arguments),
        "adr_list" => call_adr_list(server, id, arguments),
        "adr_list_templates" => call_adr_list_templates(server, id),
        "adr_propose" => call_adr_propose(server, id, arguments),
        "adr_accept" => call_adr_transition(server, id, arguments, AdrStatus::Accepted),
        "adr_reject" => call_adr_transition(server, id, arguments, AdrStatus::Rejected),
        "adr_deprecate" => call_adr_deprecate(server, id, arguments),
        "adr_supersede" => call_adr_supersede(server, id, arguments),
        "adr_audit" => call_adr_audit(server, id, arguments),
        "adr_context_for_paths" => call_adr_context_for_paths(server, id, arguments),
        "adr_search" => call_adr_search(server, id, arguments),
        unknown => rpc_err(id, -32602, format!("Unknown tool: {unknown}")),
    }
}

/// Returns `CapabilitiesReport` describing live commands, `ADR001`–`ADR011`, and resolved config.
fn call_capabilities(server: &McpServer, id: Value) -> RpcResponse {
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    let report = CapabilitiesReport {
        binary_name: "adrkeep".to_string(),
        invoked_as: InvocationPersona::Adrkeep,
        version: env!("CARGO_PKG_VERSION").to_string(),
        non_interactive: true,
        supported_personas: vec![
            InvocationPersona::Adrkeep,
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

fn call_adr_get(server: &McpServer, id: Value, arguments: &Value) -> RpcResponse {
    let Some(target) = opt_str_arg(arguments, "id_or_path") else {
        return rpc_err(id, -32602, "Missing required argument 'id_or_path'");
    };
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    let records_dir = server.repo_root.join(&cfg.records_dir);
    let path = match resolve_adr_target(&server.repo_root, &records_dir, target) {
        Ok(p) => p,
        Err(err) => return tool_text(id, err.to_string(), true),
    };
    match parse_adr_file(&server.repo_root, &path) {
        Ok(record) => tool_json(id, &record),
        Err(err) => tool_text(id, err.to_string(), true),
    }
}

fn call_adr_list(server: &McpServer, id: Value, arguments: &Value) -> RpcResponse {
    let status_filter = match parse_status_filter(arguments) {
        Ok(f) => f,
        Err(msg) => return tool_text(id, msg, true),
    };
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    let records_dir = server.repo_root.join(&cfg.records_dir);
    let paths = match discover_adr_files(&records_dir) {
        Ok(p) => p,
        Err(err) => return tool_text(id, format!("Failed to scan records dir: {err}"), true),
    };
    let mut records = Vec::new();
    for path in paths {
        match parse_adr_file(&server.repo_root, &path) {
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

fn call_adr_list_templates(server: &McpServer, id: Value) -> RpcResponse {
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    let items = list_archetypes(&server.repo_root, &cfg);
    tool_json(id, &items)
}

fn call_adr_propose(server: &McpServer, id: Value, arguments: &Value) -> RpcResponse {
    let Some(title) = opt_str_arg(arguments, "title") else {
        return rpc_err(id, -32602, "Missing required argument 'title'");
    };
    let cfg = match server.load_config() {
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
    match propose_adr(&server.repo_root, &cfg, title, &draft, None) {
        Ok(rep) => tool_json(id, &rep),
        Err(err) => tool_text(id, err.to_string(), true),
    }
}

fn call_adr_transition(
    server: &McpServer,
    id: Value,
    arguments: &Value,
    status: AdrStatus,
) -> RpcResponse {
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    let target = opt_str_arg(arguments, "id_or_path");
    match transition_proposed(&server.repo_root, &cfg, target, status) {
        Ok(rep) => tool_json(id, &rep),
        Err(err) => tool_text(id, err.to_string(), true),
    }
}

fn call_adr_deprecate(server: &McpServer, id: Value, arguments: &Value) -> RpcResponse {
    let Some(target) = opt_str_arg(arguments, "id_or_path") else {
        return rpc_err(id, -32602, "Missing required argument 'id_or_path'");
    };
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    let reason = opt_str_arg(arguments, "reason");
    match deprecate_adr(&server.repo_root, &cfg, target, reason) {
        Ok(rep) => tool_json(id, &rep),
        Err(err) => tool_text(id, err.to_string(), true),
    }
}

fn call_adr_supersede(server: &McpServer, id: Value, arguments: &Value) -> RpcResponse {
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
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    match supersede_adr(&server.repo_root, &cfg, old_id, new_id, accept) {
        Ok(rep) => tool_json(id, &rep),
        Err(err) => tool_text(id, err.to_string(), true),
    }
}

fn call_adr_audit(server: &McpServer, id: Value, arguments: &Value) -> RpcResponse {
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    let bool_flag = |k: &str| arguments.get(k).and_then(Value::as_bool).unwrap_or(false);
    let mode = if bool_flag("pre_merge") {
        AuditMode::PreMerge
    } else if bool_flag("compat_pyadr") {
        AuditMode::CompatPyadr
    } else {
        AuditMode::Full
    };
    match run_audit(
        &server.repo_root,
        &cfg,
        &AuditOptions {
            mode,
            fix: bool_flag("fix"),
            today: None,
        },
    ) {
        Ok(rep) => tool_json(id, &rep),
        Err(err) => tool_text(id, err.to_string(), true),
    }
}

/// Resolves token-budgeted active ADRs and `do_not_follow` guardrails (`adr context`).
fn call_adr_context_for_paths(server: &McpServer, id: Value, arguments: &Value) -> RpcResponse {
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    let token_budget = match arguments.get("token_budget").filter(|v| !v.is_null()) {
        Some(v) => match v.as_u64() {
            Some(n) => n as usize,
            None => {
                return tool_text(
                    id,
                    "Argument 'token_budget' must be an integer >= 100",
                    true,
                )
            }
        },
        None => DEFAULT_TOKEN_BUDGET,
    };
    let query = ContextQuery {
        paths: string_list_arg(arguments, "paths"),
        diff_base: opt_str_arg(arguments, "diff_base").map(ToString::to_string),
        token_budget,
    };
    match resolve_context(&server.repo_root, &cfg, &query) {
        Ok(bundle) => tool_json(id, &bundle),
        Err(err) => tool_text(id, err.to_string(), true),
    }
}

/// Searches ADR records offline across IDs, titles, tags, `affects:` globs, and prose.
fn call_adr_search(server: &McpServer, id: Value, arguments: &Value) -> RpcResponse {
    let Some(query) = opt_str_arg(arguments, "query") else {
        return rpc_err(id, -32602, "Missing required argument 'query'");
    };
    let status_filter = match parse_status_filter(arguments) {
        Ok(f) => f,
        Err(msg) => return tool_text(id, msg, true),
    };
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return tool_text(id, msg, true),
    };
    match search_adrs(&server.repo_root, &cfg, query, status_filter) {
        Ok(hits) => tool_json(id, &hits),
        Err(err) => tool_text(id, err.to_string(), true),
    }
}

fn parse_status_filter(arguments: &Value) -> Result<Option<AdrStatus>, String> {
    match opt_str_arg(arguments, "status") {
        Some(raw) => AdrStatus::parse_token(raw)
            .map(Some)
            .ok_or_else(|| format!("Invalid ADR status filter '{raw}'")),
        None => Ok(None),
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

/// Returns the JSON Schema manifest for all 12 built-in MCP tools (`tools/list`).
pub(crate) fn tools_manifest() -> Value {
    let string_arr = json!({ "type": "array", "items": { "type": "string" } });
    let status_enum = json!({
        "type": "string",
        "enum": ["proposed", "accepted", "rejected", "deprecated", "superseded"]
    });
    json!({
        "tools": [
            tool_entry(
                "adr_capabilities",
                "Discover active adrkeep commands, audit rules, and resolved repo config.",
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
                json!({ "status": status_enum.clone() }),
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
                "Return token-budgeted accepted ADRs and do_not_follow guardrails for file paths or git diff base.",
                &[],
                json!({
                    "paths": string_arr,
                    "diff_base": { "type": ["string", "null"] },
                    "token_budget": { "type": ["integer", "null"], "minimum": 100 }
                }),
            ),
            tool_entry(
                "adr_search",
                "Search ADR titles, tags, owners, affected globs, and Markdown bodies offline.",
                &["query"],
                json!({
                    "query": { "type": "string" },
                    "status": status_enum
                }),
            ),
        ]
    })
}
