# Codebase Walkthrough

This guide gives outside contributors a guided mental model of `adrkeep`: how the three workspace crates fit together, what happens during a single CLI or MCP call, where domain invariants live, and how the test pyramid verifies everything.

---

## 1. Three-Crate Workspace Architecture

`adrkeep` separates pure domain logic from transport layers across three `#![forbid(unsafe_code)]` crates:

```mermaid
flowchart TD
    subgraph "Distribution / Entrypoints"
        Pyadr["crates/adrkeep-cli/src/bin/pyadr.rs<br/>Thin launcher"]
        GitAdr["crates/adrkeep-cli/src/bin/git_adr.rs<br/>Thin launcher"]
        AdrBin["crates/adrkeep-cli/src/main.rs<br/>Primary adrkeep CLI"]
    end

    subgraph "Protocol / Handler Layer"
        CliHandlers["commands_lifecycle.rs, commands_audit.rs,<br/>commands_context.rs & commands_release.rs"]
        Mcp["crates/adrkeep-mcp/src/{lib,tools,resources_prompts}.rs<br/>Stdio JSON-RPC 2.0 McpServer"]
    end

    subgraph "Pure Safe Rust Domain Engine (crates/adrkeep-core)"
        Models["models.rs & schemas.rs"]
        Config["config.rs (ResolvedConfig)"]
        Parser["parser/ (v1 + v2 + writer)"]
        Slug["slug.rs (ASCII kebab-case slugs)"]
        Lifecycle["lifecycle/ (state machine + DAG + index)"]
        Templates["templates/ (3-tier minijinja + schema.yaml)"]
        Audit["audit/ (ADR001-ADR011 + repo_scan + reporters)"]
        Context["context.rs (Scoped I6 + search + token budget)"]
        Bootstrap["bootstrap.rs (SKILL.md + AGENTS.md + .mcp.json)"]
        Git["git.rs (hardened git CLI wrapper)"]
        Release["release/ (read-only REL001-REL010 gates)"]
    end

    Pyadr -->|"exec / spawn"| AdrBin
    GitAdr -->|"exec / spawn"| AdrBin
    AdrBin --> CliHandlers
    AdrBin --> Mcp
    CliHandlers --> Models
    CliHandlers --> Config
    CliHandlers --> Lifecycle
    CliHandlers --> Templates
    CliHandlers --> Audit
    CliHandlers --> Context
    CliHandlers --> Bootstrap
    CliHandlers --> Git
    CliHandlers --> Release
    Mcp --> Config
    Mcp --> Parser
    Mcp --> Lifecycle
    Mcp --> Templates
    Mcp --> Audit
    Mcp --> Context
    Mcp --> Git
    Lifecycle --> Parser
    Lifecycle --> Slug
    Lifecycle --> Templates
    Context --> Parser
    Context --> Git
    Audit --> Parser
    Audit --> Templates
    Audit --> Lifecycle
```

### Why Three Crates?

* [`adrkeep-core`](https://github.com/brandon-fox/adrkeep/tree/main/crates/adrkeep-core) has **zero CLI or transport dependencies** (`clap` is absent here). Every parser, template loader, DAG check, lifecycle transition, audit rule, context resolver, and bootstrapper lives in `adrkeep-core` so both the CLI and MCP server share one source of truth.
* [`adrkeep-mcp`](https://github.com/brandon-fox/adrkeep/tree/main/crates/adrkeep-mcp) wraps `adrkeep-core` in a blocking line-delimited JSON-RPC 2.0 loop over `stdin`/`stdout` with **zero async/HTTP frameworks** (`tokio` is only a dev-dependency of `adrkeep-cli` for `cucumber`).
* [`adrkeep-cli`](https://github.com/brandon-fox/adrkeep/tree/main/crates/adrkeep-cli) compiles three `[[bin]]` targets (`adrkeep`, `pyadr`, `git-adr`) matching `maturin` `bindings = "bin"`. The two companion binaries delegate immediately to `adrkeep`, so the domain logic lives in one executable.

---

## 2. Tracing a Command End-to-End

When a user or CI runner invokes `pyadr accept --json` (or `adrkeep accept --json`):

1. **Persona Dispatch ([`lib.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-cli/src/lib.rs)):**
   `bin/pyadr.rs` calls `dispatch_persona("pyadr")`, which locates the sibling `adrkeep` executable in the same directory. On Unix it `exec()`s `adrkeep` with `argv[0]` set to `pyadr`; on Windows it sets `ADRKEEP_INVOKED_AS=pyadr` and spawns `adrkeep` with `Command::status()`.
2. **Flag Parsing & Environment Detection ([`main.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-cli/src/main.rs)):**
   `clap` parses global flags (`--repo-root`, `--records-dir`, `--json`, `--non-interactive`) and subcommands. `detect_persona()` reads `ADRKEEP_INVOKED_AS` (falling back to `argv[0]` stem), while `detect_non_interactive()` checks `--non-interactive`, `!stdin.is_terminal()`, `CI`, and `ADR_AGENT`.
3. **Fast-Path Subcommands:**
   `schema` and `mcp` bypass initial repository config loading—so `adrkeep schema envelope` works outside any repo, and `adrkeep mcp` reloads `.adr.toml` dynamically per JSON-RPC request.
4. **Configuration Layering ([`config.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/config.rs)):**
   `ResolvedConfig::load(&repo_root, &env_map)` merges defaults -> `.git/config` -> `.adr` -> `pyproject.toml` -> `.adr.toml` -> `ADR_*` environment variables; the CLI then applies `--records-dir` and validates the effective `records_dir`.
5. **Domain Execution & Output ([`commands_lifecycle.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-cli/src/commands_lifecycle.rs), [`commands_audit.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-cli/src/commands_audit.rs), [`commands_context.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-cli/src/commands_context.rs)):**
   For example, `run_transition` calls `adrkeep_core::lifecycle::transition_proposed`, optionally runs git branch/stage/commit steps via `GitClient`, and emits either concise text or `CliEnvelope::success` / `CliEnvelope::failure` conforming to `schemas/cli-envelope.schema.json`.

---

## 3. Subsystem Deep Dive

### 3.1 Domain Models & Embedded Schemas
* [`models.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/models.rs): Defines `AdrRecord`, `AdrFrontmatter`, `AdrStatus`, `FormatVersion`, `CliEnvelope<T>`, `LifecycleReport`, `AuditReport`, `ContextBundle`, `CapabilitiesReport`, and the static `READY_COMMANDS` / `PLANNED_COMMANDS` / `AUDIT_RULES` catalogs.
* [`schemas.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/schemas.rs): Embeds all seven Draft 2020-12 JSON Schemas from `schemas/*.schema.json` at compile time via `include_str!` for offline `adrkeep schema`.

### 3.2 Dual Format v1 / v2 Parser & Format-Preserving Atomic Writer
* [`parser/mod.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/parser/mod.rs): Auto-detects format (`---\n` / `---\r\n` -> Format v2; otherwise Format v1), discovers `*.md` records while skipping `index.md`/`README.md`/`template.md`, and resolves numeric ID shorthand (`"42"` -> `"0042"`), filename stems, or paths.
* [`parser/lines.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/parser/lines.rs): `LineIndex` builds a newline-offset table and maps byte offsets to 1-indexed lines via binary search (`partition_point`). Also enforces strict calendar dates (`is_valid_iso_date`) and extracts `NNNN` / `XXXX` filename prefixes.
* [`parser/markdown.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/parser/markdown.rs): Streams CommonMark events with `pulldown_cmark::Parser::into_offset_iter()` so `#` comments inside fenced code blocks are ignored and sections (`##`–`######`) get accurate `line_start` / `line_end` spans.
* [`parser/frontmatter_v2.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/parser/frontmatter_v2.rs) & [`parser/madr_v1.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/parser/madr_v1.rs): Normalize both YAML frontmatter and legacy `MADR 2.1.2` header bullets (`* Status:`, `* Date:`, `* Deciders:`, `* Supersedes:`) into the same `AdrRecord` model.
* [`parser/writer.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/parser/writer.rs): Enforces **Invariant I4**—`patch_v1` modifies only targeted bullets in place while preserving CRLF/LF endings and body prose, `patch_v2` updates frontmatter while preserving the body verbatim, and `stage_temp_file` creates a `NamedTempFile` in the target's parent directory so `persist()` performs an atomic same-filesystem rename.
* [`slug.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/slug.rs): Transliterates letters such as `ß`/`ø`/`æ` like `python-slugify`, applies Unicode NFKD decomposition, strips combining diacritics, and folds non-alphanumerics to single `-` hyphens (`proptest` verified idempotent).

### 3.3 Lifecycle State Machine, Supersession DAG & Git Wrapper
* [`lifecycle/mod.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/lifecycle/mod.rs): Implements `init_repo`, `propose_adr`, `transition_proposed`, `deprecate_adr`, `supersede_adr`, `render_index_preview`, `build_index_report`, `sync_filenames`, and `migrate_records` (deferred past v0.1).
  * Enforces **Invariant I1** (`XXXX-` drafts vs. sequential 4-digit IDs), **Invariant I2** (pre-write DAG check + two-phase staging of both files in `supersede_adr`), and **Invariant I3** (blocking transitions out of `rejected`, `deprecated`, `superseded`).
* [`lifecycle/dag.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/lifecycle/dag.rs): Projects `supersedes` and `superseded_by` links into a `successor -> predecessor` graph and runs BFS (`is_reachable`) plus 3-color DFS (`find_cycles`).
* [`lifecycle/index.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/lifecycle/index.rs): Deterministic `index.md` generator across all 5 status buckets with optional Mermaid lineage graphs; `refresh_existing_index_if_present` preserves Mermaid presence after mutations.
* [`git.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/git.rs): Wraps `std::process::Command::new("git")` with `validate_git_ref` (blocking option injection and traversal), `--` path delimiters (`ADR-0001`), and `diff_changed_paths` (branch three-dot diff + worktree + untracked files).

### 3.4 3-Tier Sandboxed Template Engine
* [`templates/mod.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/templates/mod.rs), [`templates/schema.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/templates/schema.rs), and [`templates/builtins.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/templates/builtins.rs):
  * Resolves `RepoLocal` -> `OrgPack` -> `Builtin`, guarding archetype names with `is_safe_archetype_name` (`[a-z0-9_-]+`).
  * Renders templates inside an isolated `minijinja::Environment` capped at `50_000` fuel units with zero filesystem loaders.

### 3.5 Governance Audit Engine & Reporters
* [`audit/mod.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/audit/mod.rs): Orchestrates optional `--fix` sync, file discovery, `ADR001`–`ADR009` checks, `repo_scan` (`ADR010`–`ADR011`), deterministic sorting, and active vs. grandfathered counting.
* [`audit/rules.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/audit/rules.rs): Implements duplicate IDs (`ADR001`), prefix/slug drift (`ADR002`), archetype `schema.yaml` + TTL bounds `I5` (`ADR004`), fenced-code-aware placeholder scanning (`ADR005`), pre-merge draft blocking (`ADR006`), stale proposals (`ADR007`), expired `review_after` (`ADR008`), and reciprocal/cycle checks (`ADR009`).
* [`audit/repo_scan.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/audit/repo_scan.rs): Uses `ignore::WalkBuilder` and `globset` in one pass to evaluate `affects:` globs (`ADR010`) and source-comment `ADR-NNNN` references (`ADR011`), stopping Rust scans at `#[cfg(test)]` and skipping `tests/`, `specs/`, `schemas/`, and `docs/adr/`.
* [`audit/reporters.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/audit/reporters.rs): Emits human text, escaped GitHub Actions annotations, and SARIF v2.1.0 JSON (SARIF is deferred past v0.1).

### 3.6 Scoped Agent Context, Search & Workspace Bootstrapper (Experimental)
* [`context.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/context.rs): Implements `resolve_context` (`adrkeep context`) and `search_adrs`. Collects paths and `--diff` files, scans readable files for `ADR-NNNN` citations, matches `affects:` globs, follows `superseded_by` chains toward active successors, strictly quarantines `rejected`/`deprecated`/`superseded` records into `do_not_follow` (**Invariant I6**), and compacts payloads to fit `--token-budget`.
* [`bootstrap.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/bootstrap.rs): Implements `bootstrap_agent_files` (`adrkeep init --agents` / `--mcp`), atomically and idempotently writing `.agents/skills/adr/SKILL.md`, a bounded `<!-- adrkeep:agents:start -->` section in `AGENTS.md`, and merging `mcpServers.adrkeep` into `.mcp.json`.

### 3.7 Stdio JSON-RPC 2.0 MCP Server (Experimental)
* [`adrkeep-mcp/src/lib.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-mcp/src/lib.rs), [`tools.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-mcp/src/tools.rs), and [`resources_prompts.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-mcp/src/resources_prompts.rs):
  * `McpServer::handle_line` and `run_stdio` reload `ResolvedConfig` per call, silence notifications (missing `id`), and distinguish JSON-RPC protocol errors (`-32700`, `-32601`, `-32602`, `-32002`) from recoverable tool errors (`isError: true`).
  * Exposes all **12 tools**, static resource `adr://index`, URI templates `adr://record/{id}` and `adr://schema/{archetype}`, and prompts `check_architectural_compliance` and `draft_adr_for_diff`.

---

## 4. How the Verification Pyramid Maps to Files

| Layer | Where It Lives | How to Run |
| :--- | :--- | :--- |
| **SDD Contracts** | [`schemas/*.schema.json`](https://github.com/brandon-fox/adrkeep/tree/main/schemas) + [`sdd_contracts.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-cli/tests/sdd_contracts.rs) | `cargo test --test sdd_contracts` |
| **BDD Gherkin** | [`tests/features/*.feature`](https://github.com/brandon-fox/adrkeep/tree/main/tests/features) + [`bdd.rs`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-cli/tests/bdd.rs) | `cargo test --test bdd` |
| **Unit & Proptests** | Inline `#[cfg(test)]` modules across `crates/*` | `cargo test --lib` |
| **Rustdoc Check** | `//!` and `///` across all workspace crates | `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` |
| **Wheel Smoke Test** | [`tests/wheel_smoke.py`](https://github.com/brandon-fox/adrkeep/blob/main/tests/wheel_smoke.py) | `python3 tests/wheel_smoke.py ./dist/adrkeep-*.whl` |
| **Dogfood Self-Audit** | [`docs/adr/`](../adr/index.md) + `.adr.toml` | `cargo run -q -p adrkeep-cli --bin adrkeep -- audit --pre-merge --deny-warnings` |
