# How to Extend `adrkit`

This guide shows how to add common capabilities while honoring `adrkit`'s **SDD -> BDD -> TDD** workflow (`ADR-0002`).

---

## Recipe 1: Add a New Governance Audit Rule

Suppose you want to introduce `ADR012`:

1. **SDD First:**
   * Document `ADR012`, its default severity, grandfathering behavior, and remediation hint in [`specs/003-audit-engine.md`](https://github.com/brandon-fox/adrkeep/blob/main/specs/003-audit-engine.md).
2. **BDD Second:**
   * Add a scenario in [`tests/features/m3_templates_and_reporters.feature`](https://github.com/brandon-fox/adrkeep/blob/main/tests/features/m3_templates_and_reporters.feature) (or a dedicated `.feature` file) exercising `--format json` and `--format sarif`.
   * Re-use or extend step definitions in [`tests/bdd.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkit-cli/tests/bdd.rs).
3. **TDD Third:**
   * Add a failing unit test in `crates/adrkit-core/src/audit/mod.rs` (or `rules.rs`).
   * Register `ADR012` in `AUDIT_RULES` inside `crates/adrkit-core/src/models.rs`—this automatically updates `adr capabilities --json` AND SARIF `driver.rules`.
   * Implement the rule check in `crates/adrkit-core/src/audit/rules.rs` (or `repo_scan.rs` if it requires walking repo files), wiring it into `run_audit()`.
4. **Verify:**
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
   cargo test --workspace
   ```

---

## Recipe 2: Add a Built-In Archetype (Tier 3)

1. **SDD + BDD:**
   * Document the archetype in [`specs/003-audit-engine.md`](https://github.com/brandon-fox/adrkeep/blob/main/specs/003-audit-engine.md) and add a BDD scenario testing `adr templates show <name>`, `adr propose --type <name>`, and `ADR004` enforcement.
2. **TDD:**
   * Add a `TPL_<NAME>` template constant and `BuiltinArchetype` entry in `crates/adrkit-core/src/templates/builtins.rs` (specify `required_frontmatter`, `max_ttl_days`, and `required_sections`).
   * Update the built-in count assertions in `templates/mod.rs` and `adrkit-mcp/src/lib.rs` unit tests so every built-in renders and reparses cleanly.

---

## Recipe 3: Add a CLI Subcommand + MCP Tool

1. **SDD First:**
   * Update the relevant spec (`specs/*.md`) and JSON Schema (`schemas/*.schema.json`).
   * Ensure `models.rs` types serialize cleanly to that JSON Schema.
2. **BDD Second:**
   * Add executable scenarios under `tests/features/` and implement missing step handlers in `crates/adrkit-cli/tests/bdd.rs`.
3. **TDD Third:**
   * Implement pure domain logic in `crates/adrkit-core` with unit and `proptest` tests.
   * Wire the subcommand in `crates/adrkit-cli/src/main.rs` and register its command entry in `READY_COMMANDS` inside `models.rs` (updating `capabilities` discovery).
   * Expose the matching MCP tool in `crates/adrkit-mcp/src/tools.rs` (`tools_manifest()` + `handle_tool_call()`) — or resources/prompts in `crates/adrkit-mcp/src/resources_prompts.rs` — and add end-to-end JSON-RPC coverage in `crates/adrkit-mcp/src/lib.rs`.
   * Add a contract assertion in `crates/adrkit-cli/tests/sdd_contracts.rs` validating `--json` output against `schemas/*.schema.json`.

---

## Checklist Before Opening a Pull Request

- [ ] No `unsafe` blocks (`#![forbid(unsafe_code)]`), no C `-sys` crates, and `pyproject.toml` `dependencies = []` unchanged.
- [ ] All `--json` responses conform to `schemas/cli-envelope.schema.json`.
- [ ] New public types/functions have `///` Rustdoc comments and pass `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`.
- [ ] New comments or docs under `docs/` outside `docs/adr/` do not contain placeholder `ADR-0042`-style citations that trigger `ADR011` (use `ADR-NNNN` or real repo ADRs `ADR-0001`–`ADR-0004`).
- [ ] `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo run --bin adr -- audit --pre-merge` all pass.
