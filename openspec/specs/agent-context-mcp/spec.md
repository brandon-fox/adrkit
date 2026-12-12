# Agent Context and MCP Specification

## Purpose

> **v0.1 tiers:** the universal CLI JSON envelope and non-interactive safety requirement is supported. Capability/schema discovery, scoped context, MCP and agent workspace bootstrap are experimental: shipped but outside the semver contract (`docs/adr/XXXX-scope-v0-1-to-the-pyadr-replacement-core.md`).

Defines `adrkeep`'s deterministic agent-native CLI contract, offline schema/capability discovery, token-budgeted scoped context with negative guardrails, full built-in stdio MCP server, and workspace agent bootstrapper.

## Requirements

### Requirement: Universal CLI JSON envelope and non-interactive safety

With `--json`, every CLI command MUST emit a single JSON document conforming to `schemas/cli-envelope.schema.json`, including clap usage failures (`CLI_USAGE_ERROR`, exit `2`); under `--non-interactive`, `!stdin.is_terminal()`, `CI=true`, or `ADR_AGENT=1`, the CLI SHALL never spawn `$EDITOR`.

#### Scenario: CLI usage failure emits valid error envelope
- **WHEN** `adrkeep --json nonexistent-subcmd` executes headlessly
- **THEN** stdout validates against `cli-envelope.schema.json` with `ok = false`, `exit_code = 2`, and `diagnostics[0].code = "CLI_USAGE_ERROR"`

### Requirement: Offline capability and schema discovery

`adrkeep capabilities --json` MUST emit `CapabilitiesReport` conforming to `schemas/capabilities.schema.json` (including persona, config summary, commands, and `ADR001`–`ADR011` catalog), and `adrkeep schema <kind>` SHALL serve all 7 embedded Draft 2020-12 schemas (`urn:adrkeep:schema:v1:*`) offline.

#### Scenario: Capabilities and schema queries execute with zero network I/O
- **WHEN** `adrkeep capabilities --json` and `adrkeep schema audit --json` run offline
- **THEN** both exit `0` with `ADR001`–`ADR011` and the `AdrAuditReport` Draft 2020-12 schema

### Requirement: Scoped context resolution and Invariant I6 guardrails

`adrkeep context [PATHS...] [--diff <base>] [--token-budget <N>] [--json]` SHALL match ADRs via `affects:` globs and `ADR-NNNN` citations (falling back repo-wide when unscoped), include only `accepted` ADRs in `active_decisions` (`I6`), and place matching `superseded`/`rejected`/`deprecated` records in `do_not_follow`.

#### Scenario: Scoped context surfaces accepted replacement and blocks obsolete records
- **WHEN** `adrkeep context src/api/handler.rs --token-budget 600 --json` runs with an accepted ADR and a rejected ADR affecting `src/api/**`
- **THEN** stdout validates against `context-bundle.schema.json` with only the accepted ADR in `active_decisions` and the rejected ADR in `do_not_follow`

### Requirement: Built-in offline stdio MCP server

`adrkeep mcp` SHALL serve newline-delimited JSON-RPC 2.0 over stdio (`serverInfo.name = "adrkeep"`), supporting `initialize`, silent notifications, `ping`, 12 tools (`adr_capabilities`, `adr_get`, `adr_list`, `adr_list_templates`, `adr_propose`, `adr_accept`, `adr_reject`, `adr_deprecate`, `adr_supersede`, `adr_audit`, `adr_context_for_paths`, `adr_search`), 3 resources/templates, and 2 prompts.

#### Scenario: MCP server serves context, resources, and prompts over stdio
- **WHEN** a client streams `initialize`, `tools/call` for `adr_context_for_paths`, `resources/read`, and `prompts/get` to `adrkeep mcp`
- **THEN** `adrkeep mcp` responds in JSON-RPC 2.0 with valid tool payloads, `adr://` resources, and compliance prompts

### Requirement: Idempotent agent and MCP workspace bootstrap

`adrkeep init --mcp` MUST merge `"adrkeep": { "command": "adrkeep", "args": ["mcp"] }` into `.mcp.json` while preserving existing servers; `adrkeep init --agents` SHALL write `.agents/skills/adr/SKILL.md`, idempotently maintain the `<!-- adrkeep:agents:start -->` block in `AGENTS.md`, and imply `--mcp`.

#### Scenario: Init --agents bootstraps skills, AGENTS.md, and .mcp.json idempotently
- **WHEN** `adrkeep init --format v2 --agents --json` runs twice in a repository
- **THEN** `.agents/skills/adr/SKILL.md`, `AGENTS.md`, and `.mcp.json` exist with exactly one managed `adrkeep` block and preserved sibling entries
