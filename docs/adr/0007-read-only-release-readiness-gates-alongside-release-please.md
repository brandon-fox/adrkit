---
status: accepted
date: 2026-12-11
archetype: default
owners:
  - "@brandon-fox"
tags:
  - release-engineering
  - supply-chain
  - ci-cd
affects:
  - "Cargo.toml"
  - "pyproject.toml"
  - "release-please-config.json"
  - "crates/adrkeep-core/src/release/**"
  - "crates/adrkeep-cli/src/commands_release.rs"
  - "schemas/release-report.schema.json"
  - "openspec/specs/release-readiness-gates/**"
---

# Read-Only Release Readiness Gates Alongside release-please

## Context and Problem Statement

`adrkeep` ships static binaries and zero-dependency maturin wheels from one SemVer. The repository already delegates the release PR, `CHANGELOG.md`, version bumps, tags, GitHub Releases, and PyPI Trusted Publishing to **release-please** (`.github/workflows/release.yml`). What is missing is a rigorous, offline, *verifiable* definition of "safe to release": version parity across `Cargo.toml`/`Cargo.lock`/`pyproject.toml`, release-please config integrity, ADR governance, supply-chain invariants, and tag integrity.

## Considered Options

* **Option 1:** Replace release-please with a bespoke `adrkeep release cut` that edits `CHANGELOG.md`, manifests, and tags. Rejected: duplicates a working automation, and two writers of `CHANGELOG.md` and versions inevitably conflict.
* **Option 2:** Rely on release-please alone. Rejected: nothing enforces manifest parity, ADR hygiene, tag integrity, or the 5 MiB / zero-dependency invariants before a release PR is merged or a tag is published.
* **Option 3:** Keep release-please as the single writer and add **read-only** gates `REL001`-`REL010` (`adrkeep release gates|status`) enforced in CI and re-verified on tag pushes.

## Decision Outcome

Chosen option: **Option 3**. release-please owns the release PR, `CHANGELOG.md`, version bumps, tags, GitHub Release, and PyPI publishing. `adrkeep release` never writes to the repository; it evaluates gates and recommends a SemVer bump from Conventional Commits using the same rules as release-please (`bump-minor-pre-major`). Output conforms to `schemas/release-report.schema.json` inside the standard CLI envelope.

### Consequences

* Good, because releases are blocked by deterministic, offline checks that run in CI and locally.
* Good, because there is exactly one writer of versions and the changelog.
* Good, because gate output is agent-readable (`--json`) and GitHub-annotation friendly (`--format github`).
* Bad, because gates depend on Conventional Commit discipline (squash-merge PR titles) for bump recommendations.
* Neutral, because `release-please-config.json` `extra-files` must keep covering `Cargo.toml`, `pyproject.toml`, and `Cargo.lock`; gate `REL002` enforces this.

### Confirmation

`tests/features/m5_release_and_changelog.feature`, unit tests under `crates/adrkeep-core/src/release/`, schema contract tests in `sdd_contracts.rs`, and the `release gates --mode ci` step in `ci.yml`.
