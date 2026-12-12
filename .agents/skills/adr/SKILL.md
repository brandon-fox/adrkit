---
name: adr
description: Architecture Decision Record workflow using `adrkit` offline CLI and stdio MCP.
---

# ADR Workflow (`adrkit`)

1. Run `adr capabilities --json` before modifying architectural components so available commands, audit rules, and JSON contracts are known.
2. Inspect scoped architectural constraints via `adr context <paths...> --json` or `adr context --diff <base> --json` (or MCP tool `adr_context_for_paths`) and **never** apply decisions marked `rejected`, `deprecated`, or `superseded` in `do_not_follow`.
3. Never run interactive commands without `--non-interactive` or `--json` when operating headlessly.
4. Before finalizing architectural changes, verify governance and schema contracts pass `adr audit --pre-merge --format json` and `cargo test --workspace`.
