# Agent Instructions (`adrkeep`)

This repository builds **`adrkeep`** using strict **SDD -> BDD -> TDD** engineering discipline, pairing `adrkeep` (`docs/adr/`) with **OpenSpec** (`openspec/`) per [ADR-0005](./docs/adr/0005-evaluate-sdd-spec-management-frameworks-and-adopt-openspec.md).

## Artifact Routing Boundary

* **Architectural decisions ("why") -> `docs/adr/`** via `.agents/skills/adr/SKILL.md` (`adrkeep capabilities --json`, `adrkeep context <paths...> --json`, `adrkeep propose`, `adrkeep audit --pre-merge`). Never apply decisions marked `rejected`, `deprecated`, or `superseded`. Change ADRs only through the `adrkeep` lifecycle commands (hand-edit only the body of a `proposed` draft, never `index.md` or an accepted ADR), and run `accept`/`supersede` only on the user's explicit instruction; a failing `ADR006` is not a reason to accept.
* **Behavioral capability specs & deltas ("what") -> `openspec/`** via `.agents/skills/openspec-*/SKILL.md` (`/openspec-propose`, `/openspec-apply-change`, `/openspec-archive-change`). Customize OpenSpec workflow guidance in `openspec/config.yaml`, not by editing generated `openspec-*` skill files.
* **Telemetry opt-out:** Always set `OPENSPEC_TELEMETRY=0` and `DO_NOT_TRACK=1` when running `openspec` commands.

## Mandatory Workflow for Every Feature

1. **SDD First:** Propose or update behavioral delta specs in `openspec/changes/` against `openspec/specs/<capability>/spec.md`, update Draft 2020-12 contracts in `schemas/*.schema.json`, and validate specs before writing Rust code:
   ```bash
   OPENSPEC_TELEMETRY=0 DO_NOT_TRACK=1 openspec validate --all --strict
   ```
2. **BDD Second:** Author or extend executable Gherkin scenarios in `tests/features/*.feature`, with Python step definitions in `tests/bdd/steps/` (pytest-bdd, black box against the binary; ADR-0009). A Gherkin issue (the "Behavior scenario" form) becomes an OpenSpec change plus a `@pending` scenario via `.agents/skills/scenario-from-issue/SKILL.md`.
3. **TDD Third:** Write failing unit/property tests, implement minimal `#![forbid(unsafe_code)]` Rust in `crates/adrkeep-*`, archive completed OpenSpec deltas (`/openspec-archive-change`), and verify all checks pass:
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   python -m pytest tests/bdd   # after: pip install --require-hashes --no-deps -r tests/bdd/requirements.txt
   cargo run -q -p adrkeep-cli --bin adrkeep -- audit --pre-merge --deny-warnings --format json
   OPENSPEC_TELEMETRY=0 DO_NOT_TRACK=1 openspec validate --all --strict
   ```
4. **Security & Portability Invariants:**
   * Never introduce `unsafe` Rust, `libgit2-sys`, `openssl-sys`, or Python runtime dependencies (`pyproject.toml` `dependencies` MUST remain `[]`).
   * Keep CLI `--json` responses strictly aligned with `schemas/cli-envelope.schema.json`.
   * Keep architectural decisions documented under `docs/adr/` and living capability specs concise (`< 300` lines each) under `openspec/specs/`.

## Local Quality Gates (before every commit and push)

Sonar and review bots flag what hooks can catch first, so do not leave them to CI.

* One-time: `pre-commit install` (installs pre-commit and pre-push hooks; `pip install pre-commit` or `mise`).
* Commit: shellcheck (with `[[` over `[`), zizmor on workflows, ruff on Python, whitespace/YAML/TOML/JSON hygiene. Run `pre-commit run --all-files` after touching `scripts/`, `tests/`, or `.github/`.
* Push: `cargo fmt --check` and `cargo clippy -D warnings`.
* Fix every finding rather than suppress it, including open Sonar findings on your PR before it merges.
* Workflow jobs are tested by `tests/ci/` (see ADR-0012/0016): run `python3 -m unittest discover tests/ci` after changing `.github/workflows/`, `.github/rulesets/`, or `scripts/ci_changes.py`.

## Commit Types and Versioning (ADR-0019)

release-please reads commit types. While on 0.x, prefer patches:

* `feat:` (new commands, flags, additive `--json` fields) and `fix:` release as a patch. `docs:`, `ci:`, `test:`, `chore:`, `refactor:`, `build:` do not release.
* Use `type!:` or a `BREAKING CHANGE:` footer (minor bump) only for a breaking change to the supported tier in [ADR-0008](./docs/adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md): removed or renamed command/flag, changed exit codes, changed or removed `--json` field, a config or ADR file format change needing user action, or a dropped platform.
* Changes to experimental or deferred tiers are never breaking; use plain `feat:` or `fix:`.
* Never hand-pick a version. A deliberate milestone minor or 1.0 uses a `Release-As: x.y.z` footer, only when Brandon asks.
