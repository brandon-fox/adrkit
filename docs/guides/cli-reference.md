# CLI Reference

`adrkeep` ships three command personas backed by a single binary: `adr` (primary), `pyadr`, and `git-adr`.

## Global Flags

| Flag | Default | Description |
| :--- | :--- | :--- |
| `--repo-root <PATH>` | `.` | Repository root used for config discovery and relative paths |
| `--json` | `false` | Emit machine-readable JSON matching `schemas/cli-envelope.schema.json` |
| `--non-interactive` | auto | Disable interactive prompts and `$EDITOR` (auto-enabled when `!stdin.is_terminal()`, `CI=true`, or `ADR_AGENT=1`) |

## Exit Codes

| Exit Code | Meaning |
| :--- | :--- |
| `0` | Success (or audit warnings without `--deny-warnings`) |
| `1` | Domain/governance failure: audit errors, invalid state transition, DAG cycle, `ADR003` parse error, or warnings with `--deny-warnings` |
| `2` | Usage, configuration, I/O, or missing/ambiguous target error |

---

## Discovery & Inspection (M0–M1)

### `adrkeep capabilities`
Prints supported personas, output formats, command readiness statuses, `ADR001`–`ADR011` definitions, and `ResolvedConfig`.

### `adrkeep schema <NAME>`
Prints an embedded Draft 2020-12 JSON Schema offline:
`frontmatter` | `envelope` | `context` | `capabilities` | `record` | `lifecycle` | `audit`.

### `adrkeep config`
Prints resolved repository configuration (`records_dir`, `config_source`, `id_strategy`, `default_archetype`, `base_branch`).

### `adrkeep inspect <TARGET>`
Resolves and parses a single ADR by numeric ID (`42` or `0042`), filename stem, slug, or file path.

### `adrkeep list [--status <STATUS>]`
Discovers and parses all ADR files in `records_dir`, optionally filtering by `proposed`, `accepted`, `rejected`, `deprecated`, or `superseded`.

---

## Lifecycle Commands (M2, M4)

### `adrkeep init [--format v2|v1] [--agents] [--mcp]`
Creates `records_dir`, `0000-record-architecture-decisions.md` (when absent), `index.md`, and `.adr.toml` (`v2`) or `template.md` (`v1`). Under `git-adr`, initializes git if not inside a work tree.

* `--agents`: Writes `.agents/skills/adr/SKILL.md`, idempotently inserts a managed `adrkeep` block into `AGENTS.md`, and implies `--mcp`.
* `--mcp`: Merges `"mcpServers": { "adrkeep": { "command": "adr", "args": ["mcp"] } }` into `.mcp.json` while preserving unrelated server entries.

### `adrkeep propose <TITLE...> [OPTIONS]` (alias: `new`)
Creates `XXXX-<slug>.md` (or `NNNN-<slug>.md` under `sequential`).

* `--type <ARCHETYPE>` (alias `--archetype`): Choose archetype (`default`, `security-waiver`, `data-contract`, etc.).
* `--from-json <PATH>`: Load `title`, `archetype`, `review_after`, `context`, `decision`, `consequences`, `owners`, `deciders`, `tags`, `affects`.
* `--owner`, `--decider`, `--tag`, `--affects`, `--review-after <YYYY-MM-DD>`: Supply metadata directly on CLI.
* `--branch` / `--no-branch`, `--stage` / `--no-stage`, `--commit`: Git workflow automation.

### `adrkeep accept [<TARGET>] [--stage|--no-stage] [--commit]`
### `adrkeep reject [<TARGET>] [--stage|--no-stage] [--commit]`
Promotes a `proposed` ADR to `accepted` or `rejected` and assigns the next 4-digit ID. Auto-resolves the sole `proposed` ADR when `<TARGET>` is omitted.

### `adrkeep deprecate <TARGET> [--reason <TEXT>] [--stage|--no-stage] [--commit]`
Transitions an `accepted` ADR to terminal `deprecated` status.

### `adrkeep supersede <OLD_TARGET> <NEW_TARGET> [--accept] [--stage|--no-stage] [--commit]`
Atomically links `<OLD_TARGET>` (`superseded_by`) and `<NEW_TARGET>` (`supersedes`) after validating DAG acyclicity (`Invariant I2`). Pass `--accept` to promote a `proposed` replacement in the same transaction.

### `adrkeep index [--mermaid]` (alias: `toc`)
Regenerates `<records_dir>/index.md` grouped by status (`Accepted`, `Proposed`, `Superseded`, `Deprecated`, `Rejected`).

### `adrkeep sync`
Renames ADR files whose filenames drifted from `# <Title>` (`slug::slugify`).

### `adrkeep migrate [<TARGET>] [--all] [--to-v2] [--dry-run]`
Converts legacy Format v1 (`MADR 2.1.2`) files into Format v2 YAML frontmatter. Pass `--dry-run` to preview affected records and target sizes without writing files or refreshing `index.md`.

### `adrkeep commit <ACTION> <PATHS...> [--message <TEXT>]`
Stages paths and creates a standardized `docs(adr): <action>` git commit.

### `adrkeep helper <SUBCOMMAND> [ARGS...]`
Legacy compatibility helpers: `title-slug <text>`, `title-lowercase <text>`, `sync-filename`.

---

## Templates & Audit (M3)

### `adrkeep templates list`
### `adrkeep templates show <NAME>`
Inspect resolved 3-tier archetypes, TTL bounds, required frontmatter keys, required headings, and template contents.

### `adrkeep audit [OPTIONS]` (alias: `check-adr-repo`)
Runs the `ADR001`–`ADR011` audit suite.

* `--compat-pyadr`: Legacy structural mode permitting `XXXX-` drafts (`pyadr check-adr-repo`).
* `--pre-merge`: Fails on `proposed` / `XXXX-` drafts (`ADR006`).
* `--fix`: Repairs `ADR002` filename/slug drift before auditing.
* `--deny-warnings`: Returns exit code `1` if any non-grandfathered warnings exist.
* `--format <text|json|sarif|github>`: Output format (`text` default).

### `adrkeep pre-merge-checks`
Shortcut for `adrkeep audit --pre-merge` used by `git-adr`.

---

## Agent Context & MCP (M0, M4)

### `adrkeep context [PATHS...] [--diff <BASE>] [--token-budget <N>]`
Resolves token-budgeted active `accepted` decisions and `do_not_follow` guardrails (`rejected`, `deprecated`, `superseded`) matching queried file paths, `--diff <BASE>` changed/untracked files, or in-code `ADR-NNNN` citations (`Invariant I6`).

* `--diff <BASE>`: Collects committed (`<BASE>...HEAD`), unstaged, staged, and untracked paths via git.
* `--token-budget <N>`: Maximum output budget in estimated tokens (default `2000`, minimum `100`).
* When a scoped `superseded` ADR chains to an `accepted` replacement, surfaces the replacement in `active_decisions` while retaining the obsolete ADR in `do_not_follow`.

### `adrkeep mcp`
Starts the built-in stdio JSON-RPC 2.0 MCP server (12 tools, `adr://` resources/templates, and prompts).
