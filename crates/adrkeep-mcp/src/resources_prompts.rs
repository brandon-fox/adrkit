//! MCP `resources/*` and `prompts/*` handlers (`adr://index`, `adr://record/{id}`, `adr://schema/{archetype}`).
//!
//! Serves read-only ADR index previews, raw ADR files, resolved archetype schemas, and
//! pre-built compliance / drafting prompts backed by `adrkeep_core`.

use std::fmt::Write as _;
use std::fs;

use adrkeep_core::context::{resolve_context, ContextQuery, DEFAULT_TOKEN_BUDGET};
use adrkeep_core::git::GitClient;
use adrkeep_core::lifecycle::render_index_preview;
use adrkeep_core::parser::resolve_adr_target;
use adrkeep_core::templates::{list_archetypes, resolve_archetype};
use serde_json::{json, Value};

use crate::{opt_str_arg, rpc_err, rpc_ok, McpServer, RpcResponse};

/// Static MCP resource catalog (`adr://index`).
pub(crate) fn resources_list_manifest() -> Value {
    json!({
        "resources": [
            {
                "uri": "adr://index",
                "name": "ADR Index",
                "description": "Generated Markdown index of all Architecture Decision Records in this repository.",
                "mimeType": "text/markdown"
            }
        ]
    })
}

/// Parameterized MCP URI templates (`adr://record/{id}`, `adr://schema/{archetype}`).
pub(crate) fn resources_templates_manifest() -> Value {
    json!({
        "resourceTemplates": [
            {
                "uriTemplate": "adr://record/{id}",
                "name": "ADR Markdown Record",
                "description": "Raw Markdown contents of an ADR resolved by numeric ID, slug, or path.",
                "mimeType": "text/markdown"
            },
            {
                "uriTemplate": "adr://schema/{archetype}",
                "name": "Archetype Schema",
                "description": "Resolved archetype schema.yaml rules (repo-local -> org pack -> built-in).",
                "mimeType": "application/json"
            }
        ]
    })
}

/// Resolves an `adr://` resource URI into Markdown or JSON text (`-32002` if missing).
pub(crate) fn handle_resources_read(server: &McpServer, id: Value, params: &Value) -> RpcResponse {
    let Some(uri) = params.get("uri").and_then(Value::as_str) else {
        return rpc_err(id, -32602, "Missing required parameter 'uri'");
    };
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return rpc_err(id, -32603, msg),
    };

    if uri == "adr://index" {
        return match render_index_preview(&server.repo_root, &cfg, true) {
            Ok(markdown) => resource_text(id, uri, "text/markdown", markdown),
            Err(err) => rpc_err(id, -32603, err.to_string()),
        };
    }

    if let Some(record_id) = uri.strip_prefix("adr://record/") {
        if record_id.trim().is_empty() {
            return rpc_err(
                id,
                -32602,
                "Resource URI 'adr://record/' requires a record id.",
            );
        }
        let records_dir = server.repo_root.join(&cfg.records_dir);
        let path = match resolve_adr_target(&server.repo_root, &records_dir, record_id) {
            Ok(p) => p,
            Err(err) => return rpc_err(id, -32002, err.to_string()),
        };
        return match fs::read_to_string(&path) {
            Ok(raw) => resource_text(id, uri, "text/markdown", raw),
            Err(err) => rpc_err(id, -32603, format!("Failed to read record: {err}")),
        };
    }

    if let Some(archetype) = uri.strip_prefix("adr://schema/") {
        if archetype.trim().is_empty() {
            return rpc_err(
                id,
                -32602,
                "Resource URI 'adr://schema/' requires an archetype name.",
            );
        }
        let resolved = match resolve_archetype(&server.repo_root, &cfg, archetype) {
            Ok(r) => r,
            Err(err) => return rpc_err(id, -32002, err.to_string()),
        };
        return match serde_json::to_string_pretty(&resolved.schema) {
            Ok(json_text) => resource_text(id, uri, "application/json", json_text),
            Err(err) => rpc_err(id, -32603, format!("Failed to serialize schema: {err}")),
        };
    }

    rpc_err(id, -32002, format!("Unknown resource URI: {uri}"))
}

fn resource_text(id: Value, uri: &str, mime_type: &str, text: String) -> RpcResponse {
    rpc_ok(
        id,
        json!({
            "contents": [{
                "uri": uri,
                "mimeType": mime_type,
                "text": text
            }]
        }),
    )
}

/// Advertises built-in MCP prompts (`prompts/list`).
pub(crate) fn prompts_manifest() -> Value {
    json!({
        "prompts": [
            {
                "name": "check_architectural_compliance",
                "description": "Review code changes against scoped active ADRs and do_not_follow negative guardrails.",
                "arguments": [
                    {
                        "name": "paths",
                        "description": "Comma- or space-separated repository file paths to scope ADRs.",
                        "required": false
                    },
                    {
                        "name": "diff_base",
                        "description": "Optional git base branch/revision to collect changed paths.",
                        "required": false
                    }
                ]
            },
            {
                "name": "draft_adr_for_diff",
                "description": "Draft a structured ADR proposal summarizing an architectural diff.",
                "arguments": [
                    {
                        "name": "diff_base",
                        "description": "Optional git base ref (defaults to configured base_branch or 'main').",
                        "required": false
                    },
                    {
                        "name": "title",
                        "description": "Optional proposed ADR title.",
                        "required": false
                    }
                ]
            }
        ]
    })
}

/// Renders the requested MCP prompt populated with live repository ADRs and git diff state (`prompts/get`).
pub(crate) fn handle_prompts_get(server: &McpServer, id: Value, params: &Value) -> RpcResponse {
    let Some(name) = params.get("name").and_then(Value::as_str) else {
        return rpc_err(id, -32602, "Missing required parameter 'name'");
    };
    let arguments = params.get("arguments").unwrap_or(&Value::Null);
    let cfg = match server.load_config() {
        Ok(c) => c,
        Err(msg) => return rpc_err(id, -32603, msg),
    };

    match name {
        "check_architectural_compliance" => prompt_check_compliance(server, &cfg, id, arguments),
        "draft_adr_for_diff" => prompt_draft_adr(server, &cfg, id, arguments),
        other => rpc_err(id, -32602, format!("Unknown prompt: {other}")),
    }
}

fn parse_paths_arg(arguments: &Value) -> Vec<String> {
    if let Some(arr) = arguments.get("paths").and_then(Value::as_array) {
        return arr
            .iter()
            .filter_map(Value::as_str)
            .map(ToString::to_string)
            .collect();
    }
    match opt_str_arg(arguments, "paths") {
        Some(raw) => raw
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect(),
        None => Vec::new(),
    }
}

/// Builds a compliance review prompt embedding active ADRs and `do_not_follow` guardrails.
fn prompt_check_compliance(
    server: &McpServer,
    cfg: &adrkeep_core::config::ResolvedConfig,
    id: Value,
    arguments: &Value,
) -> RpcResponse {
    let paths = parse_paths_arg(arguments);
    let diff_base = opt_str_arg(arguments, "diff_base").map(ToString::to_string);
    let bundle = match resolve_context(
        &server.repo_root,
        cfg,
        &ContextQuery {
            paths,
            diff_base,
            token_budget: DEFAULT_TOKEN_BUDGET,
        },
    ) {
        Ok(b) => b,
        Err(err) => return rpc_err(id, -32602, err.to_string()),
    };

    let mut text = String::from(
        "Check architectural compliance against scoped ADRs and Enforce Invariant I6.\n\n",
    );
    if !bundle.queried_paths.is_empty() {
        let _ = writeln!(text, "Queried paths: {}", bundle.queried_paths.join(", "));
    }
    let _ = writeln!(
        text,
        "Active accepted decisions ({}):",
        bundle.active_decisions.len()
    );
    for d in &bundle.active_decisions {
        let _ = writeln!(text, "- {} ({}) — {}", d.id, d.title, d.decision_summary);
    }
    if !bundle.do_not_follow.is_empty() {
        let _ = writeln!(
            text,
            "\nDo-not-follow guardrails ({}):",
            bundle.do_not_follow.len()
        );
        for n in &bundle.do_not_follow {
            let _ = writeln!(text, "- {} [{}]: {}", n.id, n.status.as_str(), n.notice);
        }
    }

    rpc_ok(
        id,
        json!({
            "description": "Scoped ADR architectural compliance review prompt",
            "messages": [{
                "role": "user",
                "content": {
                    "type": "text",
                    "text": text
                }
            }]
        }),
    )
}

/// Builds an ADR drafting prompt populated with changed git paths and available archetypes.
fn prompt_draft_adr(
    server: &McpServer,
    cfg: &adrkeep_core::config::ResolvedConfig,
    id: Value,
    arguments: &Value,
) -> RpcResponse {
    let diff_base = opt_str_arg(arguments, "diff_base")
        .map_or_else(|| cfg.base_branch.clone(), ToString::to_string);
    let title = opt_str_arg(arguments, "title").unwrap_or("<Architectural Decision Title>");

    let changed_paths = GitClient::new(&server.repo_root)
        .diff_changed_paths(&diff_base)
        .unwrap_or_default();

    let archetypes: Vec<String> = list_archetypes(&server.repo_root, cfg)
        .into_iter()
        .map(|a| a.name)
        .collect();

    let mut text =
        format!("Draft an ADR proposal titled \"{title}\" using MCP tool `adr_propose`.\n\n");
    if !changed_paths.is_empty() {
        let _ = writeln!(text, "Changed paths to consider for `affects`:");
        for path in &changed_paths {
            let _ = writeln!(text, "- {path}");
        }
    } else {
        let _ = writeln!(text, "Requested diff base: {diff_base}");
    }
    let _ = writeln!(text, "\nAvailable archetypes: {}", archetypes.join(", "));
    text.push_str(
        "Avoid patterns already marked rejected/deprecated/superseded (`adr_context_for_paths`).\n",
    );

    rpc_ok(
        id,
        json!({
            "description": "Draft a new ADR proposal grounded in diff paths and repository archetypes",
            "messages": [{
                "role": "user",
                "content": {
                    "type": "text",
                    "text": text
                }
            }]
        }),
    )
}
