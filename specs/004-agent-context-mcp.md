# Spec 004: Agent Context, Built-in Stdio MCP, Agent Bootstrap, and Dry-Run Migration (M4)

## Status
Accepted (M4 implementation specification)

## Scope
Completes the agent-native surface of `adrkit` with zero outbound network access and zero runtime Python dependencies:

1. **Scoped Context Engine (`adr context`)**
   - Accepts positional `<paths...>` and/or `--diff <base>` (which resolves changed paths via `git diff --name-only <base>...HEAD` plus working-tree/untracked changes via `GitClient::diff_changed_paths`).
   - Accepts `--token-budget <N>` (default `2000`, enforced minimum `100`).
   - Matches candidate ADRs by:
     1. Glob/path matching against `affects:` frontmatter globs for each queried path;
     2. Explicit `ADR-NNNN` source-code citations found in readable queried repository files;
     3. Repository-wide accepted ADR fallback when no path or diff argument is provided or no scoped ADR matches directly.
   - **Invariant I6 (Guardrail Safety):**
     - Only records with `status: accepted` may appear in `active_decisions`.
     - Scoped or cited records with `status` in `["rejected", "deprecated", "superseded"]` MUST appear in `do_not_follow` (including `superseded_by` when present and an actionable notice).
     - When a scoped `superseded` record chains to an `accepted` replacement via `superseded_by`, the replacement is surfaced in `active_decisions` while the obsolete record remains in `do_not_follow`.
   - **Token Budgeting:**
     - Deterministic estimation accumulates JSON-equivalent character counts (`chars.div_ceil(4)`) across header metadata, `do_not_follow` notices, and ranked `active_decisions`.
     - Sets `truncated = true` whenever matched entries or sections are omitted or trimmed to honor `token_budget`.
   - Outputs human-readable Markdown by default, or `ContextBundle` wrapped in `cli-envelope.schema.json` when `--json` is supplied.
   - Adheres strictly to:
     - `schemas/cli-envelope.schema.json`
     - `schemas/capabilities.schema.json`
     - `schemas/audit-report.schema.json`
     - `schemas/context-bundle.schema.json`

2. **Full Built-in Offline Stdio MCP Server (`adr mcp`)**
   - Communicates via newline-delimited JSON-RPC 2.0 on stdin/stdout (`initialize`, `notifications/initialized`, `ping`, `tools/list`, `tools/call`, `resources/list`, `resources/templates/list`, `resources/read`, `prompts/list`, `prompts/get`).
   - Advertises `tools`, `resources`, and `prompts` capabilities during `initialize`.
   - **12 Tools:**
     - `adr_capabilities`, `adr_get`, `adr_list`, `adr_list_templates`, `adr_propose`, `adr_accept`, `adr_reject`, `adr_deprecate`, `adr_supersede`, `adr_audit`, `adr_context_for_paths`, `adr_search`.
   - **Resources & Templates:**
     - Static resource: `adr://index` (`text/markdown`, generated index view of records).
     - Resource templates: `adr://record/{id}` (`text/markdown`) and `adr://schema/{archetype}` (`application/json`).
   - **Prompts:**
     - `check_architectural_compliance` (arguments: `paths` / `diff_base` optional) — embeds scoped ADRs and guardrails.
     - `draft_adr_for_diff` (arguments: `diff_base` optional, `title` optional) — embeds changed paths and existing ADRs to guide drafting a new ADR.

3. **Agent & MCP Workspace Bootstrap (`adr init --agents`, `adr init --mcp`)**
   - `adr init --agents`:
     - Writes/updates `.agents/skills/adr/SKILL.md`.
     - Idempotently appends a managed `<!-- adrkit:agents:start -->` .. `<!-- adrkit:agents:end -->` governance section to `AGENTS.md`.
     - Implies `--mcp`.
   - `adr init --mcp`:
     - Reads existing `.mcp.json` (if any), preserves all unrelated keys and server entries, and merges `"mcpServers": { "adrkit": { "command": "adr", "args": ["mcp"] } }`.
     - Safe and idempotent across repeated invocations.

4. **Dry-Run Migration Preview (`adr migrate --dry-run`)**
   - Scans legacy ADR files and computes normalization/frontmatter migration plans without writing or modifying any files on disk.
   - Reports planned changes in both text output and `LifecycleReport` JSON envelope (`--json`).
