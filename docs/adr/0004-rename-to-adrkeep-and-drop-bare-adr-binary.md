---
status: accepted
date: 2026-12-11
archetype: default
owners:
  - "@brandon-fox"
tags:
  - architecture
  - naming
  - packaging
affects:
  - "Cargo.toml"
  - "pyproject.toml"
  - "crates/**"
  - "schemas/**"
  - "specs/**"
---

# Rename Project to `adrkeep` and Drop Bare `adr` Binary Alias

## Context and Problem Statement

An ecosystem audit revealed active naming and `PATH` collisions on our initial names:

1. **`adrkit` and `https://adrkit.dev`:** Already used by an unrelated TypeScript/Node project (`mbeacom/adrkit`, `@adrkit/*` on npm, `dev.adrkit/mcp` in the MCP registry) targeting machine-readable ADRs and stdio MCP context. PyPI also hosts an unrelated `adr-kit` package (`rvdbreemen/adr-kit`).
2. **Schema `$id` URIs:** Our schemas used `https://adrkit.dev/schemas/v1/...`, pointing to a domain controlled by another project.
3. **Bare `adr` binary on `PATH`:** Installing an `adr` executable collides directly with `npryce/adr-tools`, `joshrotenberg/adrs`, and `mbeacom/adrkit` when developers or CI runners have multiple ADR tools installed.

## Considered Options

* **Option 1:** Keep `adrkit` and `adr` and accept registry, domain, and `PATH` conflicts.
* **Option 2:** Rename the project, crates, Python wheel, and primary CLI binary to **`adrkeep`** (unclaimed across crates.io, PyPI, npm, and GitHub), move schema `$id`s to `urn:adrkeep:schema:v1:<name>`, and ship **`adrkeep`**, **`pyadr`**, and **`git-adr`** binaries without installing a colliding bare `adr` binary.

## Decision Outcome

Chosen option: **Option 2 (`adrkeep` primary binary + `pyadr`/`git-adr` compat launchers; `urn:adrkeep:schema:v1:*` schema IDs)**.

### Consequences

* Good: Zero registry or domain collision across Rust crates.io, PyPI, npm, and GitHub.
* Good: Eliminates bare `adr` `PATH` clashes while retaining drop-in `pyadr` and `git-adr` shims for legacy repository migrations.
* Good: Schema `$id` URIs (`urn:adrkeep:schema:v1:*`) no longer reference third-party domains.
* Trade-off: Existing M0–M2 internal crate names, CLI references, and tests require updating from `adrkit` / `adr` to `adrkeep`.
