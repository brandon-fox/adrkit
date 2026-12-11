# SDD Spec 002: Lifecycle State Machine, Numbering & Supersession DAG

**Milestone:** M2  
**ERD Invariants:** `I1` (Draft/ID exclusivity), `I2` (Supersession DAG & reciprocity), `I3` (Monotonic terminal states), `I4` (Format preservation)  
**BDD Suites:** `tests/features/pyadr_compat.feature`, `tests/features/lifecycle_supersede.feature`

## 1. Lifecycle Transitions

* `init`: Initializes `records_dir`, initial template (Format v1 `template.md` or `.templates/`), `0000-record-architecture-decisions.md`, `index.md`, and optionally agent scaffolding (`--agents`).
* `propose <title>`:
  * Under `id_strategy = "draft_xxxx"` (default): writes `XXXX-<slug>.md` with `status: proposed` so parallel PRs never collide on sequential IDs (`Invariant I1`).
  * Under `id_strategy = "sequential"`: assigns `max_id + 1` zero-padded to 4 digits (`NNNN-<slug>.md`).
* `accept [<id_or_path>]` / `reject [<id_or_path>]`:
  * If target omitted and exactly one `XXXX-*.md` draft exists, resolves it automatically (matching `pyadr`); if 0 or >1 drafts exist, fails deterministically with a structured diagnostic (`NO_PROPOSED_ADR` / `AMBIGUOUS_PROPOSED_ADR`).
  * Transitions `proposed -> accepted` or `proposed -> rejected`, updates `date` to ISO today, assigns next 4-digit ID `NNNN`, and atomically renames `XXXX-*.md` -> `NNNN-<slug>.md`.
* `deprecate <id> [--reason "..."]`:
  * Allowed only from `accepted` (`Invariant I3`). Records `status: deprecated`, deprecation date, and optional reason.
* `supersede <old_id> <new_id>`:
  * Validates `<old_id>` is `accepted` and `<new_id>` is `accepted` (or `--accept` promotes a `proposed` `<new_id>` in the same transaction).
  * Validates no self-loop or cycle exists in the `supersedes` / `superseded_by` DAG (`Invariant I2`).
  * Atomically updates `<old_id>` (`status: superseded`, `superseded_by: <new_id>`) and `<new_id>` (`supersedes` appends `<old_id>`), preserving Format v1 or v2 syntax per file.
* `index` (`pyadr toc`): Regenerates `index.md` grouping `Accepted`, `Proposed` (fixing upstream `pyadr` #146), `Deprecated`, `Superseded`, `Rejected`, and non-standard records, with optional `--mermaid` lineage graph.

## 2. Hardened Git CLI Operations (`git-adr`)

* Uses `std::process::Command::new("git")` (`shell=false`) with explicit `--` argument delimiters before file paths and branch refs—zero `libgit2-sys` or `GitPython` dependencies.
* Supports `git adr new`, `git adr accept`, `git adr reject`, `git adr deprecate`, `git adr supersede`, `git adr commit`, `git adr helper`, and `git adr pre-merge-checks`.
