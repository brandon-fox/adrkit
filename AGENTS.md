# Agent Instructions (`adrkeep`)

This repository builds **`adrkeep`** using strict **SDD -> BDD -> TDD** engineering discipline.

## Mandatory Workflow for Every Feature

1. **SDD First:** Update or add the relevant spec in `specs/` and JSON Schema in `schemas/` before writing Rust code.
2. **BDD Second:** Author or extend executable Gherkin scenarios in `tests/features/*.feature`.
3. **TDD Third:** Write failing unit/property tests, implement minimal `#![forbid(unsafe_code)]` Rust in `crates/`, and verify all checks pass:
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```
4. **Security & Portability Invariants:**
   * Never introduce `unsafe` Rust, `libgit2-sys`, `openssl-sys`, or Python runtime dependencies (`pyproject.toml` `dependencies` MUST remain `[]`).
   * Keep CLI `--json` responses strictly aligned with `schemas/cli-envelope.schema.json`.
   * Keep architectural decisions documented under `docs/adr/`.
