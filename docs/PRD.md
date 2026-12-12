# Product Requirements Document (PRD): `adrkeep`

**Status:** Baseline v0.1 Charter (Normative Living Specs in [openspec/specs/](https://github.com/brandon-fox/adrkeep/tree/main/openspec/specs/))  
**Target Stack:** Rust static multi-call binary + zero-dependency `maturin` Python wheels (`py3-none-<platform>.whl`, Python 3.10–3.15+ & polyglot)  
**Companion Documents:**
* Technical Architecture Overview: [SPEC.md](./SPEC.md)
* Entity-Relationship Model & JSON Schemas: [ERD.md](./ERD.md)
* Living Capability Specifications: [openspec/specs/](https://github.com/brandon-fox/adrkeep/tree/main/openspec/specs/)
* Architecture Decision Records: [docs/adr/index.md](./adr/index.md)

> **Note:** `adrkeep` is governed by **SDD -> BDD -> TDD**. This PRD captures the v0.1 product baseline; authoritative behavioral requirements live in [`openspec/specs/`](https://github.com/brandon-fox/adrkeep/tree/main/openspec/specs/) (per [ADR-0005](./adr/0005-evaluate-sdd-spec-management-frameworks-and-adopt-openspec.md)), wire contracts in [`schemas/`](https://github.com/brandon-fox/adrkeep/tree/main/schemas/), and architectural decisions in [`docs/adr/`](./adr/index.md).

> **Important, v0.1 scope cut:** [ADR-0008](./adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md) narrows the first release to the `pyadr` replacement core. FR-05 agent features are experimental. SARIF and fleet reporting (FR-04), FR-07 and FR-08 are deferred past v0.1.

---

## 1. Product Vision & Problem Statement

### Why `pyadr` Fails Multi-Repository Organizations

Engineering organizations running `opinionated-digital-center/pyadr` across many repositories face four compounding blockers:

1. **Python 3.12+ Upgrade Blocker:** `pyadr` (`0.19.0` / `0.20.0`, stalled since 2022) caps dependencies at `python = "^3.8.1, <3.12"`, blocking service upgrades to Python 3.12, 3.13, and 3.14+.
2. **Vulnerability & Dependency Lockfile Churn:** `pyadr` drags `GitPython` (historically impacted by RCE and path-traversal CVEs), `cleo ^0.8.1` (a pre-1.0 CLI library that causes resolver collisions in Poetry/`uv`), `loguru`, and `python-slugify` into every consuming repository's lockfile—multiplying Dependabot/Snyk alerts across dozens of repos.
3. **Unfinished Lifecycle & Fragile Parsing:** `deprecate`, `supersede`, and `git adr commit` were never implemented. Its line-stream parser requires rigid MADR 2.1.2 header ordering (`# Title`, `* Status:`, `* Date:`), fails on YAML frontmatter, and contains unresolved bugs around `proposed` records in `toc` and `check-adr-repo`.
4. **Zero Governance Extensibility & Agent Hazard:** `pyadr` supports only one static `template.md`, provides no schema/staleness/code-drift auditing, and exposes no structured context query layer. When AI coding agents inspect `docs/adr/` directly, they routinely waste context tokens and **mistakenly follow `rejected` or `superseded` decisions**.

### Product Vision

Build **`adrkeep`**: a portable, zero-Python-dependency Rust CLI and embedded MCP server packaged as both standalone static binaries and `py3-none-<platform>.whl` Python wheels via `maturin`. From day one, `adrkeep` delivers sub-10ms execution, drop-in `pyadr`/`git-adr` CLI compatibility, schema-validated multi-repo templates, repo/fleet governance audits, and deterministic agent-native tooling.

---

## 2. First-Class Personas & Jobs-To-Be-Done

### Persona P1: Autonomous Coding & PR Review Agents (IDE, CLI, CI Bots)
* **Context:** Operates headless without a human TTY; pays real token and latency budgets per tool invocation; must never hang on `$EDITOR` or interactive prompts.
* **Jobs-To-Be-Done:**
  * Discover CLI/MCP contracts dynamically (`adrkeep capabilities --json`) without guessing flags.
  * Retrieve *only* active `accepted` decisions governing modified files or git diffs in `< 5 ms` within a configurable token budget.
  * Receive explicit **`do_not_follow` negative guardrails** whenever a touched path matches a `superseded`, `deprecated`, or `rejected` ADR.
  * Propose schema-compliant ADRs non-interactively (`--from-json`) and self-correct validation errors from line-numbered JSON diagnostics.

### Persona P2: Service & Product Engineers (Python 3.12+ & Polyglot Repos)
* **Context:** Works across Python, Go, TypeScript, and Terraform repos using `pre-commit`, `uvx`, `pip`, or CI runners.
* **Jobs-To-Be-Done:**
  * Swap out `pyadr` with zero flag-day rewrites of `.adr` configs, MADR 2.1.2 history, or CI `pyadr` / `git adr` invocations.
  * Eliminate `poetry.lock` / `uv.lock` conflicts and Python interpreter upgrades breaking ADR hooks.
  * Avoid parallel PR filename collisions via `XXXX-<slug>.md` drafts promoted atomically to sequential IDs on acceptance.

### Persona P3: Staff Architects, AppSec & Platform Governance Leads
* **Context:** Governs architectural standards, security waivers, and compliance across 20–500+ repositories.
* **Jobs-To-Be-Done:**
  * Publish centralized organization template packs with declarative schemas (e.g., `security-waiver` requiring `owners`, non-empty `affects:` globs, and a bounded `review_after` TTL).
  * Roll out strict CI audits (`ADR001`–`ADR011`) via grandfathering watermarks so 4-year-old legacy ADRs never break builds while new decisions are strictly verified.
  * Aggregate SARIF v2.1.0 and JSON compliance reports across the entire repository fleet.

---

## 3. Functional Requirements Matrix

| ID | Priority | Capability Area | Functional Requirement | Acceptance Criteria |
| :--- | :--- | :--- | :--- | :--- |
| **FR-01** | **P0** | **Full ADR Lifecycle** | Support `init`, `propose` (`XXXX-` draft or `NNNN-` sequential), `accept`, `reject`, `deprecate`, atomic bidirectional `supersede`, `index`/`toc`, `sync`, and `migrate`. | `supersede` atomically updates both source and target records, validates DAG acyclicity, and blocks transitions out of terminal states (`rejected`, `deprecated`, `superseded`). `index` renders `proposed` records cleanly and generates an optional Mermaid lineage graph. |
| **FR-02** | **P0** | **Drop-In `pyadr` & `git-adr` Compatibility** | Dispatch `adrkeep`, `pyadr`, and `git-adr` commands from one static binary via `argv[0]` inspection and wheel console scripts; read `.adr` INI, `pyproject.toml`, `.adr.toml`, and `git config`. | Existing `pyadr` repos pass `pyadr check-adr-repo`, `pyadr toc`, `pyadr new`, `pyadr accept`, `pyadr reject`, `git adr pre-merge-checks`, and `git adr helper` unchanged; Format v1 files preserve MADR 2.1.2 layout during updates. |
| **FR-03** | **P0** | **Sandboxed Templates & Archetypes** | Render templates via `minijinja` sandbox with 3-tier precedence: repo `.templates/` -> pinned org pack -> 6 built-in archetypes (`default`, `legacy-madr2`, `security-waiver`, `data-contract`, `vendor-eval`, `rfc-lite`). | Each archetype supports an optional `schema.yaml` enforcing required frontmatter keys, types, `max_ttl_days`, required `##` sections, and forbidden boilerplate tokens. |
| **FR-04** | **P0** | **Repo & Fleet Audit Engine** | Static rule engine (`ADR001`–`ADR011`) checking duplicate IDs, slug drift, metadata, schema conformance, placeholders, unmerged `proposed` drafts, stale drafts, expired `review_after` waivers, broken/cyclic links, dead `affects` globs, and stale `ADR-NNNN` code citations. | Emits `text`, `json`, `sarif` (v2.1.0), and `github` workflow annotations with exact `file`, `line_start`, `line_end`, and remediation hints; honors `enforce_strict_after_id` and `enforce_strict_after_date`. |
| **FR-05** | **P0** | **Agent-Native Interface** | Universal `--json` envelope (`schema_version`, `ok`, `command`, `data`, `diagnostics`), TTY-aware `--non-interactive` auto-detection, `adrkeep capabilities --json`, token-budgeted `adrkeep context`, built-in stdio `adrkeep mcp`, and `adrkeep init --agents`. | `adrkeep context --diff` excludes `rejected`/`deprecated`/`superseded` from `active_decisions` while emitting explicit `do_not_follow` entries. `adrkeep mcp` serves JSON-RPC 2.0 Tools, Resources, and Prompts over stdio with zero network I/O. |
| **FR-06** | **P1** | **Portable Multi-Channel Packaging** | Distribute standalone static binaries (Linux musl, macOS, Windows) and `maturin` Python wheels (`py3-none-<platform>.whl` with `dependencies = []`). | Clean `pip install` inside Python 3.12+ installs zero third-party Python packages; `adrkeep`, `pyadr`, and `git-adr` execute in `< 5 ms`. Repo includes `.pre-commit-hooks.yaml` and reusable CI definitions. |
| **FR-07** | **P1** | **Safe Legacy Migration** | `adrkeep migrate --to-v2 [--dry-run]` converts Format v1 MADR 2.1.2 files into Format v2 YAML frontmatter records cleanly. | Preserves title, status, date, deciders, and full Markdown body; `--dry-run` reports exact unified diffs without touching disk. |
| **FR-08** | **P2** | **Fleet Scorecard Aggregation** | `adrkeep fleet-summarize <reports...>` aggregates JSON audit payloads across multiple repositories into org-wide compliance metrics. | Outputs summary counts of active vs. expired waivers, stale drafts, and adoption rates per repo in JSON or Markdown. |

---

## 4. Non-Functional Requirements & Strict SLOs

| Category | Metric / Requirement | Target SLO | Verification Method |
| :--- | :--- | :--- | :--- |
| **Cold-Start Latency** | `adrkeep --version` / `adrkeep capabilities --json` | **`< 3 ms`** p99 | Criterion benchmark + CI hygiene test |
| **Agent Query Latency** | `adrkeep context` across 200 ADRs | **`< 5 ms`** p99 | Criterion benchmark on synthetic 200-ADR repo |
| **Full Repo Audit Latency** | `adrkeep audit` (200 ADRs + 50k-LOC code & glob scan) | **`< 25 ms`** p99 (`< 8 ms` ADR-only) | `ignore` parallel tree walk benchmark |
| **Binary Footprint** | Stripped release binary (`lto = true`, `strip = true`) | **`< 5 MB`** | CI artifact size gate on Linux/macOS/Windows |
| **Python Portability** | Wheel ABI compatibility | **`py3-none-<platform>`** (Python 3.10–3.15+, PyPy, free-threaded) | Clean `venv` matrix test on Python 3.12+ |
| **Polyglot Portability** | Execution without Python installed | **100% standalone native binary** | Container test on `scratch` / `alpine` without Python |
| **Memory & Supply-Chain Safety** | Unsafe Rust / C libraries / Python deps | `#![forbid(unsafe_code)]`, **0 C `-sys` crates**, **0 Python deps** | Compiler lint + `cargo-deny` + `cargo-audit` + wheel `METADATA` check |
| **Offline Determinism & Cost** | Network calls during normal commands (`propose`, `audit`, `context`, `mcp`) | **0 outbound network calls**; **\$0** runtime cost | Strace/sandbox offline execution test |
| **Diagnostic Precision** | Exact file/line locations for SARIF and agents | **1-indexed `line_start` / `line_end`** via byte-offset mapping | `pulldown-cmark` span unit + snapshot tests |

---

## 5. Mandatory Development Methodology: SDD + BDD + TDD

`adrkeep` enforces a strict three-stage quality pipeline from commit 0; no production feature is merged without all three layers passing:

1. **SDD (Spec-Driven Development) — Contract First:**
   * Behavioral specifications (`openspec/specs/<capability>/spec.md`, evolved via `openspec/changes/` deltas) and machine-readable Draft 2020-12 JSON Schemas (`schemas/*.schema.json`) are authored and reviewed *before* Rust module implementation.
   * Automated contract tests validate every `--json`, `--format sarif`, and `adrkeep mcp` JSON-RPC payload directly against `schemas/*.schema.json`, while `openspec validate --all --strict` gates specification integrity in CI.
   * The repository dogfoods itself: architectural decisions for `adrkeep` live in `docs/adr/` and are gated by `adrkeep`'s own CI audit.
2. **BDD (Behavior-Driven Development) — Executable Behavior First:**
   * All user-facing CLI workflows, `pyadr`/`git-adr` compatibility guarantees, audit rules, and agent context behaviors are specified in Gherkin `.feature` files under `tests/features/` and executed by pytest-bdd against the `adrkeep` binary in hermetic temporary Git repositories.
3. **TDD (Test-Driven Development) — Red / Green / Refactor:**
   * Every module in `adrkeep-core` and `adrkeep-mcp` is built via Red -> Green -> Refactor loops across fast in-memory unit tests (`< 100 ms`), `proptest` property tests (parser round-trips, slug determinism, supersession cycle rejection), `insta` snapshot tests, and `maturin` Python wheel end-to-end smoke tests.

---

## 6. Success Metrics & Explicit Non-Goals

### Success Metrics (KPIs)
* **Migration Velocity:** Existing `pyadr` repositories switch to `adrkeep` wheels/binaries with **0 edits** required to historical MADR 2.1.2 files or `.adr` configs.
* **Lockfile Hygiene:** **100% elimination** of `GitPython`, `cleo`, and `python <3.12` solver failures across migrated company repositories.
* **Agent Precision:** **0% false inclusion** of `rejected`, `deprecated`, or `superseded` decisions in `active_decisions` returned by `adrkeep context` or `adr_context_for_paths`.
* **Governance Signal:** **100% detection** of expired `review_after` security waivers and broken supersession links in CI before PR merge.

### Explicit Non-Goals (v0.1 Scope Boundaries)
* **No External Database or SaaS Server:** Git remains the single source of truth; `adrkeep` will not require PostgreSQL, SQLite servers, or centralized web backends.
* **No Embedded LLM Calls or API Keys:** `adrkeep` is deterministic infrastructure *consumed by* agents; it never calls external LLM APIs or prompts for model credentials.
* **No Browser-Based WYSIWYG Editor:** Authoring happens via Markdown, structured CLI flags (`--from-json`), or IDE/MCP coding agents.
* **No Runtime Python Execution Inside Templates:** Organization template packs use sandboxed Jinja2 (`minijinja`) and declarative `schema.yaml` rules—never arbitrary executable plugins.
