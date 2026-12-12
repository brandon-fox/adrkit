# Rust API Reference (`cargo doc`)

Every workspace crate includes crate-level architecture docs (`//!`), public item documentation (`///`), and invariant notes enforced in CI with `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`.

## Published API Documentation

When deployed to GitHub Pages, the combined Rustdoc site is mounted under `/api/`:

| Crate | Purpose | Published URL |
| :--- | :--- | :--- |
| `adrkit_core` | Pure safe Rust domain engine (config, parser, templates, lifecycle, audit, context, bootstrap) | [adrkit_core API Docs](https://brandon-fox.github.io/adrkeep/api/adrkit_core/) |
| `adrkit_mcp` | Zero-extra-dependency stdio JSON-RPC 2.0 MCP server (`adr mcp`: 12 tools, resources, prompts) | [adrkit_mcp API Docs](https://brandon-fox.github.io/adrkeep/api/adrkit_mcp/) |
| `adrkit_cli` | Multi-call `adr` binary and `pyadr` / `git-adr` launcher helpers | [adrkit_cli API Docs](https://brandon-fox.github.io/adrkeep/api/adrkit_cli/) |

## Building & Browsing Offline

Generate and open the exact same documentation locally in your browser:

```bash
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --open
```

!!! tip "Starting Point for Contributors"
    Begin with [Codebase Walkthrough](../contributing/codebase-walkthrough.md) for the high-level architecture and request flow, then jump into `adrkit_core` in `cargo doc` to inspect individual types and module invariants.
