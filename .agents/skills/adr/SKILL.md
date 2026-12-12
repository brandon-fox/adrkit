---
name: adr
description: Consult active Architecture Decision Records before making architectural edits, discover CLI/MCP capabilities, and audit ADR compliance before opening pull requests.
---
# `adrkeep` Repository ADR Skill

1. Discover active repository configuration and supported commands:
   ```bash
   adrkeep capabilities --json
   ```
2. Inspect active ADRs in `docs/adr/` (or query `adrkeep context <paths...> --json` once M4 is enabled) and **never** apply decisions marked `rejected`, `deprecated`, or `superseded`.
3. Never run interactive commands without `--non-interactive` or `--json` when operating headlessly.
4. Before finalizing architectural changes, verify `docs/adr/` and schema contracts pass `cargo test --workspace`.
