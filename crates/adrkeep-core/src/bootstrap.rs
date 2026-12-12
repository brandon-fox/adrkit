//! Agent and MCP workspace bootstrapper (`adr init --agents`, `adr init --mcp`).
//!
//! Creates and updates `.agents/skills/adr/SKILL.md`, a bounded `AGENTS.md`
//! governance block, and `.mcp.json` safely and idempotently without clobbering
//! user-authored instructions or unrelated MCP server entries.

use crate::lifecycle::LifecycleError;
use crate::parser::writer::atomic_write_str;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

const SKILL_REL_PATH: &str = ".agents/skills/adr/SKILL.md";
const AGENTS_START_MARKER: &str = "<!-- adrkeep:agents:start -->";
const AGENTS_END_MARKER: &str = "<!-- adrkeep:agents:end -->";

const SKILL_CONTENT: &str = r#"---
name: adr
description: Architecture Decision Record workflow using `adrkeep` offline CLI and stdio MCP.
---

# ADR Workflow (`adrkeep`)

1. Run `adrkeep capabilities --json` before changing architecture so commands, audit rules, and JSON contracts are known.
2. Inspect scoped architectural constraints via `adrkeep context <paths...> --json` or `adrkeep context --diff <base> --json` (or MCP tool `adr_context_for_paths`).
3. **Never** apply decisions listed under `do_not_follow` (`rejected`, `deprecated`, or `superseded`).
4. Never invoke interactive commands without `--non-interactive` or `--json` when running headlessly.
5. Before finishing architectural changes, run `adrkeep audit --pre-merge --format json`.
"#;

const MANAGED_AGENTS_BLOCK: &str = r#"<!-- adrkeep:agents:start -->
## Architecture Decision Records (`adrkeep`)

- Query scoped decisions before editing code: `adrkeep context <paths...> --json` or `adrkeep context --diff <base> --json`.
- Enforce **Invariant I6**: treat `do_not_follow` records (`superseded`, `rejected`, `deprecated`) as hard negative guardrails.
- Before opening or updating a pull request, validate governance with `adrkeep audit --pre-merge --format json`.
- Headless MCP integration is available offline over stdio via `adrkeep mcp` (configured in `.mcp.json`).
<!-- adrkeep:agents:end -->"#;

/// Summary of repository-relative files created or updated by [`bootstrap_agent_files`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootstrapReport {
    /// Repository-relative paths written during bootstrapping (omits unchanged files).
    pub affected_files: Vec<String>,
}

/// Idempotently creates or updates AI agent skill instructions, `AGENTS.md`, and `.mcp.json`.
///
/// Passing `agents = true` implies `mcp = true`. Unchanged files are skipped so
/// repeated runs report empty `affected_files`.
pub fn bootstrap_agent_files(
    repo_root: &Path,
    agents: bool,
    mcp: bool,
) -> Result<BootstrapReport, LifecycleError> {
    let mut affected = Vec::new();
    if agents {
        write_if_changed(repo_root, SKILL_REL_PATH, SKILL_CONTENT, &mut affected)?;
        upsert_agents_md(repo_root, &mut affected)?;
    }
    if agents || mcp {
        upsert_mcp_json(repo_root, &mut affected)?;
    }
    Ok(BootstrapReport {
        affected_files: affected,
    })
}

fn write_if_changed(
    repo_root: &Path,
    rel: &str,
    desired: &str,
    affected: &mut Vec<String>,
) -> Result<(), LifecycleError> {
    let target = repo_root.join(rel);
    // Avoid rewriting identical content so repeated `adr init --agents` stays a no-op.
    if let Ok(existing) = fs::read_to_string(&target) {
        if existing == desired {
            return Ok(());
        }
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|source| LifecycleError::Io {
            path: rel.to_string(),
            source,
        })?;
    }
    // Persist via atomic same-directory temp rename (temp + persist).
    atomic_write_str(&target, desired).map_err(|source| LifecycleError::Io {
        path: rel.to_string(),
        source,
    })?;
    affected.push(rel.to_string());
    Ok(())
}

fn upsert_agents_md(repo_root: &Path, affected: &mut Vec<String>) -> Result<(), LifecycleError> {
    let rel = "AGENTS.md";
    let path = repo_root.join(rel);
    let desired = if path.exists() {
        let existing = fs::read_to_string(&path).map_err(|source| LifecycleError::Io {
            path: rel.to_string(),
            source,
        })?;
        replace_or_append_agents_block(&existing)
    } else {
        format!("# Repository Agent Instructions\n\n{MANAGED_AGENTS_BLOCK}\n")
    };
    write_if_changed(repo_root, rel, &desired, affected)
}

fn replace_or_append_agents_block(existing: &str) -> String {
    // Replace only the HTML-comment-delimited span so custom team instructions stay intact.
    if let Some(start) = existing.find(AGENTS_START_MARKER) {
        if let Some(rel_end) = existing[start..].find(AGENTS_END_MARKER) {
            let end = start + rel_end + AGENTS_END_MARKER.len();
            let mut out = String::with_capacity(existing.len() + MANAGED_AGENTS_BLOCK.len());
            out.push_str(&existing[..start]);
            out.push_str(MANAGED_AGENTS_BLOCK);
            out.push_str(&existing[end..]);
            return out;
        }
    }
    let trimmed = existing.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() {
        format!("{MANAGED_AGENTS_BLOCK}\n")
    } else {
        format!("{trimmed}\n\n{MANAGED_AGENTS_BLOCK}\n")
    }
}

fn upsert_mcp_json(repo_root: &Path, affected: &mut Vec<String>) -> Result<(), LifecycleError> {
    let rel = ".mcp.json";
    let path = repo_root.join(rel);
    let existing_raw = if path.exists() {
        Some(
            fs::read_to_string(&path).map_err(|source| LifecycleError::Io {
                path: rel.to_string(),
                source,
            })?,
        )
    } else {
        None
    };

    let mut root: Value = match existing_raw.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            serde_json::from_str(raw).map_err(|err| LifecycleError::InvalidInput {
                message: format!("Existing .mcp.json is not valid JSON: {err}"),
                hint:
                    "Fix .mcp.json syntax before running `adrkeep init --mcp` or `adrkeep init --agents`."
                        .to_string(),
            })?
        }
        _ => Value::Object(Map::new()),
    };

    let root_obj = root
        .as_object_mut()
        .ok_or_else(|| LifecycleError::InvalidInput {
            message: "Existing .mcp.json root must be a JSON object.".to_string(),
            hint: "Replace .mcp.json root with `{}` or `{\"mcpServers\": {}}`.".to_string(),
        })?;

    // Merge under `mcpServers.adrkeep` while preserving unrelated top-level keys and servers.
    if !root_obj.contains_key("mcpServers") {
        root_obj.insert("mcpServers".to_string(), Value::Object(Map::new()));
    }
    let servers_obj = root_obj
        .get_mut("mcpServers")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| LifecycleError::InvalidInput {
            message: "Existing .mcp.json field `mcpServers` must be a JSON object.".to_string(),
            hint: "Update `mcpServers` in .mcp.json to an object before merging `adrkeep`."
                .to_string(),
        })?;

    let desired_entry = json!({
        "command": "adrkeep",
        "args": ["mcp"]
    });
    if servers_obj.get("adrkeep") == Some(&desired_entry) && existing_raw.is_some() {
        return Ok(());
    }
    servers_obj.insert("adrkeep".to_string(), desired_entry);

    let mut serialized =
        serde_json::to_string_pretty(&root).map_err(|err| LifecycleError::InvalidInput {
            message: format!("Failed to serialize .mcp.json: {err}"),
            hint: "Verify JSON fields in .mcp.json.".to_string(),
        })?;
    serialized.push('\n');
    write_if_changed(repo_root, rel, &serialized, affected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn bootstrap_creates_and_updates_idempotently_preserving_existing_entries() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(
            dir.path().join("AGENTS.md"),
            "# Team Rules\n\nFollow Rust style.\n",
        )
        .expect("write AGENTS");
        fs::write(
            dir.path().join(".mcp.json"),
            r#"{"mcpServers":{"other-server":{"command":"other","args":[]}},"custom":true}"#,
        )
        .expect("write mcp");

        let first = bootstrap_agent_files(dir.path(), true, false).expect("first bootstrap");
        assert_eq!(
            first.affected_files,
            vec![".agents/skills/adr/SKILL.md", "AGENTS.md", ".mcp.json"]
        );

        let agents_md = fs::read_to_string(dir.path().join("AGENTS.md")).expect("read AGENTS");
        assert!(agents_md.contains("# Team Rules"));
        assert_eq!(agents_md.matches(AGENTS_START_MARKER).count(), 1);

        let mcp_val: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join(".mcp.json")).unwrap())
                .expect("parse mcp");
        assert_eq!(mcp_val["custom"], json!(true));
        assert_eq!(
            mcp_val["mcpServers"]["other-server"]["command"],
            json!("other")
        );
        assert_eq!(
            mcp_val["mcpServers"]["adrkeep"]["command"],
            json!("adrkeep")
        );
        assert_eq!(mcp_val["mcpServers"]["adrkeep"]["args"], json!(["mcp"]));

        // Second run is a clean no-op
        let second = bootstrap_agent_files(dir.path(), true, false).expect("second bootstrap");
        assert!(second.affected_files.is_empty());
    }

    #[test]
    fn bootstrap_mcp_only_does_not_create_agents_files() {
        let dir = TempDir::new().expect("tempdir");
        let report = bootstrap_agent_files(dir.path(), false, true).expect("mcp only");
        assert_eq!(report.affected_files, vec![".mcp.json"]);
        assert!(!dir.path().join("AGENTS.md").exists());
        assert!(!dir.path().join(SKILL_REL_PATH).exists());
    }

    #[test]
    fn bootstrap_rejects_malformed_mcp_json() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(dir.path().join(".mcp.json"), "{ invalid json").expect("write bad json");
        let err = bootstrap_agent_files(dir.path(), false, true).unwrap_err();
        assert!(err.to_string().contains("not valid JSON"));
    }
}
