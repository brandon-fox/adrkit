# SDD Spec 003: Sandboxed Templates & Parallel Audit Engine

**Milestone:** M3  
**ERD Invariants:** `I5` (Bounded waiver TTL)  
**BDD Suite:** `tests/features/audit_archetypes.feature`

## 1. 3-Tier Sandboxed `minijinja` Template Resolution

Templates always render inside `minijinja`'s sandboxed environment (`template.md.j2`) paired with an optional `schema.yaml`:

1. **Repo-local overrides:** `<records_dir>/.templates/<archetype>/` (falling back to `<records_dir>/template.md` for `pyadr` compatibility).
2. **Organization template pack:** Configured via `template_pack_dir` or synced explicitly via `adrkeep templates sync` into `$XDG_CACHE_HOME/adrkeep/packs` (no implicit network I/O during `propose`, `audit`, or `mcp`).
3. **Built-in compiled archetypes:** `default`, `legacy-madr2`, `security-waiver`, `data-contract`, `vendor-eval`, `rfc-lite`.

## 2. Audit Rule Catalog (`ADR001`–`ADR011`)

| Rule ID | Default Severity | Summary |
| :--- | :--- | :--- |
| `ADR001` | `error` | Duplicate 4-digit numeric ID across ADR files. |
| `ADR002` | `error` | Filename prefix/status mismatch or title-slug drift (`--fix` supported). |
| `ADR003` | `error` | Missing or malformed `title`, `status`, or ISO-8601 `date`. |
| `ADR004` | `error` | Missing archetype frontmatter key, wrong type, `max_ttl_days` breach (`I5`), or missing required `##` heading. |
| `ADR005` | `error` | Unfilled template placeholder (`TBD`, `TODO`, `YYYY-MM-DD`, `[short title...]`). |
| `ADR006` | `error` | Unmerged `proposed` / `XXXX-*` ADR detected under `--pre-merge` (`git adr pre-merge-checks`). |
| `ADR007` | `warning` | `proposed` ADR older than `max_proposed_age_days` (default `30`). |
| `ADR008` | `error`/`warning` | `accepted` ADR with `review_after < today` (`error` for TTL waivers, `warning` otherwise). |
| `ADR009` | `error` | Broken, asymmetric, non-`accepted` successor, or cyclic `supersedes`/`superseded_by` link (`I2`). |
| `ADR010` | `warning` | `affects:` glob matches zero non-ignored repository files (`ignore` + `globset`). |
| `ADR011` | `warning` | In-code `ADR-\d{4}` citation points to `rejected`, `deprecated`, `superseded`, or missing ADR. |

## 3. Grandfathering & Reporters

* `enforce_strict_after_id` and `enforce_strict_after_date` mark `ADR004`, `ADR005`, and `ADR010` findings on older records as `is_grandfathered = true` without failing CI builds.
* Reporters: `--format text`, `--format json` (`schemas/cli-envelope.schema.json`), `--format sarif` (SARIF v2.1.0), and `--format github`.
* Performance target: `< 25 ms` p99 on 200 ADRs + 50k LOC using `ignore` parallel tree traversal.
