# Contributing to `adrkeep`

Thank you for considering contributing to `adrkeep`! This guide covers local setup, our strict **SDD -> BDD -> TDD** workflow, codebase orientation, and pull request checks.

## Prerequisites

* **Rust `1.88+`** (`rustfmt` and `clippy` included)
* **`git`** available on `PATH`
* **Python `3.10+`** (optional: only for running `tests/wheel_smoke.py` or previewing the MkDocs documentation site)

## Local Development & Test Commands

```bash
# Format check
cargo fmt --all -- --check

# Clippy lint gate (warnings are errors)
cargo clippy --workspace --all-targets -- -D warnings

# Rustdoc check (broken intra-doc links or warnings fail CI)
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# Run unit tests, proptest properties, SDD contract tests, and executable BDD scenarios
cargo test --workspace

# Dogfood self-audit against docs/adr/ and repository sources
cargo run --bin adr -- audit --pre-merge
```

### Preview Documentation Locally

Documentation tools live in [`docs/requirements.txt`](./docs/requirements.txt) so [`pyproject.toml`](./pyproject.toml) keeps `dependencies = []`:

```bash
python3 -m venv /tmp/adrkeep-docs-venv
/tmp/adrkeep-docs-venv/bin/pip install --only-binary :all: --require-hashes --no-deps -r docs/requirements.txt
/tmp/adrkeep-docs-venv/bin/mkdocs serve
```

---

## Codebase Orientation

`adrkeep` is organized as three `#![forbid(unsafe_code)]` crates:

* [`crates/adrkeep-core`](./crates/adrkeep-core/src/lib.rs) — Pure safe Rust domain engine (configuration, dual Format v1/v2 parser and atomic writer, lifecycle state machine + supersession DAG, 3-tier sandboxed `minijinja` templates, `ADR001`–`ADR011` audit engine & reporters, scoped context engine + search, agent bootstrapper, and hardened `git` CLI wrapper).
* [`crates/adrkeep-mcp`](./crates/adrkeep-mcp/src/lib.rs) — Zero-extra-dependency stdio JSON-RPC 2.0 MCP server (`adrkeep mcp`: 12 tools, `adr://` resources/templates, and prompts).
* [`crates/adrkeep-cli`](./crates/adrkeep-cli/src/main.rs) — Primary `adr` CLI plus thin `pyadr` and `git-adr` sibling launchers and SDD contract tests ([`sdd_contracts.rs`](./crates/adrkeep-cli/tests/sdd_contracts.rs)). Feature tests live in [`tests/bdd/`](./tests/bdd).

For a complete end-to-end command trace, module breakdown, and step-by-step extension recipes, read:

* [Codebase Walkthrough](./docs/contributing/codebase-walkthrough.md)
* [How to Extend `adrkeep`](./docs/contributing/how-to-extend.md)

---

## Mandatory Workflow (`SDD -> BDD -> TDD`)

Per [`AGENTS.md`](./AGENTS.md) and [ADR-0002](./docs/adr/0002-adopt-sdd-bdd-and-tdd-verification-pyramid-from-commit-zero.md):

1. **SDD First:** Propose a behavioral delta in [`openspec/changes/`](./openspec/changes) against the living capability spec in [`openspec/specs/<capability>/spec.md`](./openspec/specs), and update the Draft 2020-12 JSON Schema in [`schemas/`](./schemas) before writing Rust code.
2. **BDD Second:** Add or extend executable Gherkin scenarios in [`tests/features/`](./tests/features) and Python step definitions in [`tests/bdd/steps/`](./tests/bdd/steps) (pytest-bdd, [ADR-0009](./docs/adr/0009-choose-the-feature-test-runner-for-gherkin-scenarios.md)). Run them with `cargo build && python -m pytest tests/bdd`. A scenario filed with the **Behavior scenario (Gherkin)** issue form becomes an OpenSpec change plus a pending test through the [`scenario-from-issue`](./.agents/skills/scenario-from-issue/SKILL.md) skill: the scenario is tagged `@pending @issue-N @req:<capability>/<requirement>` and runs as strict xfail until its steps and behavior exist.
3. **TDD Third:** Write failing unit/`proptest` tests, implement minimal `#![forbid(unsafe_code)]` Rust in `crates/`, and verify all checks pass.

---

## Commit Types and Versions

Releases are cut by release-please from [Conventional Commits](https://www.conventionalcommits.org/). Per [ADR-0019](./docs/adr/0019-prefer-patch-releases-minor-only-for-supported-tier-breaks.md), while on 0.x almost everything is a patch: `feat:` and `fix:` both bump the patch number. Only a breaking change to the supported tier (`type!:` or a `BREAKING CHANGE:` footer) bumps the minor. Experimental and deferred tiers are never breaking.

---

## Non-Negotiable Security & Portability Rules

* Never introduce `unsafe` Rust, `libgit2-sys`, `openssl-sys`, or Python runtime dependencies (`pyproject.toml` `dependencies` MUST remain `[]`).
* Keep `--json` outputs strictly aligned with [`schemas/cli-envelope.schema.json`](./schemas/cli-envelope.schema.json).
* Document significant architectural decisions under [`docs/adr/`](./docs/adr/index.md).
* In comments and Markdown docs outside `docs/adr/`, use `ADR-NNNN` (never fake 4-digit IDs) so `ADR011` code-citation audits stay clean.
