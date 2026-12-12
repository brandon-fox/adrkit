# Changelog

All notable changes to `adrkeep` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2026-12-11

### Added

- Built the pure safe Rust (`#![forbid(unsafe_code)]`) multi-call CLI (`adr`, `pyadr`, `git-adr`) with sub-5 MB stripped release binaries and zero-dependency `maturin` Python wheels (`py3-none-<platform>`, Python 3.10–3.15+) (ADR-0001).
- Implemented SDD, BDD (`cucumber-rs`), and TDD (`proptest` + contract schema validation) verification suites alongside dogfooded repository governance (ADR-0002).
- Implemented dual Format v1 (legacy `pyadr` / MADR 2.1.2) and Format v2 (YAML frontmatter + Markdown AST line spans) parsers, format-preserving atomic writers, and dry-run migration (`adr migrate --to-v2 --dry-run`).
- Implemented the full ADR lifecycle state machine (`init`, `propose`, `accept`, `reject`, `deprecate`, atomic bidirectional DAG `supersede`, `index --mermaid`, `sync`, `commit`, `helper`) and drop-in `pyadr` / `git-adr` compatibility shims.
- Implemented the 3-tier sandboxed `minijinja` template engine (`default`, `legacy-madr2`, `security-waiver`, `data-contract`, `vendor-eval`, `rfc-lite`) and parallel audit engine (`ADR001`–`ADR011`) with `text`, `json`, `sarif`, and `github` reporters and grandfathering watermarks.
- Implemented agent-native primitives (`--json` envelope, `--non-interactive`, `adr capabilities`, `adr schema`, token-budgeted `adr context` with `do_not_follow` guardrails, offline stdio MCP server `adr mcp`, and idempotent `adr init --agents`) (ADR-0003).
- Added Keep a Changelog + `.changes/*.md` change tooling (`adrkeep changelog add|status|notes`), release-cut readiness gates (`REL001`–`REL010`, `adrkeep release gates|cut`), and multi-channel binary/PyPI release automation (ADR-0007).

### Security

- Enforced `#![forbid(unsafe_code)]`, banned `libgit2-sys` and `openssl-sys` via `deny.toml`, hardened git CLI invocations with explicit `--` separators and ref validation, and disabled network access across `propose`, `audit`, `context`, `changelog`, `release`, and `mcp` (ADR-0001, ADR-0004).

[Unreleased]: https://github.com/brandon-fox/adrkeep/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/brandon-fox/adrkeep/releases/tag/v0.1.0
