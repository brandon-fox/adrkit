---
status: accepted
date: 2026-12-11
archetype: vendor-eval
owners:
  - "@brandon-fox"
tags:
  - sdd
  - governance
  - agent-native
  - tooling
affects:
  - "openspec/**"
  - "schemas/**"
  - "docs/**"
  - "AGENTS.md"
---

# Evaluate SDD Spec-Management Frameworks and Adopt OpenSpec

## Context

`adrkeep` adopted strict **SDD -> BDD -> TDD** engineering discipline in [ADR-0002](./0002-adopt-sdd-bdd-and-tdd-verification-pyramid-from-commit-zero.md), pairing subsystem specifications (`specs/001..004.md`), Draft 2020-12 JSON Schemas (`schemas/*.schema.json`), executable Gherkin scenarios (`tests/features/*.feature`), and safe Rust crates (`crates/adrkeep-*`). Across Milestones M0–M4 and the `adrkeep` rename ([ADR-0004](./0004-rename-to-adrkeep-and-drop-bare-adr-binary.md)), maintaining specifications across four ad-hoc locations (`docs/PRD.md`, `docs/ERD.md`, `docs/SPEC.md`, and static `specs/001..004.md`) produced recurring drift—documented in GitHub Issue #10:

* **Data-model and config naming drift:** `docs/ERD.md` defines `created_date` for Invariant I5 while `lifecycle/mod.rs` mutates `date`; `ERD.md` and `specs/001-dual-parser.md` specify `draft_xxxx` while `.adr.toml` and `docs/SPEC.md` use `draft-xxxx`.
* **Overstated or stale claims:** `docs/SPEC.md` and `specs/001` claim full MADR 4.x compatibility while omitting `decision-makers`, `consulted`, `informed`, and inline `status: superseded by ADR-0123`; `docs/PRD.md`, `docs/ERD.md`, and `docs/SPEC.md` remain labeled `Draft v0.1` with leftover Python-prototype references (`parser/writer.py`, `python/adrkit_shims`).
* **Schema & spec discrepancies:** `schemas/adr-frontmatter.schema.json` and `schemas/adr-record.schema.json` diverge on `additionalProperties` and field formats; `cli-envelope.schema.json` omits `exit_code` from `required`; and lifecycle/status documents drifted behind implemented M0–M4 milestones.

Meanwhile, GitHub Issue #4 establishes an explicit **reuse-before-rebuilding** spike discipline, and [ADR-0001](./0001-rust-multi-call-binary-and-zero-dependency-maturin-python-wheels.md), [ADR-0003](./0003-agent-native-json-envelope-scoped-guardrails-and-built-in-stdio-mcp-server.md), [ADR-0004](./0004-rename-to-adrkeep-and-drop-bare-adr-binary.md), and `AGENTS.md` enforce strict invariants: `#![forbid(unsafe_code)]`, `< 5 MB` release binary footprint, zero C `-sys` crates, `pyproject.toml` runtime `dependencies = []`, and zero implicit outbound network calls during `adrkeep` execution.

We evaluated existing SDD spec-management frameworks against building native SDD spec management into `adrkeep` using five criteria:

1. **Brownfield Living-Spec Maintenance:** Delta-based updates into canonical living specs rather than sprawling, append-only per-feature document trees.
2. **Antigravity & Multi-Agent Skills Ergonomics:** First-class `.agents/skills/*/SKILL.md` progressive disclosure and clean separation from `AGENTS.md` operational rules.
3. **Brownfield Reconciliation Fit:** Ability to migrate and reconcile `specs/001..004.md` and `docs/{PRD,ERD,SPEC}.md` cleanly without rewriting history.
4. **Clear Boundary With `adrkeep`, JSON Schemas, and BDD:** Complements `docs/adr/` (decisions), `schemas/` (wire contracts), and `tests/features/` (`cucumber-rs`) without duplicating them.
5. **Supply-Chain, Telemetry & Footprint:** Zero contamination of `adrkeep`'s Rust binary budget or zero-dependency Python wheel, MIT/Apache-2.0 licensing, and controllable telemetry.

## Evaluated Alternatives

| Option | Target Fit | Artifact Model | Antigravity / `.agents/skills` | Telemetry & Footprint | Brownfield Migration | Verdict |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **1. OpenSpec (v2.4.x, MIT)** | Brownfield & iterative SDD (Thoughtworks Radar *Trial*) | Living `openspec/specs/<cap>/spec.md` + `openspec/changes/` deltas (`ADDED`/`MODIFIED`/`REMOVED`) | Native `--tools agents` (`.agents/skills/openspec-*/SKILL.md`) and `--tools antigravity` | Standalone binary (no Node required) or npm/Homebrew; opt-out telemetry (`OPENSPEC_TELEMETRY=0`) | High: models capability specs + archived deltas; cleanly replaces `specs/001..004` | **Selected** |
| **2. GitHub Spec Kit (v1.4.x, MIT)** | Greenfield phase-gated SDD (Thoughtworks Radar *Assess*) | `.specify/memory/constitution.md` + per-feature `specs/NNN-*/{spec,plan,tasks,...}.md` | Supported via `--integration agy` (`/speckit-*` skills) | Requires Python 3.11+ & `uv` (`specify-cli`) | Low: per-feature directories perpetuate drift instead of converging into living specs | Rejected |
| **3. LeanSpec (v0.2.x, MIT)** | Lightweight ticket-like Markdown specs | Frontmatter `specs/` (`planned`, `in-progress`, `complete`) + `< 300`-line check | CLI/MCP tools (`@leanspec/cli`, `@leanspec/mcp`) | Node/npm or standalone; ships Kanban web UI & MCP | Medium: models work items rather than capability deltas; overlaps GitHub Issues | Rejected (borrow `< 300`-line rule) |
| **4. Native `adrkeep` (`adrkeep spec ...` in Rust)** | Unified ADR + SDD engine in one binary | `adrkeep spec propose\|apply\|archive\|audit` in `crates/adrkeep-*` | Embedded in `adrkeep init --agents` & `adrkeep mcp` | Expands Rust binary & scope while Issues #6–#8, #10 are open | High control, but high engineering cost | Rejected for v0.1 |
| **5. Repo-Local Convention Only** | Zero external CLI | YAML frontmatter on `specs/NNN-*.md` + `sdd_contracts.rs` | Custom `.agents/skills/sdd/SKILL.md` | Zero external deps | Medium: requires hand-rolling delta/archive/lint workflows | Fallback only |

### Option 1 — OpenSpec (`Fission-AI/OpenSpec` v2.4.x, MIT)

* **Model:** Spec-anchored brownfield architecture (`openspec/config.yaml`, living capability specs under `openspec/specs/<capability>/spec.md` written with RFC 2119 `SHALL`/`MUST` requirements and `#### Scenario:` `WHEN`/`THEN` blocks, and per-change folders under `openspec/changes/<change-id>/{proposal.md,design.md,tasks.md,specs/...}` containing `ADDED`, `MODIFIED`, and `REMOVED` deltas merged atomically into living specs via `openspec archive`).
* **Distribution & Footprint:** Distributed as standalone prebuilt binaries (requiring no Node.js runtime) as well as npm (`@fission-ai/openspec`, Node >= 22.20), Homebrew, and Nix. Using the standalone SHA-256-verified CLI in dev/CI adds zero crates to `Cargo.toml` and preserves `pyproject.toml` `dependencies = []`. Governance constraint: OpenSpec emits anonymous command-name/version telemetry by default (auto-disabled in CI); repository scripts, dev setup docs, and CI must explicitly export `OPENSPEC_TELEMETRY=0` and `DO_NOT_TRACK=1`.
* **Agent Skills Fit:** Supports both `--tools antigravity` (`.agent/skills/`) and the vendor-neutral `--tools agents` target (`.agents/skills/openspec-*/SKILL.md`). Selecting `--tools agents --scope project` places OpenSpec skills alongside `adrkeep`'s existing `.agents/skills/adr/SKILL.md` for Antigravity, Codex, and Zed progressive disclosure without generating legacy `.agent/workflows/` files or injecting managed marker blocks into `AGENTS.md`.

### Option 2 — GitHub Spec Kit (`github/spec-kit` / `specify-cli` v1.4.x, MIT)

* **Model:** Centers on a repository `.specify/memory/constitution.md` and a 9-step skill pipeline (`/speckit-constitution`, `/speckit-specify`, `/speckit-clarify`, `/speckit-plan`, `/speckit-checklist`, `/speckit-tasks`, `/speckit-analyze`, `/speckit-implement`, `/speckit-converge`) with `--integration agy` support.
* **Why not selected:** Produces dense per-feature folders (`specs/NNN-feature/{spec,plan,research,data-model,tasks}.md`) tailored for greenfield builds rather than merging deltas back into persistent capability specs—recreating the exact multi-file brownfield drift `adrkeep` already suffers. Its 9-phase workflow introduces heavy ceremony and prompt bloat for focused Milestones M4–M5, and requires Python 3.11+ plus `uv`.

### Option 3 — LeanSpec (`codervisor/lean-spec`, `@leanspec/cli` & `@leanspec/mcp` v0.2.x, MIT)

* **Model:** Frontmatter-driven Markdown specs under `specs/` (`status: draft|planned|in-progress|complete|archived`), `< 300`-line context-economy validation (`leanspec validate`), `leanspec backfill`, Kanban web UI, and an MCP server.
* **Why not selected (while adopting its `< 300`-line heuristic):** Models specs primarily as work-item/ticket states that duplicate GitHub Issues (#4–#10) rather than living behavioral capability contracts updated through delta archives, and has weaker vendor-neutral `.agents/skills/` workflow conventions than OpenSpec.

### Option 4 — Build Native SDD Spec Management into `adrkeep` (`adrkeep spec ...` in Rust)

* **Model:** Implement `adrkeep spec propose|apply|archive|validate|context` directly inside `crates/adrkeep-core`, `crates/adrkeep-cli`, and `crates/adrkeep-mcp`.
* **Why rejected for v0.1:** Directly violates Issue #4's build-vs-reuse discipline: spec management does not require `< 5 ms` `pre-commit` cold starts or Python-wheel distribution inside consumer repos, and rebuilding OpenSpec's delta-merge/validation/skill generator in Rust would delay open P0/P1 ADR hardening issues (#6–#8, #10) and add maintenance surface to our `< 5 MB` binary. `adrkeep` should remain laser-focused on immutable architectural decision records (`docs/adr/`) and `do_not_follow` guardrails; native spec commands can be reconsidered post-v0.1 only if multi-repo fleet governance requires unified SARIF spec+ADR auditing.

### Option 5 — Custom Repo-Local Convention Only

* **Model:** Add `schemas/sdd-spec.schema.json`, custom YAML frontmatter on `specs/NNN-*.md`, a hand-written `.agents/skills/sdd/SKILL.md`, and Rust checks in `sdd_contracts.rs`.
* **Why fallback only:** Keeps CI completely free of external tools, but forces `adrkeep` maintainers to hand-author and maintain delta-spec templates, archive merging rules, scenario linters, and multi-agent skill definitions that OpenSpec already provides and tests upstream.

## Decision

Adopt **Option 1 (OpenSpec v2.4+)** alongside `adrkeep` (`docs/adr/`), Draft 2020-12 JSON Schemas (`schemas/`), and `cucumber-rs` BDD suites (`tests/features/`). Phase 1 OpenSpec wiring is active: `openspec/config.yaml`, five reconciled living capability specs in `openspec/specs/`, vendor-neutral skills under `.agents/skills/openspec-*`, and strict CI validation (`openspec validate --all --strict`) are checked into the repository.

### 4-Layer Single-Source-of-Truth Artifact Boundary

1. **`docs/adr/` (`adrkeep`) — Architectural "Why":** Immutable architectural choices, rejected alternatives, supersession DAG, `affects:` scope globs, and `do_not_follow` agent guardrails.
2. **`openspec/specs/<capability>/spec.md` & `openspec/changes/` (OpenSpec) — Behavioral "What":** Living capability specifications (targeted under 300 lines each per LeanSpec's context-economy principle) modified exclusively through `openspec/changes/<change-id>/` delta specs (`ADDED`/`MODIFIED`/`REMOVED`) and merged on completion via `/openspec-archive-change`.
3. **`schemas/*.schema.json` (`sdd_contracts.rs`) — Wire Contracts:** Machine-verified Draft 2020-12 JSON Schemas enforcing CLI `--json`, SARIF, and MCP payloads.
4. **`tests/features/*.feature` (`cucumber-rs`) — Executable BDD:** Gherkin acceptance scenarios directly traceable from OpenSpec `#### Scenario:` requirements.

### Phase 1 Rollout Implementation

1. **Agent Skills & `AGENTS.md` Integration:**
   * Initialized OpenSpec in-repo with vendor-neutral `.agents/skills/` delivery (`openspec init --tools agents --profile core --scope project`) so `.agents/skills/openspec-*/SKILL.md` sits cleanly beside `.agents/skills/adr/SKILL.md` for Antigravity, Codex, and Zed without `.agent/workflows/` sprawl. (Note: `ADR010`'s `WalkBuilder` currently skips hidden directories by default, so `.agents/**` is excluded from `affects:` until dot-directory globbing is supported in `repo_scan.rs`.)
   * Updated `AGENTS.md` and `.agents/skills/adr/SKILL.md` with an unambiguous routing contract: architectural trade-offs and reversals go through `adrkeep propose` (`docs/adr/`); behavioral or schema changes follow `/openspec-propose` (`openspec/changes/`) + `schemas/` -> `tests/features/*.feature` -> `#![forbid(unsafe_code)]` Rust -> `openspec validate` -> `/openspec-archive-change`.
   * Exported `OPENSPEC_TELEMETRY=0` and `DO_NOT_TRACK=1` in CI and contributor documentation.
2. **Brownfield Migration & Reconciliation (`specs/` + `docs/{PRD,ERD,SPEC}.md`, Resolving Issue #10 Drift):**
   * Reconciled `specs/001..004.md` against actual M0–M4 `adrkeep` code and Issue #10 findings (`created_date` vs `date`, `draft-xxxx` config naming, MADR 4.0 field parity scope, and shipped M4 `context`/MCP/bootstrap behavior) into five concise living capability specs: `openspec/specs/{dual-parser,lifecycle-graph,templates-and-audit,agent-context-mcp,packaging-and-compat}/spec.md`.
   * Retired `specs/001..004.md` in the same commit that updates `ADR-0002`, `ADR-0004`, and `ADR-0005` `affects:` globs to `openspec/**` so `adrkeep audit` rule `ADR010` never reports dead globs, and updated `ADR011` source scanning in `repo_scan.rs` to exclude `openspec/`.
   * Marked `docs/PRD.md` and `docs/ERD.md` as historical v0.1 baseline records (removing stale `Draft v0.1` and Python-prototype artifacts) and condensed `docs/SPEC.md` into an Architecture Overview linking to `openspec/specs/` and `schemas/` as the normative sources of truth.
3. **CI Enforcement:**
   * Added SHA-256-verified standalone `openspec validate --all --strict` (with `OPENSPEC_TELEMETRY=0`) alongside `cargo fmt`, `cargo clippy`, `cargo test --workspace`, and `adrkeep audit --pre-merge --deny-warnings` in `.github/workflows/ci.yml`.

## Consequences

* **Good:** Eliminates four-way specification drift (`PRD.md` / `ERD.md` / `SPEC.md` / `specs/*.md`) by giving behavioral requirements one living home (`openspec/specs/`) updated through explicit change deltas.
* **Good:** Preserves `adrkeep`'s `< 5 MB` `#![forbid(unsafe_code)]` Rust binary footprint, zero C `-sys` crates, and zero-dependency `maturin` Python wheels (`dependencies = []`) while honoring Issue #4's OSS-reuse principle.
* **Good:** Integrates natively with Antigravity and multi-agent coding assistants via `.agents/skills/` progressive disclosure and concise `AGENTS.md` workflow routing.
* **Trade-off & Mitigation:** Adds a standalone `openspec` CLI binary step to CI (`openspec validate --all --strict`); mitigate supply-chain and telemetry concerns by pinning the `v2.4.0` release SHA-256 checksum, running offline in CI with `OPENSPEC_TELEMETRY=0`, and requiring zero Node.js installation via the standalone binary.
* **Lock-In Exit Strategy:** All OpenSpec artifacts (`openspec/config.yaml`, `openspec/specs/**/spec.md`, `openspec/changes/archive/**`) are plain CommonMark and YAML checked into Git. Removing OpenSpec later requires deleting `openspec/config.yaml` and `.agents/skills/openspec-*` with zero data loss or schema conversion.
