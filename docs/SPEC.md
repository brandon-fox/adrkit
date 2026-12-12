# Technical, Agent-Native & Verification Specification: `adrkeep`

**Status:** Draft v0.1 (Ready for Implementation Sign-Off)  
**Target Architecture:** Rust static multi-call binary (`adrkeep` / `pyadr` / `git-adr`; bare `adr` dropped per ADR-0004) + zero-dependency `maturin` Python wheels (`py3-none-<platform>.whl`)  
**Companion Documents:**
* Product Requirements Document: [PRD.md](./PRD.md)
* Entity-Relationship Model & JSON Schemas: [ERD.md](./ERD.md)

---

## 1. Fast & Portable Architecture (`Rust` + `maturin` Binary Wheels)

To eliminate Python 3.12+ lock-in, `GitPython` / `cleo` vulnerability churn, and interpreter startup latency across polyglot company repositories, `adrkeep` uses the **`ruff` / `uv` distribution pattern**: a single stripped Rust static multi-call binary (`< 5 MB`) distributed both natively and inside zero-dependency Python wheels (`py3-none-<platform>.whl`, `dependencies = []`).

```mermaid
flowchart TD
    bin["Single Static Rust Binary (adrkeep / under 5 MB)"]
    argv0["argv[0] Multi-Call & Wheel Shim Dispatch"]
    cli_adr["adrkeep CLI (Primary Agent + Human Surface)"]
    cli_pyadr["pyadr Compat Shim (Legacy CLI & INI)"]
    cli_git["git-adr Compat Shim (Git Workflow)"]
    mcp["adrkeep mcp (Stdio JSON-RPC 2.0 Server)"]

    argv0 --> bin
    bin --> cli_adr
    bin --> cli_pyadr
    bin --> cli_git
    bin --> mcp

    cli_adr --> core["adrkeep-core (Pure Safe Rust Domain Engine)"]
    cli_pyadr --> core
    cli_git --> core
    cli_git --> gitwrap["Hardened git CLI Wrapper (std::process::Command)"]
    mcp --> core

    core --> cfg["ResolvedConfig (.adr.toml / pyproject.toml / .adr / git)"]
    core --> parser["Dual Parser & Atomic Writer (Format v1 + v2)"]
    core --> tpl["3-Tier Sandboxed minijinja + schema.yaml Engine"]
    core --> audit["Parallel Audit Engine (ADR001 - ADR011)"]
    core --> ctx["Scoped Agent Context Resolver (globs + diff + guardrails)"]

    audit --> out["Outputs (Text / CLI JSON Envelope / SARIF 2.1.0 / GitHub)"]
    ctx --> gitwrap
```

### 1.1 Cargo Workspace & Repository Structure

```text
adrkeep/
├── Cargo.toml                  # Workspace manifest + strict lints (#![forbid(unsafe_code)])
├── pyproject.toml              # maturin bindings = "bin", requires-python = ">=3.10", dependencies = []
├── deny.toml                   # cargo-deny license, CVE advisory, and duplicate-crate policy
├── .pre-commit-hooks.yaml      # Centralized hook definitions for company repos
├── specs/                      # SDD feature specifications (authored before code)
│   ├── 001-dual-parser.md
│   ├── 002-lifecycle-graph.md
│   ├── 003-audit-engine.md
│   └── 004-agent-context-mcp.md
├── schemas/                    # SDD Draft 2020-12 JSON Schemas (contract-tested in CI)
│   ├── adr-frontmatter.schema.json
│   ├── cli-envelope.schema.json
│   └── context-bundle.schema.json
├── docs/adr/                   # Dogfood ADRs documenting adrkeep's own architecture
├── crates/
│   ├── adrkeep-core/           # Zero-IO domain model, parser, templates, lifecycle, audit, context
│   ├── adrkeep-mcp/            # Stdio JSON-RPC 2.0 MCP server (Tools, Resources, Prompts)
│   └── adrkeep-cli/            # Multi-call CLI binary (`adrkeep`) + native `pyadr`/`git-adr` bin launchers
└── tests/
    ├── features/               # BDD Gherkin .feature specifications (cucumber-rs)
    ├── contract/               # SDD JSON Schema validation suite
    └── wheel_smoke.py          # Python 3.12+ clean-venv wheel + zero-dep verification
```

### 1.2 `pyproject.toml` & Rust Release Profile

Because `maturin` builds with `bindings = "bin"`, the compiled binaries do **not** link against `libpython` (and `maturin` disallows mixing `[project.scripts]` with `bindings = "bin"`). Instead, `maturin` installs all Cargo `[[bin]]` targets directly into `.data/scripts/` inside a **`py3-none-<platform>.whl`** wheel with **zero Python runtime dependencies**—meaning a wheel built once works transparently across **Python 3.10, 3.11, 3.12, 3.13, 3.14, 3.15+, PyPy, and free-threaded builds**, while non-Python repos pull the exact same standalone binaries directly.

```toml
[build-system]
requires = ["maturin>=1.7,<2.0"]
build-backend = "maturin"

[project]
name = "adrkeep"
version = "0.1.0"
description = "Fast, portable, agent-native ADR lifecycle and governance CLI"
requires-python = ">=3.10"
dependencies = []

[tool.maturin]
bindings = "bin"
manifest-path = "crates/adrkeep-cli/Cargo.toml"
strip = true
```

In `Cargo.toml`, the multi-call binary is compiled for minimal size and maximum cold-start speed:

```toml
[profile.release]
opt-level = "z"
lto = true
codegen-units = 1
strip = true
panic = "abort"
```

### 1.3 Multi-Call `argv[0]` & Native Launcher Dispatch (`adrkeep`, `pyadr`, `git-adr`)

To avoid bundling three full copies of the CLI inside a wheel, `adrkeep` houses all command parsing and inspects `ADRKEEP_INVOKED_AS` / `std::env::args_os().next()` (matching `pyadr`, `git-adr`, or `adrkeep`, dropping bare `adr` to eliminate `PATH` collisions). Two stdlib-only Cargo `[[bin]]` launchers (`crates/adrkeep-cli/src/bin/pyadr.rs` and `git_adr.rs`) locate the sibling `adrkeep` binary and `exec` into it (setting `argv[0]` via `CommandExt::arg0` on Unix without leaking `ADRKEEP_INVOKED_AS` into child processes) with zero Python interpreter startup overhead.

### 1.4 Vetted Crate Budget & Supply-Chain Security Posture

`adrkeep` compiles with **`#![forbid(unsafe_code)]`** in every workspace crate and **bans all C `-sys` bindings** (specifically forbidding `git2` / `libgit2-sys` and `openssl-sys`), avoiding cross-compilation breakage and native C CVEs:

| Capability | Crate | Purpose & Security Rationale |
| :--- | :--- | :--- |
| **CLI Parsing** | `clap` (derive) | Deterministic flag parsing, shell completions, structured errors. |
| **Serialization** | `serde`, `serde_json`, `serde_yaml`, `toml` | Typed parsing for `.adr.toml`, `pyproject.toml`, YAML frontmatter, `schema.yaml`, JSON envelopes, and SARIF. |
| **Templating** | `minijinja` | Exact Jinja2 template syntax in pure Rust with safe default sandboxing (no arbitrary code execution). |
| **Markdown AST + Offsets** | `pulldown-cmark` | Streaming CommonMark parser with exact byte offsets mapped to 1-indexed `line_start`/`line_end` for diagnostics. |
| **Fast Repo Walking** | `ignore`, `globset` | `ripgrep`'s `.gitignore`-aware parallel walker + compiled DFA glob matcher for `ADR010`/`ADR011` and `adrkeep context`. |
| **Dates & Hashing** | `chrono` (`serde`), `sha2` | ISO-8601 date validation, `review_after` arithmetic, and deterministic SHA-256 content digests. |
| **Git Operations** | `std::process::Command` | Hardened `git` CLI invocation with explicit `--` separators before user paths/refs (replaces `GitPython`/`libgit2`). |
| **Error Typing** | `thiserror` | Strongly typed domain errors mapped cleanly to CLI exit codes and JSON diagnostics. |

All builds are gated by `cargo deny check` (advisories, licenses, duplicate crates) and `cargo audit`.

---

## 2. Agent-Native Architecture (From Commit 0)

Coding agents are **Persona P1**, not a bolted-on afterthought. Every workflow supports non-interactive execution, self-describing schemas, deterministic JSON contracts, and negative guardrails.

```mermaid
sequenceDiagram
    participant Agent as Coding Agent
    participant CLI as adrkeep CLI / adrkeep mcp
    participant Repo as Git Repo & docs/adr

    Agent->>CLI: adrkeep capabilities --json
    CLI-->>Agent: CLI flags, archetypes, audit rules, config
    Agent->>CLI: adrkeep context --diff origin/main --token-budget 2000 --json
    CLI->>Repo: Walk affects globs + ADR-NNNN citations
    CLI-->>Agent: active_decisions + do_not_follow (superseded/rejected)
    Agent->>CLI: adrkeep propose --from-json draft.json --json
    CLI->>Repo: Render archetype template + validate schema.yaml
    CLI-->>Agent: Draft created (or line-numbered ADR004 remediation hint)
    Agent->>CLI: adrkeep audit --pre-merge --format json
    CLI-->>Agent: ok=true, exit_code=0
```

### The 5 Agent-Native Primitives

1. **Universal JSON Envelope & TTY-Aware Non-Interactive Execution:**
   * `--json` outputs the strict `schemas/cli-envelope.schema.json` contract (`schema_version`, `ok`, `command`, `exit_code`, `data`, `diagnostics`).
   * Whenever `!stdin.is_terminal()`, `CI=true`, `ADR_AGENT=1`, or `--non-interactive` is set, `adrkeep` **never spawns `$EDITOR` or blocks on prompts**—failing fast with exit code `2` and an actionable hint if required inputs are omitted.
2. **Self-Discovery (`adrkeep capabilities --json` & `adrkeep schema <target>`):**
   * Exposes available subcommands, resolved repo config, active archetypes with their required `schema.yaml` fields, and `ADR001`–`ADR011` definitions so agents never hallucinate flags or frontmatter keys.
3. **Token-Budgeted Scoped Context (`adrkeep context`):**
   * `adrkeep context [PATHS...] [--diff <base>] [--token-budget 2000] --json` resolves governing `accepted` ADRs via `affects:` globs and `ADR-NNNN` source citations, strips boilerplate to Decision + Consequences, enforces `--token-budget` (reporting `truncated: true` if capped), and **always injects `do_not_follow` notices** for matching `superseded`, `deprecated`, or `rejected` records.
4. **Built-In Stdio MCP Server (`adrkeep mcp`):**
   * Zero-extra-dependency JSON-RPC 2.0 MCP server over `stdin`/`stdout`:
     * **Tools:** `adr_capabilities`, `adr_context_for_paths`, `adr_search`, `adr_get`, `adr_list_templates`, `adr_propose`, `adr_accept`, `adr_supersede`, `adr_deprecate`, `adr_audit`.
     * **Resources:** `adr://index`, `adr://record/{id}`, `adr://schema/{archetype}`.
     * **Prompts:** `check_architectural_compliance`, `draft_adr_for_diff`.
5. **Repo Agent Bootstrapper (`adrkeep init --agents`):**
   * Generates `.agents/skills/adr/SKILL.md`, appends a concise ADR workflow section to `AGENTS.md`, and optionally emits `.mcp.json` (`"command": "adrkeep", "args": ["mcp"]`) so IDE and CLI agents discover repo ADR rules automatically.

---

## 3. Core Subsystems Specification

### 3.1 Configuration Resolution Precedence

`ResolvedConfig` merges configuration strictly in the following order (highest to lowest):

1. CLI flags (`--records-dir`, `--format`, `--non-interactive`, etc.)
2. Environment variables (`ADR_RECORDS_DIR`, `ADR_TEMPLATE_PACK_DIR`, `ADR_AGENT`, `ADR_ID_STRATEGY`)
3. `.adr.toml` at repository root
4. `pyproject.toml` under `[tool.adr]`
5. Legacy `.adr` INI file (`[adr]` `records-dir`, plus `git config` keys used by `git-adr`, e.g., `adr.base-branch`)
6. Built-in defaults (`records_dir = "docs/adr"`, `id_strategy = "draft-xxxx"`, `default_archetype = "default"`)

### 3.2 Dual Format v1 / v2 Parser & Atomic Writer

* **Format v2 (Modern MADR 4.x / Extended):** YAML frontmatter (`--- ... ---`) parsed via `serde_yaml`, followed by `# <Title>` and Markdown `##` sections indexed via `pulldown-cmark::Parser::into_offset_iter()`. Byte offsets convert via a precomputed line-start table into exact 1-indexed `line_start` and `line_end`.
* **Format v1 (Legacy `pyadr` / MADR 2.1.2):** Auto-detected when no YAML frontmatter is present; parses `# <Title>`, `* Status: <status> [optional phrase]`, `* Date: YYYY-MM-DD`, and `* Deciders: ...`.
* **Format-Preserving & Atomic Writes:** Mutating a Format v1 record (`accept`, `reject`, `deprecate`, `supersede`) updates bullet metadata in-place without reformatting the document; multi-file operations (`supersede`) stage temp files and rename atomically (`persist()` / `rename`) so partial failures never corrupt ADR state.

### 3.3 Lifecycle State Machine

```mermaid
stateDiagram-v2
    [*] --> Proposed : "adrkeep propose (XXXX-slug.md)"
    Proposed --> Accepted : "adrkeep accept (assigns NNNN-slug.md)"
    Proposed --> Rejected : "adrkeep reject (assigns NNNN-slug.md)"
    Accepted --> Deprecated : "adrkeep deprecate (reason + date)"
    Accepted --> Superseded : "adrkeep supersede old new (bidirectional link)"
    Deprecated --> [*]
    Superseded --> [*]
    Rejected --> [*]
```

* Transitions out of `Rejected`, `Deprecated`, and `Superseded` are rejected by default (`I3` monotonic terminal states).
* `adrkeep index` (`pyadr toc`) repairs `pyadr` issue #146 by rendering `Proposed Records` cleanly and supports `--mermaid` to emit an embedded decision lineage graph.

### 3.4 3-Tier Sandboxed Template Engine (`minijinja`)

Archetypes pair a `template.md.j2` file with an optional declarative `schema.yaml` validated on creation and during `adrkeep audit`:

1. **Tier 1 — Repo-Local Overrides:** `<records_dir>/.templates/<name>/` (falling back to `<records_dir>/template.md` for legacy `pyadr` repos).
2. **Tier 2 — Central Org Template Pack:** Configured via `template_pack_dir` or pinned git revision synced explicitly via `adrkeep templates sync` into `$XDG_CACHE_HOME/adrkeep/packs` (never fetching over the network implicitly during `propose`, `audit`, or `mcp`).
3. **Tier 3 — Built-In Archetypes (Embedded via `include_str!`):** `default`, `legacy-madr2`, `security-waiver`, `data-contract`, `vendor-eval`, and `rfc-lite`.

### 3.5 Audit Engine (`ADR001`–`ADR011`) & Grandfathering

| Rule ID | Name | Default Severity | Condition Checked |
| :--- | :--- | :--- | :--- |
| **`ADR001`** | Duplicate ID | `error` | Multiple ADRs share the same 4-digit `NNNN` prefix. |
| **`ADR002`** | Filename / Slug Drift | `error` | Filename prefix disagrees with status (`XXXX-` vs `NNNN-`) or kebab-case slug disagrees with `# Title` (auto-fixable via `adrkeep audit --fix` / `adrkeep sync`). |
| **`ADR003`** | Missing Core Metadata | `error` | Missing or malformed `title`, `status`, or ISO-8601 `date`. |
| **`ADR004`** | Archetype Schema Violation | `error` | Missing frontmatter key, type mismatch, `max_ttl_days` breach, or missing required `##` heading declared by `schema.yaml`. |
| **`ADR005`** | Unfilled Boilerplate | `error` | Leftover template placeholders (`TBD`, `TODO`, `YYYY-MM-DD`, `[short title...]`). |
| **`ADR006`** | Proposed ADR on Protected Branch | `error` (`--pre-merge`) | Blocks merging `proposed` / `XXXX-*` ADRs onto protected branches (`git adr pre-merge-checks`). |
| **`ADR007`** | Stale Proposal | `warning` | `proposed` ADR older than `max_proposed_age_days` (default `30`). |
| **`ADR008`** | Expired Decision / Waiver | `error` (waivers) / `warning` | `accepted` record with `review_after < today`. |
| **`ADR009`** | Broken / Cyclic Supersession Link | `error` | Missing target ID, missing reciprocal backlink, successor not `accepted`, or cycle in `supersedes` graph. |
| **`ADR010`** | Dead `affects` Path Glob | `warning` | Pattern in `affects:` matches zero non-ignored repository files. |
| **`ADR011`** | Stale In-Code Reference | `warning` | Source code comment matching `ADR-\d{4}` points to a `rejected`, `deprecated`, `superseded`, or non-existent record. |

* **Grandfathering:** `[tool.adr.audit]` supports `enforce_strict_after_id` and `enforce_strict_after_date` so `ADR004`, `ADR005`, and `ADR010` enforce strict checks on new records while grandfathering historical MADR 2.1.2 ADRs cleanly.
* **Reporters:** `--format text`, `--format json`, `--format sarif` (SARIF v2.1.0 for GitHub Code Scanning), and `--format github` (`::error` / `::warning` workflow annotations).

### 3.6 Drop-In `pyadr` & `git-adr` Compatibility Matrix

| Legacy Command | `pyadr` Upstream Status | `adrkeep` Shim Behavior (`pyadr` / `git-adr`) | Modern `adrkeep` Equivalent |
| :--- | :--- | :--- | :--- |
| `pyadr init` / `git adr init` | Implemented | Initializes `records-dir`, `template.md`, `0000`, `0001`; `git adr init` runs `git init` if needed. | `adrkeep init [--format v2\|v1] [--agents]` |
| `pyadr new \| propose <title>` | Implemented | Scaffolds `XXXX-<slug>.md` in repo format (`legacy-madr2` for Format v1 repos). | `adrkeep propose <title> [--type ...] [--from-json ...]` |
| `git adr new \| propose <title>` | Implemented | Creates branch from configured base branch and stages `XXXX-<slug>.md`. | `adrkeep propose <title> --branch --stage` |
| `pyadr accept [<path>]` | Implemented | Resolves sole proposed ADR if omitted, sets `accepted` + today's date, promotes to `NNNN-<slug>.md`. | `adrkeep accept [<id_or_path>]` |
| `git adr accept [<path>]` | Partial | Accepts, stages, and optionally commits (`--commit` / `--squash`). | `adrkeep accept [<id_or_path>] --stage [--commit]` |
| `pyadr reject [<path>]` | Implemented | Sets `rejected` + today's date, promotes to `NNNN-<slug>.md`. | `adrkeep reject [<id_or_path>]` |
| `git adr reject [<path>]` | Partial | Rejects, stages, and optionally commits. | `adrkeep reject [<id_or_path>] --stage [--commit]` |
| `pyadr deprecate` / `git adr deprecate` | **Unimplemented** | Marks ADR `deprecated` with date/reason (plus branch/stage/commit in `git-adr`). | `adrkeep deprecate <id> [--reason "..."]` |
| `pyadr supersede` / `git adr supersede` | **Unimplemented** | Validates DAG and atomically updates both ADRs reciprocally. | `adrkeep supersede <old> <new>` |
| `git adr commit <action> ...` | **Unimplemented** | Formats standardized commit message and commits staged ADR changes. | `adrkeep commit <action> <paths...>` |
| `pyadr toc` | Buggy on `proposed` | Regenerates `index.md` cleanly across all statuses including `Proposed Records`. | `adrkeep index [--mermaid]` |
| `pyadr helper` / `git adr helper` | Implemented | Preserves `title-slug`, `title-lowercase`, `sync-filename`, commit/branch helpers. | `adrkeep sync` / `adrkeep meta ...` |
| `pyadr check-adr-repo` | Buggy on `XXXX-` | Runs `adrkeep audit --compat-pyadr` (properly accepts `XXXX-` drafts, fixes #120). | `adrkeep audit [--format text\|json\|sarif\|github]` |
| `git adr pre-merge-checks` | Implemented | Runs `adrkeep audit --pre-merge` (blocks `proposed` ADRs before protected branch merge). | `adrkeep audit --pre-merge` |
| `pyadr config` / `git adr config` | Implemented | Reads/writes `.adr` INI (or `.adr.toml` when present). | `adrkeep config [get\|set\|list]` |

---

## 4. SDD + BDD + TDD Methodology & Verification Architecture

`adrkeep` enforces **Spec -> Behavior -> Test -> Code** discipline on every feature and milestone:

```mermaid
flowchart LR
    sdd["1. SDD: Write Spec + JSON Schema (specs/ & schemas/)"] --> bdd["2. BDD: Write Executable Gherkin (.feature via cucumber-rs)"]
    bdd --> red["3. TDD Red: Write Failing Unit / Proptest / Snapshot Tests"]
    red --> green["4. TDD Green: Implement Minimal Safe Rust (adrkeep-core / mcp / cli)"]
    green --> refactor["5. Refactor & Gate: Contract Schema + Wheel E2E + cargo-deny"]
    refactor --> sdd
```

### 4.1 SDD (Spec-Driven Development)

1. Feature specifications (`specs/001-dual-parser.md`, etc.) and Draft 2020-12 JSON Schemas (`schemas/*.schema.json`) are committed *before* corresponding Rust code.
2. `tests/contract/` runs an automated JSON Schema validator over captured outputs from `adrkeep --json`, `adrkeep audit --format sarif`, `adrkeep context --json`, and `adrkeep mcp` responses so breaking schema drift fails CI immediately.
3. `adrkeep`'s own architectural decisions are stored in `docs/adr/` and checked via `cargo run --bin adrkeep -- audit --pre-merge`.

### 4.2 BDD (Behavior-Driven Development)

Executable Gherkin scenarios live in `tests/features/` and run under `cucumber-rs` against isolated `TempDir` Git repositories. The four core v0.1 `.feature` files below define acceptance behavior before implementation:

#### `tests/features/pyadr_compat.feature`

```gherkin
Feature: Drop-in pyadr and git-adr compatibility on legacy repos
  In order to migrate company repositories off pyadr without rewriting history
  As a platform engineer running Python 3.12+
  I want legacy pyadr and git-adr commands to honor existing .adr configs and MADR 2.1.2 files

  Scenario: Accepting a proposed legacy MADR 2.1.2 ADR via the pyadr shim
    Given an initialized git repository with branch "main"
    And a legacy ".adr" INI file configuring "records-dir = doc/decisions"
    And an accepted ADR "doc/decisions/0001-use-python.md" in MADR 2.1.2 format
    And a proposed ADR "doc/decisions/XXXX-replace-pyadr.md" in MADR 2.1.2 format
    When I invoke the binary as "pyadr" with args "accept"
    Then the command exits with code 0
    And file "doc/decisions/0002-replace-pyadr.md" exists
    And file "doc/decisions/XXXX-replace-pyadr.md" does not exist
    And file "doc/decisions/0002-replace-pyadr.md" preserves MADR 2.1.2 bullet metadata with status "accepted"

  Scenario: pyadr check-adr-repo allows XXXX drafts while git-adr pre-merge-checks blocks them
    Given a repository with a proposed ADR "docs/adr/XXXX-draft-decision.md"
    When I invoke the binary as "pyadr" with args "check-adr-repo"
    Then the command exits with code 0
    When I invoke the binary as "git-adr" with args "pre-merge-checks"
    Then the command exits with code 1
    And stderr or stdout reports rule "ADR006"
```

#### `tests/features/lifecycle_supersede.feature`

```gherkin
Feature: Atomic bidirectional supersession and DAG integrity
  In order to maintain a truthful decision history
  As an architect
  I want supersede to update both records atomically and reject invalid graphs

  Scenario: Superseding an accepted ADR updates both files and index.md
    Given an initialized v2 repository
    And an accepted ADR "0001" titled "Use synchronous payment retries"
    And an accepted ADR "0002" titled "Use idempotency keys with async backoff"
    When I run "adrkeep supersede 0001 0002 --json"
    Then the command exits with code 0
    And JSON field "ok" is true
    And ADR "0001" has status "superseded" and frontmatter "superseded_by" equal to "0002"
    And ADR "0002" has status "accepted" and frontmatter "supersedes" containing "0001"
    And "docs/adr/index.md" lists "0001" under "Superseded Records"

  Scenario: Rejecting cyclic supersession graphs without mutating disk
    Given an initialized v2 repository
    And an accepted ADR "0001" superseding "0002"
    When I run "adrkeep supersede 0001 0002"
    Then the command exits with non-zero code
    And ADR "0001" remains "accepted" on disk
```

#### `tests/features/audit_archetypes.feature`

```gherkin
Feature: Archetype schema enforcement, waiver expiry, and legacy grandfathering
  In order to enforce architectural governance progressively across old and new repos
  As a security and platform lead
  I want new archetypes strictly validated while historical ADRs are grandfathered

  Scenario: Security waiver fails ADR004 when TTL exceeds 180 days and ADR008 when expired
    Given an initialized v2 repository
    And a security-waiver ADR "0050" dated "2025-01-01" with "review_after: 2025-03-01" and no "Security Risk & Mitigations" heading
    When I run "adrkeep audit --format sarif"
    Then the command exits with code 1
    And the output validates against SARIF v2.1.0
    And findings include rule "ADR004" with exact line_start and rule "ADR008"

  Scenario: Grandfathering suppresses ADR004/ADR005 on historical records below watermark
    Given an initialized repository with "enforce_strict_after_id = 45" in ".adr.toml"
    And a legacy MADR 2.1.2 ADR "0010" lacking YAML frontmatter and modern headings
    And a new Format v2 ADR "0046" containing "TBD" in Decision
    When I run "adrkeep audit --format json"
    Then the command exits with code 1
    And findings contain "ADR005" for ADR "0046"
    And no active error findings are emitted for ADR "0010"
```

#### `tests/features/agent_native.feature`

```gherkin
Feature: Agent-native discovery, scoped negative guardrails, and stdio MCP
  In order to prevent AI coding agents from violating active or superseded decisions
  As an autonomous coding agent
  I want deterministic scoped JSON context, non-interactive drafting, and MCP tools

  Scenario: Scoped context returns accepted ADRs and warns against superseded ones
    Given an initialized v2 repository
    And an accepted ADR "0042" affecting "src/payments/**"
    And a superseded ADR "0012" affecting "src/payments/**" superseded by "0042"
    And a rejected ADR "0019" affecting "src/payments/**"
    When I run "adrkeep context src/payments/retry.py --json"
    Then the command exits with code 0
    And JSON "data.active_decisions" contains only ID "0042"
    And JSON "data.do_not_follow" contains IDs "0012" and "0019"

  Scenario: Built-in stdio MCP server handles initialize and adr_context_for_paths
    Given an initialized v2 repository with ADR "0042" affecting "src/payments/**"
    When I stream JSON-RPC "initialize" and "tools/call" for "adr_context_for_paths" to "adrkeep mcp"
    Then "adrkeep mcp" responds with valid JSON-RPC 2.0 results containing ADR "0042"
    And "adrkeep mcp" makes zero network requests
```

### 4.3 TDD (Red -> Green -> Refactor Across 4 Automated Tiers)

1. **Tier 1 — Fast Unit Tests (`cargo test --lib`, `< 100 ms`):** Every parser branch, config precedence layer, rule evaluator (`ADR001`–`ADR011`), and state transition is written test-first with synthetic fixtures in memory.
2. **Tier 2 — Property-Based Tests (`proptest`):**
   * Format v1 and Format v2 parse -> mutate -> serialize -> re-parse round-trip preservation.
   * Arbitrary Unicode title -> slug idempotency (`slug(slug(t)) == slug(t)` and ASCII-only regex compliance).
   * Arbitrary DAG generation proving `supersede` never permits cycles or self-edges.
3. **Tier 3 — Golden Snapshot Tests (`insta`):** Locks down CLI `--format text` output, SARIF v2.1.0 documents, `index.md` + Mermaid lineage graphs, and generated `.agents/skills/adr/SKILL.md` templates.
4. **Tier 4 — Python 3.12+ Wheel & Multi-Call Binary E2E Smoke (`tests/wheel_smoke.py`):**
   * Runs `maturin build --release` -> installs wheel into a completely clean Python 3.12+ `venv` -> asserts wheel `METADATA` contains zero `Requires-Dist` lines -> executes `adrkeep`, `pyadr`, and `git-adr` entrypoints and verifies `< 10 ms` execution and binary size `< 5 MB`.

---

## 5. Phased Multi-Repo Migration & v0.1 Execution Roadmap

### 5.1 Multi-Repo Organizational Rollout (4 Phases)

* **Phase 1 — Decouple from Service Lockfiles:** Remove `pyadr` from individual repo `pyproject.toml` / `poetry.lock` / `requirements-dev.txt`; centralize execution via `.pre-commit-hooks.yaml`, `uvx adrkeep`, or a reusable GitHub Action.
* **Phase 2 — Zero-Diff `pyadr` / `git-adr` Swap:** Replace `pyadr` with the `adrkeep` wheel or static binary across Python 3.12+ and polyglot repos. Existing `.adr` INI configs, `pyadr check-adr-repo`, `git adr pre-merge-checks`, and MADR 2.1.2 ADRs pass unchanged.
* **Phase 3 — Central Org Template Packs & SARIF Audits:** Ship an organization template pack (`security-waiver`, `data-contract`, etc.), enable `[tool.adr.audit]` grandfathering watermarks (`enforce_strict_after_id`), and publish `adrkeep audit --format sarif` results to GitHub Code Scanning / fleet dashboards.
* **Phase 4 — Agentic Rollout:** Run `adrkeep init --agents` across active repos to commit `SKILL.md` + `.mcp.json` and integrate `adrkeep context --diff origin/main --json` into PR review workflows.

### 5.2 Concrete v0.1 Build Order (Milestones M0–M5)

| Milestone | Deliverables | Exit Gate |
| :--- | :--- | :--- |
| **M0: SDD Foundation & Workspace Skeleton** | `Cargo.toml`, `pyproject.toml`, `deny.toml`, `specs/001..004`, `schemas/*.json`, `tests/features/*.feature`, dogfood `docs/adr/0001-*.md`. | `cargo check`, `cargo deny`, and `cucumber` harness compile with failing BDD stubs. |
| **M1: Config, Dual Parser & Writer** | `ResolvedConfig`, Unicode slugifier, Format v1/v2 `pulldown-cmark` parser with line spans, format-preserving atomic writer. | Unit + `proptest` round-trip tests pass; `ADR003` passes. |
| **M2: Lifecycle Core & `pyadr`/`git-adr` Shims** | `init`, `propose`, `accept`, `reject`, `deprecate`, atomic `supersede`, `index`/`toc`, `sync`, `migrate`, hardened `git` CLI wrapper, `argv[0]` dispatch. | `pyadr_compat.feature` and `lifecycle_supersede.feature` green. |
| **M3: Sandboxed Templates & Audit Engine** | 3-tier `minijinja` loader, 6 built-in archetypes + `schema.yaml` validator, `ADR001`–`ADR011` parallel engine, `text`/`json`/`sarif`/`github` reporters. | `audit_archetypes.feature`, SARIF schema validation, and Criterion `< 25 ms` benchmark green. |
| **M4: Agent-Native CLI, MCP & Bootstrapper** | `adrkeep capabilities --json`, `adrkeep context` (globs + diff + budget + `do_not_follow`), `adrkeep mcp` stdio server, `adrkeep init --agents`. | `agent_native.feature` and all JSON Schema contract tests green. |
| **M5: `maturin` Wheel Packaging & Dogfooding** | `maturin build` (`py3-none-<platform>.whl`), `< 5 MB` stripped static binary check, `.pre-commit-hooks.yaml`, self-audit CI. | `tests/wheel_smoke.py` passes on Python 3.12+ with zero transitive Python deps. |

---

## 6. Architectural Decisions & Sign-Off History

1. **Naming & Binary Surface:** Renamed to **`adrkeep`** (Cargo crates / Python package / PyPI distribution) with **`adrkeep`** as the primary CLI alongside **`pyadr`** and **`git-adr`** compat shims (bare `adr` binary dropped per ADR-0004).
2. **Repository:** Hosted at `brandon-fox/adrkeep`.
