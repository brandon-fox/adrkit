# SDD Spec 004: Agent-Native Envelope, Scoped Context & Stdio MCP Server

**Milestones:** M0 (Capabilities, Envelope, MCP Skeleton) & M4 (Context Resolver, Full MCP Tools, Bootstrapper)  
**Schemas:** [cli-envelope.schema.json](../schemas/cli-envelope.schema.json), [context-bundle.schema.json](../schemas/context-bundle.schema.json), [capabilities.schema.json](../schemas/capabilities.schema.json)  
**BDD Suites:** `tests/features/m0_foundation.feature`, `tests/features/agent_native.feature`

## 1. Universal CLI Contract & Non-Interactive Safety

* `--json` ALWAYS emits a single JSON document conforming to `schemas/cli-envelope.schema.json` on stdout—even when errors occur (`ok: false`, non-zero exit code, populated `diagnostics` with exact `file_path`, `line_start`, `line_end`, and `remediation_hint`), including clap argument/subcommand parse failures (`code: "CLI_USAGE_ERROR"`, `exit_code: 2`).
* Non-interactive mode activates automatically when `--non-interactive`, `!stdin.is_terminal()`, `CI=true`, or `ADR_AGENT=1` is detected. In non-interactive mode, `adrkeep` never spawns `$EDITOR` or awaits stdin prompts.
* Companion launchers (`pyadr`, `git-adr`) drop bare `adr` from `PATH` to avoid colliding with `adr-tools`/`mbeacom/adrkit`; on Unix they exec `adrkeep` via `CommandExt::arg0` without exporting `ADRKEEP_INVOKED_AS` into child git hooks.

## 2. Self-Discovery (`adrkeep capabilities` & `adrkeep schema`)

* `adrkeep capabilities --json` returns `CapabilitiesReport` (`binary_name: "adrkeep"`, active `invoked_as` persona, resolved config summary, command readiness statuses, and `ADR001`–`ADR011` catalog) strictly matching `schemas/capabilities.schema.json`.
* `adrkeep schema <frontmatter|envelope|context|capabilities|record|lifecycle>` serves embedded Draft 2020-12 schemas offline with zero network calls.

## 3. Token-Budgeted Context & Negative Guardrails (`adrkeep context`)

* `adrkeep context [PATHS...] [--diff <base>] [--token-budget <N>] --json`:
  * Resolves target paths directly or via `git diff --name-only <base>...HEAD --`.
  * Matches governing ADRs via `affects:` `globset` globs and `ADR-NNNN` source citations.
  * **Invariant `I6`:** Only `accepted` ADRs appear in `active_decisions`. Matching `superseded`, `rejected`, or `deprecated` records MUST appear in `do_not_follow` with an explicit `"DO NOT FOLLOW ..."` notice and `superseded_by` ID.
  * Respects `--token-budget` (minimum `100`, default `2000`), setting `truncated: true` if lower-priority decisions were trimmed.

## 4. Zero-Extra-Dep Stdio MCP Server (`adrkeep mcp`)

* Implements JSON-RPC 2.0 line-delimited stdio transport with zero external HTTP/async frameworks (`McpServer` in `crates/adrkeep-mcp`).
* Supported JSON-RPC methods:
  * `initialize`, `notifications/initialized` (silent per spec), `ping`
  * `tools/list`, `tools/call` (`adr_capabilities` live in M0; `adr_context_for_paths`, `adr_search`, `adr_get`, `adr_list_templates`, `adr_propose`, `adr_accept`, `adr_supersede`, `adr_deprecate`, `adr_audit` across M1–M4)
  * `resources/list`, `resources/read` (`adr://index`, `adr://record/{id}`, `adr://schema/{archetype}`)
  * `prompts/list`, `prompts/get` (`check_architectural_compliance`, `draft_adr_for_diff`)
