---
status: accepted
date: 2026-12-11
archetype: default
owners:
  - "@brandon-fox"
tags:
  - documentation
  - dx
  - ci
affects:
  - "mkdocs.yml"
  - "docs/**"
  - "CONTRIBUTING.md"
  - "README.md"
---

# MkDocs Material and Rustdoc Documentation Site

## Context and Problem Statement

`adrkeep` ships rich architectural specifications (`docs/PRD.md`, `docs/ERD.md`, `docs/SPEC.md`) and dogfood ADRs (`docs/adr/`), yet outside contributors and prospective adopters currently lack a dedicated getting-started walkthrough, contributor codebase explanation, readable documentation site, and published Rust API reference (`cargo doc`). Meanwhile, `pyproject.toml` strictly enforces `dependencies = []` (per `ADR-0001`), so any documentation toolchain MUST NOT pollute the runtime package dependencies of `adrkeep`.

## Considered Options

* **Option 1 — MkDocs Material (`mkdocs.yml` + `docs/requirements.txt`) paired with `cargo doc` (`rustdoc`):** Provides tabbed navigation, instant client-side search, light/dark toggle, admonitions, code copy buttons, and native Mermaid rendering, while publishing `cargo doc` under `/api/` in a single GitHub Pages artifact. Documentation dependencies stay isolated in `docs/requirements.txt` and `.github/workflows/docs.yml`, keeping `pyproject.toml` `dependencies = []`.
* **Option 2 — `mdBook` + `cargo doc`:** Stays Rust-native, but lacks built-in tabbed top-level sections, rich admonitions, and native Mermaid rendering without third-party preprocessors.
* **Option 3 — VitePress + `cargo doc`:** Offers modern typography, but introduces a Node.js `package.json` / `node_modules` toolchain into a pure Rust + zero-dep Python repository.
* **Option 4 — Markdown-only repository docs + `cargo doc`:** Requires zero extra build configuration, but leaves readers navigating raw GitHub directory trees without full-text search, cross-page navigation, or rendered Mermaid diagrams on a dedicated site.

## Decision Outcome

Chosen option: **Option 1 (MkDocs Material + `cargo doc` published together via GitHub Pages)**.

1. Author getting-started guides, user guides, and an outside-contributor codebase walkthrough under `docs/` using `mkdocs.yml` (`theme.name: material`) and custom readability CSS (`docs/stylesheets/extra.css`).
2. Isolate hash-pinned documentation dependencies in `docs/requirements.txt` (installed via `pip install --only-binary :all: --require-hashes --no-deps`) so `pyproject.toml` remains zero-dependency (`dependencies = []`) and the Rust binary/wheel supply chain stays untouched.
3. Require comprehensive `//!` / `///` Rustdoc comments and explanatory inline comments across `adrkeep-core`, `adrkeep-mcp`, and `adrkeep-cli`, gated by `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` in CI.
4. Build and deploy both the MkDocs site and `target/doc/` (mounted at `/api/`) in `.github/workflows/docs.yml` using SHA-pinned GitHub Actions.

### Consequences

* Good: Outside contributors and adopters get a searchable, readable docs site covering getting started, `pyadr` migration, CLI/MCP usage, and a guided codebase walkthrough alongside live Rustdoc API docs.
* Good: `pyproject.toml` `dependencies = []` and `deny.toml` crate budgets remain unaffected.
* Good: CI enforces warning-free Rustdoc comments (`-D warnings`) and strict MkDocs link checking (`mkdocs build --strict`).
* Trade-off: Maintaining the documentation site requires keeping `docs/requirements.txt` and `.github/workflows/docs.yml` in sync with GitHub Pages deployment settings.
