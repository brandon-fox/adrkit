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
  - "openspec/**"
  - "docs/**"
  - "tests/**"
  - "README.md"
relates_to:
  - "0001"
  - "0002"
  - "0003"
---

# Rename to adrkeep and Drop Bare adr Binary

## Context and Problem Statement

An ecosystem audit revealed active naming and `PATH` collisions on our initial names:

1. **`adrkit` and `https://adrkit.dev`:** Already used by an unrelated TypeScript/Node project (`mbeacom/adrkit`, `@adrkit/*` on npm, `dev.adrkit/mcp` in the MCP registry) targeting machine-readable ADRs and stdio MCP context. PyPI also hosts an unrelated `adr-kit` package (`rvdbreemen/adr-kit`).
2. **Schema `$id` URIs:** Our schemas originally used `https://adrkit.dev/schemas/v1/...`, pointing to a domain controlled by another project.
3. **Bare `adr` binary on `PATH`:** Installing an `adr` executable collides directly with `npryce/adr-tools`, `joshrotenberg/adrs`, and `mbeacom/adrkit` when developers or CI runners have multiple ADR tools installed.

## Considered Options

* **Option 1:** Keep `adrkit` and bare `adr` and accept registry, domain, and `PATH` conflicts. Rejected due to active namespace collisions on npm, PyPI, GitHub, and developer machines.
* **Option 2:** Rename to `adrseal` and drop bare `adr`. Rejected in favor of the clearer, more idiomatic `adrkeep` brand across CLI commands, wheels, and repositories.
* **Option 3:** Rename the project, workspace crates, Python wheel, and primary CLI binary to **`adrkeep`** (unclaimed across crates.io, PyPI, npm, and GitHub), move schema `$id` URIs to `urn:adrkeep:schema:v1:<name>`, drop bare `adr` from `PATH`, and preserve **`pyadr`** and **`git-adr`** compatibility launchers.

## Decision Outcome

Chosen option: **Option 3 (`adrkeep` primary binary + `pyadr`/`git-adr` compat launchers; `urn:adrkeep:schema:v1:*` schema IDs)**. This decision relates to ADRs `0001`, `0002`, and `0003` without superseding their core architectural choices.

### Rename vs. Persistence Policy

* **Renamed to `adrkeep` across all active source material:**
  * Cargo workspace crates (`adrkeep-core`, `adrkeep-mcp`, `adrkeep-cli`), Python package/wheel (`adrkeep`), primary binary (`adrkeep`), and GitHub repository (`brandon-fox/adrkeep`).
  * Embedded Draft 2020-12 JSON Schema `$id` URNs (`urn:adrkeep:schema:v1:*`), internal launcher dispatch env var (`ADRKEEP_INVOKED_AS`), and org template pack cache (`$XDG_CACHE_HOME/adrkeep/packs`).
  * MCP `serverInfo.name` and `.mcp.json` server key (`adrkeep`), SARIF driver (`adrkeep`), managed `AGENTS.md` markers (`<!-- adrkeep:agents:start -->` / `<!-- adrkeep:agents:end -->`), primary `.pre-commit-hooks.yaml` hook IDs (`adrkeep-audit`, `adrkeep-pre-merge`), and active `docs/`, `specs/`, `README.md`, `AGENTS.md`, `SKILL.md`, and test suites.
* **Persisted intentionally (historical records, external citations, and compatibility identifiers):**
  1. **Historical ADR decision language (`docs/adr/0001`–`0003`):** Original decision prose authored prior to ADR `0004` (including `adrkit`, `adrkit-*`, and `adr <subcmd>` mentions in `0002` and `0003`) remains immutable as historical record; only `0003`'s machine-evaluated YAML `affects:` path globs (`crates/adrkeep-mcp/**`, `crates/adrkeep-cli/**`) were retargeted so `ADR010` dead-glob governance and `adrkeep context` continue tracking the active MCP and CLI crates.
  2. **External prior-art and collision citations:** Explicit references to `mbeacom/adrkit`, `https://adrkit.dev`, `@adrkit/*`, `dev.adrkit/mcp`, `rvdbreemen/adr-kit`, `npryce/adr-tools`, and `joshrotenberg/adrs` remain where documenting collision rationale.
  3. **Drop-in legacy shims and configuration compatibility:** Companion binaries `pyadr` and `git-adr`, `.adr` INI / `.git/config` `[adr]` / `pyproject.toml` `[tool.adr]`, legacy CLI subcommands (`check-adr-repo`, `pre-merge-checks`, `toc`, `new`, `helper`), and `.pre-commit-hooks.yaml` hook ID `pyadr-check-adr-repo`.
  4. **Domain-generic `adr` / `ADR_*` identifiers:** `.adr.toml`, `docs/adr`, `adr/propose-<slug>`, `docs(adr): ...`, public environment variables (`ADR_RECORDS_DIR`, `ADR_TEMPLATE_PACK_DIR`, `ADR_DEFAULT_ARCHETYPE`, `ADR_BASE_BRANCH`, `ADR_ID_STRATEGY`, `ADR_AGENT`), audit rules `ADR001`–`ADR011`, source citation tokens (`ADR-0001`..`ADR-9999`), MCP URI scheme (`adr://index`, `adr://record/{id}`, `adr://schema/{archetype}`), MCP tool names (`adr_*`), skill path `.agents/skills/adr/SKILL.md` (`name: adr`), and schema filenames (`adr-frontmatter.schema.json`, `adr-record.schema.json`).
  5. **External service bindings outside Git:** Operator-managed identifiers outside the repository (such as the existing SonarCloud project key `brandon-fox_adrkit`) are managed separately from Git source so analysis history can be preserved or migrated independently.

## Consequences

* Good: Zero registry or domain collision across Rust crates.io, PyPI, npm, and GitHub.
* Good: Eliminates bare `adr` `PATH` clashes while retaining drop-in `pyadr` and `git-adr` shims for legacy repository migrations.
* Good: Schema `$id` URIs (`urn:adrkeep:schema:v1:*`) no longer reference third-party domains, while historical ADR prose remains faithful to what was originally accepted.
* Trade-off: External CI/analysis service bindings and historical references require explicit documentation of the boundary between renamed assets and retained identifiers.
