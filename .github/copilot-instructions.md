# Copilot Instructions (`adrkeep`)

Follow [AGENTS.md](../AGENTS.md). In short:

- **Workflow:** SDD -> BDD -> TDD. OpenSpec capability specs (`openspec/specs/`, changed via `openspec/changes/` deltas) and JSON Schemas (`schemas/`) change before Rust code; Gherkin scenarios live in `tests/features/`.
- **Rust:** No `unsafe` (`#![forbid(unsafe_code)]`). Never add `libgit2-sys`, `openssl-sys`, or any C `-sys` crate; shell out to the `git` CLI instead.
- **Python:** `pyproject.toml` `dependencies` must stay `[]`.
- **CLI:** `--json` output must match `schemas/cli-envelope.schema.json`. No network I/O in normal commands.
- **Decisions:** Architectural changes need an ADR in `docs/adr/`.
- **Checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `python -m pytest tests/bdd` (feature tests, ADR-0009).

When reviewing, flag violations of the rules above first. Skip style nitpicks.
