# How to Extend `adrkeep`

This guide shows how to add common capabilities while honoring `adrkeep`'s **SDD -> BDD -> TDD** workflow (`ADR-0002`).

---

## Recipe 1: Add a New Governance Audit Rule

Suppose you want to introduce `ADR012`:

1. **SDD First:**
   * Document `ADR012`, its default severity, grandfathering behavior, and remediation hint in [`openspec/specs/templates-and-audit/spec.md`](https://github.com/brandon-fox/adrkeep/blob/main/openspec/specs/templates-and-audit/spec.md) (via an `openspec/changes/` delta).
2. **BDD Second:**
   * Add a scenario in [`tests/features/m3_templates_and_reporters.feature`](https://github.com/brandon-fox/adrkeep/blob/main/tests/features/m3_templates_and_reporters.feature) (or a dedicated `.feature` file) exercising `--format json` and `--format github`.
   * Re-use or extend step definitions in [`crates/adrkeep-cli/tests/bdd.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-cli/tests/bdd.rs).
3. **TDD Third:**
   * Add a failing unit test in `crates/adrkeep-core/src/audit/mod.rs` (or `rules.rs`).
   * Register `ADR012` in `AUDIT_RULES` inside `crates/adrkeep-core/src/models.rs`—this automatically updates `adrkeep capabilities --json` (and the deferred SARIF reporter's `driver.rules`).
   * Implement the rule check in `crates/adrkeep-core/src/audit/rules.rs` (or `repo_scan.rs` if it requires walking repo files), wiring it into `run_audit()`.
4. **Verify:**
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
   cargo test --workspace
   ```

---

## Recipe 2: Add a Built-In Archetype (Tier 3)

!!! note
    Per [ADR-0008](../adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md), new archetypes are deferred until a user asks for one. Open an issue before starting this recipe.

1. **SDD + BDD:**
   * Document the archetype in [`openspec/specs/templates-and-audit/spec.md`](https://github.com/brandon-fox/adrkeep/blob/main/openspec/specs/templates-and-audit/spec.md) (via an `openspec/changes/` delta) and add a BDD scenario testing `adrkeep templates show <name>`, `adrkeep propose --type <name>`, and `ADR004` enforcement.
2. **TDD:**
   * Add a `TPL_<NAME>` template constant and `BuiltinArchetype` entry in `crates/adrkeep-core/src/templates/builtins.rs` (specify `required_frontmatter`, `max_ttl_days`, and `required_sections`).
   * Update the built-in count assertions in `templates/mod.rs` and `adrkeep-mcp/src/lib.rs` unit tests so every built-in renders and reparses cleanly.

---

## Recipe 3: Add a CLI Subcommand + MCP Tool

1. **SDD First:**
   * Update the relevant spec (`openspec/specs/<capability>/spec.md`, via an `openspec/changes/` delta) and JSON Schema (`schemas/*.schema.json`).
   * Ensure `models.rs` types serialize cleanly to that JSON Schema.
2. **BDD Second:**
   * Add executable scenarios under `tests/features/` and implement missing step handlers in `crates/adrkeep-cli/tests/bdd.rs`.
3. **TDD Third:**
   * Implement pure domain logic in `crates/adrkeep-core` with unit and `proptest` tests.
   * Wire the subcommand in `crates/adrkeep-cli/src/main.rs` and register its command entry in `READY_COMMANDS` inside `models.rs` (updating `capabilities` discovery).
   * Expose the matching MCP tool in `crates/adrkeep-mcp/src/tools.rs` (`tools_manifest()` + `handle_tool_call()`) — or resources/prompts in `crates/adrkeep-mcp/src/resources_prompts.rs` — and add end-to-end JSON-RPC coverage in `crates/adrkeep-mcp/src/lib.rs`.
   * Add a contract assertion in `crates/adrkeep-cli/tests/sdd_contracts.rs` validating `--json` output against `schemas/*.schema.json`.
   * Regenerate the CLI reference: `UPDATE_DOCS=1 cargo test -p adrkeep-cli --test cli_reference`.

---

## Checklist Before Opening a Pull Request

- [ ] No `unsafe` blocks (`#![forbid(unsafe_code)]`), no C `-sys` crates, and `pyproject.toml` `dependencies = []` unchanged.
- [ ] All `--json` responses conform to `schemas/cli-envelope.schema.json`.
- [ ] New public types/functions have `///` Rustdoc comments and pass `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`.
- [ ] New comments or docs under `docs/` outside `docs/adr/` do not contain placeholder `ADR-0042`-style citations that trigger `ADR011` (use `ADR-NNNN` or real repo ADRs `ADR-0001`–`ADR-0008`).
- [ ] `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo run -q -p adrkeep-cli --bin adrkeep -- audit --pre-merge --deny-warnings` all pass.
