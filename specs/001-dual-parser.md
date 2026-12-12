# SDD Spec 001: Dual Format Parser, Config Resolution & Atomic Writer

**Milestone:** M1  
**Schemas:** [adr-frontmatter.schema.json](../schemas/adr-frontmatter.schema.json), [adr-record.schema.json](../schemas/adr-record.schema.json)  
**BDD Suites:** `tests/features/m1_dual_parser.feature`, `tests/features/pyadr_compat.feature`, `tests/features/m0_foundation.feature`

## 1. Purpose

Support both legacy `pyadr` MADR 2.1.2 records (**Format v1**) and modern YAML-frontmatter MADR 4.x records (**Format v2**) seamlessly with format-preserving in-place mutations, exact 1-indexed line offsets, and deterministic configuration merging.

## 2. Configuration Precedence (`ResolvedConfig`)

Configuration resolves from highest to lowest precedence:

1. CLI flags (`--repo-root`, `--records-dir`, `--non-interactive`, `--json`; sets `config_source = "cli"`)
2. Environment variables (`ADR_RECORDS_DIR`, `ADR_TEMPLATE_PACK_DIR`, `ADR_ID_STRATEGY`, `ADR_DEFAULT_ARCHETYPE`, `ADR_AGENT`, `ADR_BASE_BRANCH`)
3. `.adr.toml` at repository root (`[tool.adr]` or top-level `[adr]` / root keys)
4. `pyproject.toml` under `[tool.adr]`
5. Legacy `.adr` INI file (`[adr]` `records-dir = ...`)
6. Defaults (`records_dir = "docs/adr"`, `id_strategy = "draft_xxxx"`, `default_archetype = "default"`, `max_proposed_age_days = 30`, `scan_code_refs = true`, `base_branch = "main"`)

## 3. Dual Parsing Rules & `ADR003` Diagnostics

### 3.1 Format v2 (YAML Frontmatter)
* Triggered when file begins with `---\n` (or `---\r\n`) followed by a closing `---` fence.
* Frontmatter deserialized via `serde_yaml` into `AdrFrontmatter` validating against `schemas/adr-frontmatter.schema.json`; `date` and optional `review_after` validate strictly as calendar `YYYY-MM-DD` dates.
* Unclosed fences, YAML parse failures, or invalid dates emit an `ADR003` diagnostic with exact 1-indexed line numbers (`line_start`/`line_end`) and remediation hints.
* Markdown body scanned with `pulldown-cmark::Parser::into_offset_iter()`. Byte offsets map via precomputed newline byte index to exact 1-indexed `(line_start, line_end)` spans for every heading and section (`##`–`######`).

### 3.2 Format v1 (`pyadr` / MADR 2.1.2 Bullet Metadata)
* Auto-detected when no leading YAML frontmatter fence is present.
* Extracts first `# <Title>` heading, `* Status: <status> [optional phrase]`, `* Date: YYYY-MM-DD`, and optional `* Deciders: ...` lines (supporting `* ` or `- ` Markdown bullets) while preserving exact line numbers and relationship hints (`superseded by NNNN`, `supersedes NNNN`, `deprecated: <reason>`).
* Missing `# Title`, missing/invalid `* Status:`, or missing/invalid `* Date:` triggers an `ADR003` diagnostic with exit code `1`.

### 3.3 Unicode Slugification (`slug::slugify`)
* Applies Unicode NFKD normalization, strips combining diacritics, folds to ASCII lowercase `[a-z0-9]`, collapses non-alphanumeric runs to single `-`, and trims leading/trailing `-`.
* **Property Invariant:** `slugify(slugify(x)) == slugify(x)` for arbitrary UTF-8 input.

## 4. Format-Preserving & Atomic Writes

* Mutating a Format v1 record (`accept`, `reject`, `deprecate`, `supersede`) updates `# <Title>`, `* Status:`, and `* Date:` in-place without reformatting the rest of the Markdown file (`Invariant I4`).
* Mutating a Format v2 record updates YAML frontmatter fields while preserving the Markdown body below `# <Title>` verbatim.
* Conversion from Format v1 to Format v2 occurs only via `migrate_v1_to_v2` (`adrkeep migrate --to-v2`).
* File writes stage into a same-directory `NamedTempFile` and atomically persist over the target path.

## 5. Path Containment & CLI/MCP Surface Exposed in M1

* `resolve_adr_target` enforces strict canonical path containment inside `records_dir`: absolute paths, `..` parent traversal, files elsewhere in `repo_root` outside `records_dir`, and escaping symlinks are rejected with diagnostic `PATH_TRAVERSAL` (exit code `2`) before reading file contents. `discover_adr_files` similarly skips symlinks whose canonical target escapes `records_dir`.
* `adrkeep inspect <id_or_path> [--json]`: Resolves direct file path inside `records_dir`, 4-digit numeric ID / integer (e.g. `42` -> `0042-*`), or filename stem/slug and emits `AdrRecord` conforming to `schemas/adr-record.schema.json`.
* `adrkeep list [--status <status>] [--json]`: Discovers `*.md` records under `records_dir` (excluding `index.md`, `README.md`, `template.md`), parses all files, optionally filters by status, and emits `Vec<AdrRecord>` (or aggregated `ADR003` diagnostics with exit code `1`).
* MCP stdio tools: `adr_get(id_or_path)` and `adr_list(status?)`.

