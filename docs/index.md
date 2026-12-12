# `adrkit`

**Fast, portable, agent-native Architecture Decision Record (ADR) lifecycle, template, and governance CLI** written in pure safe Rust (`#![forbid(unsafe_code)]`).

`adrkit` replaces legacy `pyadr` across polyglot and Python 3.10–3.15+ repositories with a single static multi-call binary (`adr`, `pyadr`, `git-adr`), zero-dependency `maturin` Python wheels (`dependencies = []`), sandboxed `minijinja` templates, `ADR001`–`ADR011` repository audits, and a built-in stdio MCP server (`adr mcp`).

<div class="grid cards" markdown>

-   :material-rocket-launch:{ .lg .middle } **New to `adrkit`?**

    ---

    Build from source, initialize `docs/adr/`, propose and accept your first ADR, and run `adr audit` in under two minutes.

    [:octicons-arrow-right-24: Getting Started](getting-started/index.md)

-   :material-swap-horizontal:{ .lg .middle } **Migrating from `pyadr`?**

    ---

    Keep your existing `.adr` INI config and MADR 2.1.2 records untouched while unlocking `deprecate`, `supersede`, and grandfathering.

    [:octicons-arrow-right-24: Migration Guide](getting-started/migrating-from-pyadr.md)

-   :material-code-braces:{ .lg .middle } **Outside Contributors**

    ---

    Explore the 3-crate Rust workspace, trace a command end-to-end, understand invariants `I1`–`I6`, and follow SDD -> BDD -> TDD.

    [:octicons-arrow-right-24: Codebase Walkthrough](contributing/codebase-walkthrough.md)

-   :material-robot-outline:{ .lg .middle } **AI Coding Agents & MCP**

    ---

    Query token-budgeted context (`adr context`), bootstrap `SKILL.md` / `AGENTS.md` / `.mcp.json` (`adr init --agents`), and run `adr mcp`.

    [:octicons-arrow-right-24: Agent-Native & MCP](guides/agent-native-and-mcp.md)

</div>

## 60-Second Quickstart (From Source)

```bash
# Install the multi-call CLI (`adr`, `pyadr`, `git-adr`) locally
cargo install --path crates/adrkit-cli

# Initialize an ADR directory with 0000-record-architecture-decisions.md and .adr.toml
# (add `--agents` to generate .agents/skills/adr/SKILL.md, AGENTS.md block, and .mcp.json)
adr init --agents

# Propose a draft (`docs/adr/XXXX-use-postgresql.md`), then accept it (`0001-use-postgresql.md`)
adr propose "Use PostgreSQL for Primary Storage"
adr accept

# Query scoped active decisions and do_not_follow guardrails
adr context --diff origin/main --json

# Audit formatting, schemas, links, and in-code citations
adr audit
```

!!! info "Distribution Status (Milestones M0–M5)"
    * **Implemented today (M0–M4):** Config resolution, Format v1/v2 dual parser & atomic writer, full lifecycle (`init --agents/--mcp`, `propose`, `accept`, `reject`, `deprecate`, `supersede`, `index`, `sync`, `migrate --dry-run`), `pyadr`/`git-adr` shims, 3-tier sandboxed `minijinja` templates (6 built-in archetypes), `ADR001`–`ADR011` audit engine (`text`/`json`/`sarif`/`github`), token-budgeted `adr context` (`I6`), and full stdio `adr mcp` (12 tools, `adr://` resources/templates, and prompts).
    * **Scheduled next (M5):** Published PyPI / release wheel artifacts (local `maturin` wheel builds and `tests/wheel_smoke.py` already run in CI).

## Milestone Snapshot

| Milestone | Scope | Status |
| :--- | :--- | :--- |
| **M0** | SDD schemas/specs, `capabilities`, `schema`, `config`, stdio `mcp` | **Ready** |
| **M1** | Layered `ResolvedConfig`, Format v1/v2 `pulldown-cmark` parser, atomic writer (`inspect`, `list`) | **Ready** |
| **M2** | Lifecycle state machine, DAG `supersede`, `index --mermaid`, `sync`, `migrate`, `pyadr`/`git-adr` shims | **Ready** |
| **M3** | 3-tier sandboxed `minijinja` templates, `schema.yaml`, `ADR001`–`ADR011` audits, SARIF/GitHub reporters | **Ready** |
| **M4** | `adr context`, `adr_context_for_paths`, `adr_search`, MCP resources/prompts, `adr init --agents`, `migrate --dry-run` | **Ready** |
| **M5** | Published PyPI zero-dep wheels & binary releases (`maturin` CI smoke gate active) | **In Progress** |
