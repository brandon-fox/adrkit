---
status: accepted
date: 2026-12-11
archetype: default
owners:
  - "@brandon-fox"
tags:
  - release-engineering
  - changelog
  - supply-chain
  - ci-cd
affects:
  - "CHANGELOG.md"
  - "Cargo.toml"
  - "pyproject.toml"
  - "crates/adrkeep-core/src/release/**"
  - "crates/adrkeep-cli/src/commands_release.rs"
  - "schemas/release-report.schema.json"
  - "specs/005-changelog-and-release-engineering.md"
---

# Changelog, Version-Cut Gates, and Multi-Channel Release Pipeline

## Context and Problem Statement

`adrkeep` distributes the exact same pure-Rust engine across Cargo workspaces (`adrkeep-core`, `adrkeep-mcp`, `adrkeep-cli`), standalone static binaries (`adr`, `pyadr`, `git-adr`), zero-dependency `maturin` Python wheels (`py3-none-<platform>.whl`), and `pre-commit` hooks. Without automated change tracking, unified version synchronization, and objective release-readiness gates, concurrent pull requests cause merge conflicts in `CHANGELOG.md`, `Cargo.toml` and `pyproject.toml` versions can drift, empty or chore-only tags can accidentally publish releases, and unvetted draft ADRs or expired security waivers can ship into production tags.

## Considered Options

* **Option 1:** Rely on manual `CHANGELOG.md` edits, shell scripts, and external third-party release bots (`release-please` / Python `commitizen`).
* **Option 2:** Build first-class Keep a Changelog 1.1.0 + `.changes/*.md` fragment tooling, SemVer 2.0.0 / PEP 440 manifest synchronization, and ten deterministic offline release-cut gates (`REL001`–`REL010`) directly into `adrkeep`, paired with a SHA-pinned multi-channel GitHub Actions release and PyPI OIDC deployment pipeline.

## Decision Outcome

Chosen option: **Option 2 (Built-in `adrkeep changelog` and `adrkeep release` primitives plus SHA-pinned multi-channel release workflow)**.

1. **Conflict-Free Change Fragments & Keep a Changelog:** Feature PRs add small YAML-frontmatter Markdown fragments under `.changes/<slug>.md` via `adrkeep changelog add` (enforced by `REL008` in PR CI), and `adrkeep release cut` atomically promotes those fragments and `## [Unreleased]` items into `CHANGELOG.md`.
2. **Synchronized SemVer 2.0.0 & PEP 440 Versioning:** `[workspace.dependencies]` in `Cargo.toml`, workspace entries in `Cargo.lock`, and `[project].version` in `pyproject.toml` are updated transactionally with PEP 440 prerelease mapping (`-alpha.N`, `-beta.N`, `-rc.N` mapped to `aN`, `bN`, `rcN`).
3. **Ten Mandatory Release-Cut Gates (`REL001`–`REL010`):** Release cuts and tag builds automatically block on manifest drift, changelog/fragment errors or placeholders, empty/chore-only deltas (`REL003`), SemVer regressions or under-bumped breaking changes (`REL004`), active ADR governance errors/warnings/drafts/expired waivers (`REL005`), stale `docs/adr/index.md` (`REL006`), non-zero Python dependencies or banned C `-sys` crates (`REL007`), unrecorded PR code changes (`REL008`), dirty worktrees or invalid branches (`REL009`), and tag collisions or unmerged release commits (`REL010`).
4. **Verified Multi-Channel Deployment:** Version tag pushes (`v*`) trigger `.github/workflows/release.yml`, re-running `adrkeep release gates --mode tag`, building static musl/macOS/Windows binaries (`< 5 MB`), `maturin` wheels and sdist verified via `tests/wheel_smoke.py`, SLSA build provenance attestations, GitHub Releases, and environment-gated PyPI OIDC Trusted Publishing.

## Consequences

* Good: Zero external runtime or Python dependencies are added (`#![forbid(unsafe_code)]`, `pyproject.toml` `dependencies = []`).
* Good: Every release-cut criterion is deterministic, offline-testable, and exposed via `schemas/release-report.schema.json`.
* Trade-off: Pull requests touching release-impacting files must include a `.changes/*.md` fragment or `CHANGELOG.md` update before merging.
