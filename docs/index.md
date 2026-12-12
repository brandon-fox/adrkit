# `adrkeep`

**Fast, portable Architecture Decision Record (ADR) CLI and drop-in `pyadr` replacement**, written in safe Rust (`#![forbid(unsafe_code)]`).

`adrkeep` ships as one binary with three entrypoints (`adrkeep`, `pyadr`, `git-adr`) inside a Python wheel with no Python dependencies, so it installs from PyPI or an internal mirror on Python 3.10 and newer. It reads existing `pyadr` repositories as they are and adds `deprecate`, `supersede`, `ADR001`–`ADR011` repository audits, pre-commit hooks, and a `--json` output mode.

<div class="grid cards" markdown>

-   :material-rocket-launch:{ .lg .middle } **New to `adrkeep`?**

    ---

    Install from PyPI, initialize `docs/adr/`, propose and accept your first ADR, and run `adrkeep audit` in a couple of minutes.

    [:octicons-arrow-right-24: Getting Started](getting-started/index.md)

-   :material-swap-horizontal:{ .lg .middle } **Migrating from `pyadr`?**

    ---

    Keep your `.adr` INI config and MADR 2.1.2 records untouched, swap the package, and gain `deprecate`, `supersede`, and grandfathered audits.

    [:octicons-arrow-right-24: Migration Guide](getting-started/migrating-from-pyadr.md)

-   :material-code-braces:{ .lg .middle } **Outside Contributors**

    ---

    Explore the three-crate Rust workspace, trace a command end to end, learn invariants `I1`–`I6`, and follow SDD -> BDD -> TDD.

    [:octicons-arrow-right-24: Codebase Walkthrough](contributing/codebase-walkthrough.md)

-   :material-robot-outline:{ .lg .middle } **AI Coding Agents & MCP**

    ---

    Experimental: scoped decision context (`adrkeep context`), agent workspace bootstrap (`adrkeep init --agents`), and a stdio MCP server (`adrkeep mcp`).

    [:octicons-arrow-right-24: Agent-Native & MCP](guides/agent-native-and-mcp.md)

</div>

## Quickstart

Install the wheel. It has no Python dependencies and works through an internal PyPI mirror:

```bash
pip install adrkeep
```

Then create `.adr.toml`, `docs/adr/0000-record-architecture-decisions.md`, and `docs/adr/index.md`, propose a draft, accept it, and audit the repository (this block runs in CI against the current binary):

```console
$ adrkeep init
init: 0000 (accepted) -> docs/adr/0000-record-architecture-decisions.md

$ adrkeep propose "Use PostgreSQL for Primary Storage"
propose: XXXX (proposed) -> docs/adr/XXXX-use-postgresql-for-primary-storage.md

$ adrkeep accept
accept: 0001 (accepted) -> docs/adr/0001-use-postgresql-for-primary-storage.md

$ adrkeep audit
OK: audited 2 ADR record(s) and 0 source file(s) with 0 errors and 0 warnings (0 grandfathered).

```

!!! info "v0.1 Scope"
    v0.1 is the drop-in `pyadr` replacement (see [ADR-0008](adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md)).

    * **Supported (v0.1 contract):** `init`, `propose`/`new`, `accept`, `reject`, `deprecate`, `supersede`, `index`/`toc`, `sync`, `list`, `inspect`, `audit`/`check-adr-repo`, `pre-merge-checks`, `helper`, `commit`, `config`, the `pyadr` and `git-adr` personas, the `default` and `legacy-madr2` archetypes, the `--json` envelope, and the pre-commit hooks.
    * **Experimental (outside semver):** `mcp`, `context`, `capabilities`, `schema`, `init --agents`, and the read-only `release` gates.
    * **Deferred (present in the code, not supported):** SARIF output, `migrate`, fleet aggregation, and the extra archetypes (`security-waiver`, `data-contract`, `vendor-eval`, `rfc-lite`) with org template packs.
