---
status: accepted
date: 2026-12-11
archetype: default
owners:
  - "@brandon-fox"
tags:
  - agent-native
  - mcp
  - cli
affects:
  - "crates/adrkeep-mcp/**"
  - "crates/adrkeep-cli/**"
  - "schemas/**"
---

# Agent-Native JSON Envelope, Scoped Guardrails, and Built-In Stdio MCP Server

## Context and Problem Statement

AI coding agents struggle with traditional ADR directories: interactive `$EDITOR` flows hang headless agents, human-formatted logs are hard to recover from, and naive full-directory reads cause agents to follow `rejected` or `superseded` decisions.

## Decision Outcome

`adrkit` treats coding agents as Persona P1 from commit 0:

1. Universal `--json` output conforming to `schemas/cli-envelope.schema.json` plus automatic non-interactive detection (`!stdin.is_terminal()`, `CI`, `ADR_AGENT`).
2. Self-describing `adr capabilities --json` and offline `adr schema` commands.
3. Token-budgeted `adr context` separating `active_decisions` (`accepted` only) from explicit `do_not_follow` tombstones (`superseded`, `rejected`, `deprecated`).
4. Zero-extra-dependency JSON-RPC 2.0 stdio MCP server (`adr mcp`) built directly into the single static binary.

### Consequences

* Good: Agents discover constraints in under 5ms without hallucinating obsolete decisions.
* Good: Zero HTTP/async framework dependencies keep the binary under 5 MB.
