---
status: accepted
date: 2026-12-11
archetype: default
owners:
  - "@brandon-fox"
tags:
  - quality
  - testing
  - sdd
  - bdd
  - tdd
affects:
  - "specs/**"
  - "schemas/**"
  - "tests/**"
---

# Adopt SDD, BDD, and TDD Verification Pyramid From Commit Zero

## Context and Problem Statement

Replacing an established CLI tool (`pyadr`) across many repositories while adding schema-backed governance and agentic interfaces creates high regression risk if contracts or legacy edge cases drift.

## Decision Outcome

Every milestone in `adrkit` strictly follows **SDD -> BDD -> TDD** before merging:

1. **SDD:** Author subsystem specs (`specs/NNN-*.md`) and Draft 2020-12 JSON Schemas (`schemas/*.schema.json`) before writing Rust crates, enforced by automated contract tests (`tests/sdd_contracts.rs`).
2. **BDD:** Express externally observable CLI, compatibility, audit, and MCP behaviors as executable Gherkin scenarios (`tests/features/*.feature`) run via `cucumber-rs`.
3. **TDD:** Implement core crates (`adrkit-core`, `adrkit-mcp`, `adrkit-cli`) via Red -> Green -> Refactor with unit tests, `proptest` property tests, and Python 3.12+ wheel E2E smoke tests (`tests/wheel_smoke.py`).

### Consequences

* Good: Eliminates undocumented CLI JSON drift for autonomous agent consumers.
* Good: Protects `pyadr` / `git-adr` drop-in compatibility permanently via executable Gherkin regressions.
* Trade-off: Requires authoring schemas and `.feature` files before writing implementation modules.
