# Dual Parser Specification

## Purpose

Resolves repository ADR configuration deterministically, enforces canonical path containment, and parses/writes both legacy MADR 2.1.2 (Format v1) and YAML-frontmatter (Format v2) records with exact 1-indexed spans.

## Requirements

### Requirement: Six-tier configuration precedence and config command

`ResolvedConfig::load` SHALL merge settings from CLI (`--repo-root`, `--records-dir`, setting `config_source = "cli"`), `ADR_*` env vars, `.adr.toml`, `pyproject.toml` `[tool.adr]`, `.adr` INI, `.git/config` INI, and defaults (`records_dir = "docs/adr"`, `id_strategy = "draft-xxxx"`/`"draft_xxxx"`). `adrkeep config [list|get|set]` MUST read or update config cleanly.

#### Scenario: Legacy INI overridden by .adr.toml and environment
- **WHEN** a repository defines `.adr` (`records-dir = doc/decisions`), `.adr.toml` (`records_dir = "docs/adr"`), and `ADR_RECORDS_DIR=arch/adr`
- **THEN** `adrkeep config --json` reports `records_dir = "arch/adr"` while `--records-dir` overrides all file/env tiers with `config_source = "cli"`

### Requirement: Format v2 YAML frontmatter parsing

When a record begins with `---`, the parser MUST deserialize frontmatter into `AdrFrontmatter`, validate strict calendar `YYYY-MM-DD` dates, and map Markdown sections via `pulldown-cmark` to exact 1-indexed `(line_start, line_end)` spans; malformed frontmatter or dates SHALL emit `ADR003`.

#### Scenario: Invalid calendar date emits line-accurate ADR003
- **WHEN** a Format v2 record specifies `date: 2026-02-30`
- **THEN** parsing fails with code `ADR003`, exit code `1`, and `line_start` pointing to the `date:` line

### Requirement: Format v1 MADR 2.1.2 compatibility

When no leading YAML fence exists, the parser MUST extract `# <Title>`, `* Status:`, `* Date:`, optional `* Deciders:`/`* Supersedes:` bullets, and inline supersession phrases (`superseded by NNNN`); missing required headers SHALL emit `ADR003`.

#### Scenario: Legacy MADR 2.1.2 record preserves metadata and relations
- **WHEN** `adrkeep inspect` parses a Format v1 record containing `* Status: accepted` and `* Supersedes: ADR-0001`
- **THEN** it emits `format_version = "v1_madr2"` and a `supersedes` link to `"0001"`

### Requirement: Idempotent Unicode slugification

`slug::slugify` MUST NFKD-normalize input, strip combining diacritics, fold to lowercase ASCII `[a-z0-9]`, collapse non-alphanumeric runs to single `-`, and trim edge hyphens so `slugify(slugify(x)) == slugify(x)`.

#### Scenario: Accented title normalizes deterministically
- **WHEN** `slugify` processes `"Café API v2 — Deprecate"`
- **THEN** it produces `"cafe-api-v2-deprecate"` with zero leading, trailing, or consecutive hyphens

### Requirement: Format-preserving atomic writes

Lifecycle mutations MUST preserve Format v1 bullet layout or Format v2 Markdown body (`I4`), convert v1 to v2 only via `adrkeep migrate`, and stage writes via a same-directory `NamedTempFile` persisted atomically. The Format v1 header region ends at the first section heading the Markdown reader recognises (ATX or Setext, never inside a code fence).

#### Scenario: Format v1 status update leaves prose untouched
- **WHEN** a Format v1 record transitions from `proposed` to `accepted`
- **THEN** only `* Status:` and `* Date:` update in-place while all body sections remain byte-identical

#### Scenario: Setext section heading bounds the v1 header
- **WHEN** a Format v1 record whose `Context` section uses a `-------` underline and contains `* Status: example in body` is accepted
- **THEN** the body line `* Status: example in body` is unchanged

### Requirement: Canonical path containment, inspection, and discovery

`resolve_adr_target` and `discover_adr_files` MUST confine reads inside canonical `records_dir`, rejecting absolute paths, `..` traversal, or escaping symlinks with `PATH_TRAVERSAL` (exit `2`). `adrkeep inspect` and `adrkeep list` SHALL emit `AdrRecord` payloads matching `schemas/adr-record.schema.json`.

#### Scenario: Traversal outside records_dir is blocked before reading
- **WHEN** `adrkeep inspect ../../etc/passwd --json` or `adr_get` receives a path escaping `records_dir`
- **THEN** execution fails with `PATH_TRAVERSAL` and exit code `2` without reading external files

### Requirement: records_dir stays inside the repository root

`ResolvedConfig` MUST reject an effective `records_dir` (after CLI overrides, and any value given to `config set`) that is absolute, contains `..`, is a dangling symlink, or resolves through a symlink outside the canonical repository root, failing with `CONFIG_ERROR` (exit `2`) before any read or write. `--records-dir` and `config set` SHALL still work when the stored value is invalid, so it can be overridden or repaired.

#### Scenario: Config pointing records_dir outside the repository is refused
- **WHEN** `.adr.toml` sets `records_dir = "../victim"` and `adrkeep index --json` runs
- **THEN** execution fails with `CONFIG_ERROR` and exit code `2`, and nothing is written outside the repository
