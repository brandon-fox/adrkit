# Templates and Audit Engine Specification

## Purpose

> **v0.1 tier:** audits and the `default`/`legacy-madr2` archetypes are supported; SARIF output and the other four archetypes are deferred.

Provides 3-tier sandboxed `minijinja` archetype templates with declarative `schema.yaml` constraints and static repository auditing (`ADR001`–`ADR011`) with grandfathering, auto-fix, and multi-format reporting.

## Requirements

### Requirement: Three-tier sandboxed minijinja archetypes

Template resolution MUST run in an isolated `minijinja::Environment` with `set_fuel(Some(50_000))`, no filesystem loader, and zero runtime network calls across Tier 1 `<records_dir>/.templates/<name>/`, Tier 2 `$XDG_CACHE_HOME/adrkeep/packs/` or local org pack, and Tier 3 built-ins (`default`, `legacy-madr2`, `security-waiver`, `data-contract`, `vendor-eval`, `rfc-lite`).

#### Scenario: Repo-local template overrides built-in archetype
- **WHEN** `docs/adr/.templates/custom-rfc/template.md.j2` and `schema.yaml` exist
- **THEN** `adrkeep templates list --json` reports `custom-rfc` with `tier = "repo_local"` and `adrkeep propose --type custom-rfc` renders it

### Requirement: Core structural and link audit rules

`adrkeep audit` MUST evaluate `ADR001` (duplicate 4-digit ID), `ADR002` (prefix/status mismatch and title-slug drift, repairable via `--fix`), `ADR003` (missing/invalid core metadata), and `ADR009` (broken, asymmetric, invalid-successor, or cyclic supersession links).

#### Scenario: Audit --fix renames drifted filename to match title slug
- **WHEN** `adrkeep audit --fix --format json` runs on `0001-wrong-slug.md` titled `# Use PostgreSQL Storage`
- **THEN** the file is renamed to `0001-use-postgresql-storage.md` and the command exits `0`

### Requirement: Schema, placeholder, TTL, and pre-merge rules

`adrkeep audit` MUST enforce `ADR004` (`schema.yaml` keys, `max_ttl_days` bound `I5`, required `##` headings), `ADR005` (placeholders outside code fences), `ADR007` (stale proposals), `ADR008` (expired `review_after`), and `ADR006` (`--pre-merge` rejection of `proposed`/`XXXX-*` drafts).

#### Scenario: Expired security waiver exceeding max_ttl_days reports ADR004 and ADR008
- **WHEN** `adrkeep audit --format sarif` checks a `security-waiver` dated `2025-01-01` with `review_after: 2025-09-01` and missing `Security Risk & Mitigations`
- **THEN** it exits `1` and emits SARIF v2.1.0 containing `ADR004` (with `startLine > 1`) and `ADR008`

### Requirement: Repository scope and source citation scanning

`adrkeep audit` SHALL flag dead `affects:` globs matching zero non-ignored files (`ADR010`) and source-comment `ADR-NNNN` references to missing or non-accepted ADRs (`ADR011`), excluding `records_dir`, `openspec/`, `specs/`, `schemas/`, `tests/`, `README.md`, and `CHANGELOG.md` from `ADR011`.

#### Scenario: OpenSpec files do not trigger ADR011 stale citation warnings
- **WHEN** `openspec/specs/lifecycle-graph/spec.md` mentions a hypothetical `ADR-9999` in a bullet line and `adrkeep audit --deny-warnings --format json` runs
- **THEN** `ADR011` emits zero findings for `openspec/` and the audit exits `0`

### Requirement: Grandfathering watermarks and multi-format reporters

`enforce_strict_after_id` and `enforce_strict_after_date` MUST mark `ADR002` slug drift, `ADR004`, `ADR005`, and `ADR010` on older records as `is_grandfathered = true`; `adrkeep audit` SHALL support `--compat-pyadr`, `--deny-warnings`, and `--format text|json|sarif|github`, rejecting unknown formats with `INVALID_FORMAT` (exit `2`).

#### Scenario: Watermark suppresses strict rules on legacy records
- **WHEN** `.adr.toml` sets `enforce_strict_after_id = 45` with legacy `0010` missing headings and `0046` containing `TBD`
- **THEN** `adrkeep audit --format json` fails on `ADR005` for `0046` and emits zero active error findings for `0010`
