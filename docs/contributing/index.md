# Contributing to `adrkeep`

Welcome! Whether you are fixing a parser edge case, extending audit rules, improving documentation, or adding a new MCP tool, this page explains how to set up your environment and follow `adrkeep`'s engineering workflow.

## Prerequisites

* **Rust `1.88+`** with `rustfmt` and `clippy` components
* **`git`** available on `PATH`
* **Python `3.10+`** (only needed for building/testing local `maturin` wheels or previewing the MkDocs site)

## Quick Local Verification Commands

Run the exact workspace checks enforced in CI before opening a pull request:

```bash
# 1. Check formatting
cargo fmt --all -- --check

# 2. Enforce zero clippy warnings across all targets
cargo clippy --workspace --all-targets -- -D warnings

# 3. Verify Rustdoc builds cleanly without broken links or warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# 4. Run unit tests, proptest properties and SDD schema contracts
cargo test --workspace

# 5. Run the Gherkin feature tests against the debug binary (Python 3.12+, ADR-0009)
python -m pip install --require-hashes --no-deps -r tests/bdd/requirements.txt
python -m pytest tests/bdd

# 6. Dogfood self-audit against docs/adr/ and repository sources
cargo run -q -p adrkeep-cli --bin adrkeep -- audit --pre-merge --deny-warnings
```

### Optional Checks (Wheels & Docs Site)

```bash
# Preview the MkDocs Material site locally (installs into a separate venv, never pyproject.toml)
python3 -m venv /tmp/adrkeep-docs-venv
/tmp/adrkeep-docs-venv/bin/pip install --only-binary :all: --require-hashes --no-deps -r docs/requirements.txt
/tmp/adrkeep-docs-venv/bin/mkdocs serve

# Build and smoke-test the zero-dependency Python wheel
maturin build --release --out dist
python3 tests/wheel_smoke.py ./dist/adrkeep-*.whl
```

### Docs That Derive From Code

Each fact in the docs has one owner, and `cargo test --workspace` fails when the docs drift from it:

* **CLI reference** ([`docs/reference/cli.md`](../reference/cli.md)) is generated from `adrkeep --help`. After changing a command or flag, regenerate it with `UPDATE_DOCS=1 cargo test -p adrkeep-cli --test cli_reference`.
* **Command examples:** every `console` block under `docs/` is executed by `crates/adrkeep-cli/tests/docs_examples.rs` (trycmd), page by page in a fresh directory. Use `[..]` for values that change between runs. Fence purely illustrative commands as `bash` instead.
* **Schemas and pre-commit hooks** are included from `schemas/` and `.pre-commit-hooks.yaml` with `--8<--` snippets at site build time, never copied.
* **Version pins** in docs carry `# x-release-please-version` and are bumped by release-please.

---

## Mandatory SDD -> BDD -> TDD Workflow

As required by [`AGENTS.md`](https://github.com/brandon-fox/adrkeep/blob/main/AGENTS.md) and [`ADR-0002`](../adr/0002-adopt-sdd-bdd-and-tdd-verification-pyramid-from-commit-zero.md), every feature moves through three layers in order:

```mermaid
flowchart LR
    SDD["1. SDD: Specs & Schemas<br/>openspec/specs + schemas/*.json"] --> BDD["2. BDD: Gherkin Scenarios<br/>tests/features/*.feature + tests/bdd/steps"]
    BDD --> TDD["3. TDD: Safe Rust & Unit/Proptests<br/>crates/*/src/*.rs"]
    TDD --> Gate["4. CI Gate<br/>fmt + clippy + doc + test + audit"]
```

1. **SDD First:** Update or add the relevant capability specification in [`openspec/specs/`](https://github.com/brandon-fox/adrkeep/tree/main/openspec/specs) (via an `openspec/changes/` delta) and Draft 2020-12 JSON Schema in [`schemas/`](https://github.com/brandon-fox/adrkeep/tree/main/schemas) before writing Rust implementation code.
2. **BDD Second:** Author or extend executable Gherkin scenarios in [`tests/features/`](https://github.com/brandon-fox/adrkeep/tree/main/tests/features) and Python step definitions in [`tests/bdd/steps/`](https://github.com/brandon-fox/adrkeep/tree/main/tests/bdd/steps).
3. **TDD Third:** Write failing unit/property tests (`proptest`), implement minimal `#![forbid(unsafe_code)]` Rust in `crates/`, and verify all checks pass.

---

## Non-Negotiable Security & Portability Invariants

* **Zero `unsafe` Rust:** `[workspace.lints.rust] unsafe_code = "forbid"` is set at the workspace root and `#![forbid(unsafe_code)]` appears at every crate root.
* **Zero C `-sys` Bindings:** Never introduce `libgit2-sys`, `openssl-sys`, or native C libraries (enforced via [`deny.toml`](https://github.com/brandon-fox/adrkeep/blob/main/deny.toml)).
* **Zero Python Runtime Dependencies:** `dependencies = []` in [`pyproject.toml`](https://github.com/brandon-fox/adrkeep/blob/main/pyproject.toml) must remain empty.
* **Strict CLI JSON Contracts:** Keep `--json` outputs aligned with [`cli-envelope.schema.json`](https://github.com/brandon-fox/adrkeep/blob/main/schemas/cli-envelope.schema.json).
* **Documented Architecture:** Significant architectural changes require an accepted ADR in [`docs/adr/`](../adr/index.md).

---

## Next Reading for Contributors

* [Codebase Walkthrough](codebase-walkthrough.md) — Understand all three crates, module boundaries, invariants `I1`–`I6`, and end-to-end execution flow.
* [How to Extend `adrkeep`](how-to-extend.md) — Step-by-step recipes for adding audit rules, archetypes, CLI subcommands, and MCP tools.
