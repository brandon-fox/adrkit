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
3. Run the existing `adrkeep` audit engine on each repository in-process (no subprocess spawning, preserving `< 10ms` per-repo overhead and zero external dependencies).
4. Aggregate per-repo results into a `FleetSummary`:
   - `repos`: per-repo name, path, total ADRs, counts by status (`proposed`, `accepted`, `deprecated`, `superseded`, `rejected`), expired waivers, and audit `errors` / `warnings`.
   - `totals`: fleet-wide sums across all listed repositories.

## Output Formats
- `text` (default): Human-readable table/summary of per-repo and fleet-wide metrics.
- `json`: Standard `cli-envelope.schema.json` envelope with `command: "fleet-summarize"` and `data` containing `repos` and `totals`.
- `markdown`: GitHub-flavored Markdown table suitable for PR comments and governance dashboards.

## Exit Code Semantics
- `0`: `fleet.toml` is valid and all listed repository paths were scanned, even if individual repositories contain ADR audit errors or warnings.
- Non-zero: `fleet.toml` is missing/invalid, or any listed repository path is missing/unreadable.
