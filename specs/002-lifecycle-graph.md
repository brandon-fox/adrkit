# SDD Spec 002: Lifecycle State Machine, Numbering & Supersession DAG

**Milestone:** M2  
**Schemas:** [lifecycle-result.schema.json](../schemas/lifecycle-result.schema.json), [adr-record.schema.json](../schemas/adr-record.schema.json), [cli-envelope.schema.json](../schemas/cli-envelope.schema.json)  
**ERD Invariants:** `I1` (Draft/ID exclusivity), `I2` (Supersession DAG & reciprocity), `I3` (Monotonic terminal states), `I4` (Format preservation)  
**BDD Suites:** `tests/features/pyadr_compat.feature`, `tests/features/lifecycle_supersede.feature`, `tests/features/m2_lifecycle_workflows.feature`

## 1. Lifecycle Transitions

All mutating CLI commands accept `--json` and emit `CliEnvelope<LifecycleReport>` conforming to `schemas/cli-envelope.schema.json` and `schemas/lifecycle-result.schema.json`:

* `adrkeep init [--format v2|v1]`: Initializes `records_dir`, initial template (Format v1 `template.md` when `--format v1`), `0000-record-architecture-decisions.md` (Format v2 adds `.adr.toml` via TOML-safe escaping when absent), and `index.md`. Under `pyadr init` / `git-adr init`, defaults `--format` to `v1` unless `.adr.toml` exists or `--format` is passed; `git-adr init` initializes git via `GitClient::init` if not already inside a git worktree.
* `adrkeep config [list | get <key> | set <key> <value>]` (and legacy positional `pyadr config [<key>] [<value>]`): Reads resolved config summary/values or updates `.adr.toml` (via `toml_edit`) / legacy `.adr` INI cleanly.
* `adrkeep propose <title...> [--from-json <path>] [--branch] [--no-branch] [--stage] [--no-stage] [--commit]`:
  * Under `id_strategy = "draft_xxxx"` (default): writes `XXXX-<slug>.md` with `status: proposed` so parallel PRs never collide on sequential IDs (`Invariant I1`), or fails with `ADR_ALREADY_EXISTS` if an identical path exists.
  * Under `id_strategy = "sequential"`: assigns `max_id + 1` zero-padded to 4 digits (`NNNN-<slug>.md`).
  * When `--branch`, `--stage`, or `--commit` is active (including `git-adr` defaults), verifies a valid git worktree before mutating files, checks out `adr/propose-<slug>` from `base_branch` **prior** to writing `XXXX-<slug>.md` / updating `index.md`, and fails with `GIT_ERROR` (exit code `2`) if outside git or if a non-unborn `base_branch` is missing/unsafe.
* `adrkeep accept [<id_or_path>] [--stage] [--no-stage] [--commit]` / `adrkeep reject [<id_or_path>] [--stage] [--no-stage] [--commit]`:
  * If target is omitted and exactly one `XXXX-*.md` / `proposed` ADR exists, resolves it automatically (matching `pyadr`); if 0 or >1 proposed drafts exist, fails deterministically with `NO_PROPOSED_ADR` or `AMBIGUOUS_PROPOSED_ADR` (exit code `2`).
  * Rejects transitions out of terminal states `rejected`, `deprecated`, or `superseded` (`INVALID_STATE_TRANSITION`, exit code `1`).
  * Transitions `proposed -> accepted` or `proposed -> rejected`, updates `date` to ISO today, assigns next 4-digit ID `NNNN`, atomically writes `NNNN-<slug>.md` (preserving existing non-empty `record.slug`), and removes the prior `XXXX-*.md` file.
* `adrkeep deprecate <id_or_path> [--reason "..."] [--stage] [--no-stage] [--commit]`:
  * Allowed only from `accepted` (`Invariant I3`; otherwise `INVALID_STATE_TRANSITION`). Sets `status: deprecated`, updates `date`, and records optional reason.
* `adrkeep supersede <old_id> <new_id> [--accept] [--stage] [--no-stage] [--commit]`:
  * Validates `<old_id>` is `accepted` and `<new_id>` is `accepted` (or `--accept` promotes a `proposed` `<new_id>` before superseding).
  * Validates no self-loop, existing graph corruption, or cycle exists in the `supersedes` / `superseded_by` DAG (`Invariant I2`; emits `ADR009` before mutating disk).
  * Stage-then-persist updates both `<old_id>` (`status: superseded`, `superseded_by: <new_id>`) and `<new_id>` (`supersedes` appends `<old_id>`), preserving Format v1 (`* Supersedes: ADR-<old_id>`, `* Status: superseded by ADR-<new_id>`) or Format v2 YAML frontmatter per file (`Invariant I4`).
* `adrkeep index [--mermaid]` (`pyadr toc`): Regenerates `index.md` grouping `Accepted`, `Proposed` (fixing upstream `pyadr` #146), `Superseded`, `Deprecated`, and `Rejected` records with optional `--mermaid` lineage graph. Existing `index.md` refreshes automatically when present after lifecycle mutations.
* `adrkeep sync`: Synchronizes filenames `<id>-<slug>.md` with `# <Title>` (`slug::slugify`), updating links/index safely while rejecting duplicate numeric IDs (`ADR001`).
* `adrkeep migrate [<id_or_path>] [--all] [--to-v2]`: Converts Format v1 MADR 2.1.2 ADRs to Format v2 YAML frontmatter cleanly using `migrate_v1_to_v2`.

## 2. Hardened Git CLI Operations & Compat Shims (`pyadr` / `git-adr`)

* Uses `std::process::Command::new("git")` (`shell=false`) with strict ref validation (`validate_git_ref`) and explicit `--` path delimiters—zero `libgit2-sys`, `openssl-sys`, or `GitPython` dependencies.
* Supports `git adr new|propose`, `git adr accept`, `git adr reject`, `git adr deprecate`, `git adr supersede`, `git adr commit <action> <paths...>` (requiring non-empty `paths`), `git adr helper ...`, and `pyadr helper title-slug|title-lowercase|sync-filename` (with Unicode `.to_lowercase()` for `title-lowercase` and optional target path + `git-adr` staging for `sync-filename`).
* Baseline audit gates enabled in M2: `pyadr check-adr-repo` (`adrkeep audit --compat-pyadr`, permitting `XXXX-` drafts, checking `ADR001`/`ADR002`/`ADR003`/`ADR009`) and `git adr pre-merge-checks` (`adrkeep audit --pre-merge`, additionally enforcing `ADR006` on `proposed` / `XXXX-` drafts). Explicit `--pre-merge` is always honored regardless of persona unless `--compat-pyadr` is also passed.
* `adrkeep audit --format <fmt>` validated `text` / `json` in M2 (`sarif` and `github` were subsequently implemented in M3; see `specs/003-audit-engine.md`), while unknown formats continue to fail with `INVALID_FORMAT` (exit code `2`) instead of silently falling back to `text`.
* Diagnostic error codes: `NO_PROPOSED_ADR`, `AMBIGUOUS_PROPOSED_ADR`, `INVALID_STATE_TRANSITION`, `ADR_ALREADY_EXISTS`, `ADR001`, `ADR002`, `ADR006`, `ADR009`, `GIT_ERROR`, `NOT_IMPLEMENTED_YET`, `INVALID_FORMAT`.

## 3. MCP Tools Exposed in M2

* `adr_propose(title, archetype?, context?, decision?, consequences?, owners?, deciders?, tags?, affects?)`
* `adr_accept(id_or_path?)`
* `adr_reject(id_or_path?)`
* `adr_deprecate(id_or_path, reason?)`
* `adr_supersede(old_id, new_id, accept?)`
