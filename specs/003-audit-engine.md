# SDD Spec 003: Sandboxed Templates & Parallel Audit Engine

**Milestone:** M3  
**Schemas:** [audit-report.schema.json](../schemas/audit-report.schema.json), [adr-frontmatter.schema.json](../schemas/adr-frontmatter.schema.json), [cli-envelope.schema.json](../schemas/cli-envelope.schema.json)  
**ERD Invariants:** `I5` (Bounded waiver TTL)  
**BDD Suites:** `tests/features/audit_archetypes.feature`, `tests/features/m3_templates_and_reporters.feature`

## 1. 3-Tier Sandboxed `minijinja` Template Resolution

Templates render inside an isolated `minijinja::Environment` configured with `set_fuel(Some(50_000))` and no filesystem loader (`include`/`extends` path escapes rejected). Each archetype pairs `template.md.j2` with an optional declarative `schema.yaml`:

1. **Tier 1 — Repo-Local Overrides:** `<records_dir>/.templates/<archetype>/` (`template.md.j2` + optional `schema.yaml`, falling back to `<records_dir>/template.md` for `legacy-madr2`).
2. **Tier 2 — Organization Template Pack:** `<template_pack_dir>/<archetype>/` (configured in `.adr.toml` / `ADR_TEMPLATE_PACK_DIR`) or `$XDG_CACHE_HOME/adrkeep/packs/<archetype>/` (local cache only; never performs implicit network I/O during `propose`, `audit`, or `mcp`).
3. **Tier 3 — Built-In Archetypes:** `default`, `legacy-madr2`, `security-waiver` (`max_ttl_days: 180`), `data-contract`, `vendor-eval`, `rfc-lite`.

### CLI Template Commands
* `adrkeep templates list [--json]`: Lists active archetypes with resolved tier, summary, TTL bounds, required frontmatter keys, and required Markdown headings.
* `adrkeep templates show <archetype> [--json]`: Displays resolved archetype template metadata and constraints.
* `adrkeep propose "<Title>" --type <archetype> [--owner ...] [--decider ...] [--tag ...] [--affects ...] [--review-after YYYY-MM-DD] [--from-json <path>]`: Renders and writes the draft using the resolved archetype.

## 2. Full Audit Rule Catalog (`ADR001`–`ADR011`)

| Rule ID | Default Severity | Grandfatherable | Summary |
| :--- | :--- | :--- | :--- |
| `ADR001` | `error` | No | Duplicate 4-digit numeric ID across ADR files. |
| `ADR002` | `error` | Slug only (`--fix` supported) | Filename prefix/status mismatch or title-slug drift (`--fix` renames files cleanly). |
| `ADR003` | `error` | No | Missing or malformed `title`, `status`, or ISO-8601 `date`. |
| `ADR004` | `error` | Yes | Unknown archetype, missing/wrong-typed frontmatter key, `max_ttl_days` breach (`I5`), invalid glob, or missing required `##` heading declared in `schema.yaml`. |
| `ADR005` | `error` | Yes | Unfilled template placeholder (`TBD`, `TODO`, `YYYY-MM-DD`, `[short title`, `[Describe`, `[option 1]`) outside fenced code blocks. |
| `ADR006` | `error` | No (`--pre-merge` only) | Unmerged `proposed` / `XXXX-*` ADR detected under `--pre-merge` (`git-adr pre-merge-checks`). |
| `ADR007` | `warning` | No | `proposed` ADR older than `max_proposed_age_days` (default `30`). |
| `ADR008` | `error` / `warning` | No | `accepted` ADR with `review_after < today` (`error` when archetype enforces `max_ttl_days`, else `warning`). |
| `ADR009` | `error` | No | Broken, asymmetric, non-`accepted` active successor, or cyclic `supersedes`/`superseded_by` link (`I2`). |
| `ADR010` | `warning` | Yes | `affects:` glob matches zero non-ignored repository files (`ignore` + `globset`). |
| `ADR011` | `warning` | No | In-code `ADR-\d{4}` citation points to `rejected`, `deprecated`, `superseded`, or missing ADR. |

## 3. Grandfathering, Fix & Reporters

* `enforce_strict_after_id` and `enforce_strict_after_date` mark `ADR002` (slug drift), `ADR004`, `ADR005`, and `ADR010` findings on older records as `is_grandfathered = true` without contributing to `error_count`/`warning_count`.
* `--compat-pyadr` (`pyadr check-adr-repo`) runs legacy structural parity checks (`ADR001`, `ADR002` prefix check, `ADR003`, `ADR009`) while permitting `XXXX-` drafts.
* Reporters: `--format text`, `--format json` (`schemas/cli-envelope.schema.json` wrapping `schemas/audit-report.schema.json`), `--format sarif` (SARIF v2.1.0), and `--format github` (`::error` / `::warning` workflow annotations).
* MCP tools: `adr_audit(pre_merge?, compat_pyadr?, fix?)` and `adr_list_templates()`.
