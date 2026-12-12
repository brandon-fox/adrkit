# Design: Fleet Aggregation (`adrkeep fleet-summarize`)

## Manifest Format (`fleet.toml`)
`fleet.toml` explicitly lists the repositories to scan, avoiding accidental directory traversal:

```toml
[[repos]]
name = "payments-service" # optional; defaults to directory name
path = "../payments-service"
```

Relative `path` entries are resolved relative to the directory containing `fleet.toml`.

## Execution & Aggregation Flow
1. Parse and validate `fleet.toml` (fail with non-zero exit if missing, unreadable, or malformed).
2. Verify every listed repository `path` exists and is a readable directory (fail with non-zero exit if any path is missing or unreadable).
3. Run the existing `adrkeep` audit engine on each repository in-process (no subprocess spawning, preserving `< 10ms` per-repo overhead and zero external dependencies). ADR discovery is non-recursive: only `*.md` files directly in the repository's `records_dir` are read, so subdirectories are never scanned. An ADR file that cannot be read fails the scan (`run_audit` returns an I/O error), which fails the command.
4. Expose the records the audit already parsed alongside its `AuditReport` (one parse per file; `AuditReport` alone carries no status or waiver data), and aggregate per-repo results into a `FleetSummary`:
   - `repos`: per-repo name, path, `total_adrs`, `unparseable`, counts by status (`proposed`, `accepted`, `deprecated`, `superseded`, `rejected`), `active_waivers`, `expired_waivers`, `stale_drafts`, and audit `errors` / `warnings`.
   - `totals`: fleet-wide sums across all listed repositories.

## Metric Definitions
All date comparisons use the same `today` as the audit run, and each repository's own resolved config.
- `total_adrs`: ADR files discovered in `records_dir`, parseable or not.
- `unparseable`: discovered files that fail to parse. They count toward `total_adrs` only; they are excluded from status, waiver and stale-draft counts. Their parse errors already appear in audit `errors`.
- Status counts: parsed records by frontmatter `status`.
- Waiver: an `accepted` record with a `review_after` date. It is **expired** when `today > review_after` (the `ADR008` predicate) and **active** otherwise.
- `stale_drafts`: `proposed` records whose age in days since `date` is strictly greater than the repository's `max_proposed_age_days` (the `ADR007` predicate). Records with an unparseable `date` are not stale.
- `errors` / `warnings`: the audit's `error_count` / `warning_count` (grandfathered findings excluded).

## Output Formats
- `text` (default): Human-readable table/summary of per-repo and fleet-wide metrics.
- `json`: Standard `cli-envelope.schema.json` envelope with `command: "fleet-summarize"` and `data` containing `repos` and `totals`.
- `markdown`: GitHub-flavored Markdown table suitable for PR comments and governance dashboards.

## Exit Code Semantics
- `0`: `fleet.toml` is valid and all listed repositories were scanned without I/O/access errors, even if individual repositories contain ADR audit errors or warnings.
- Non-zero: `fleet.toml` is missing/invalid, any listed repository path is missing/unreadable, or a scan-time I/O/access failure occurs (e.g., an unreadable ADR file in `records_dir`). With `--format json`, failures still emit a `cli-envelope` with `ok: false`, `command: "fleet-summarize"` and an error diagnostic naming the failing path; no partial summary is reported.
