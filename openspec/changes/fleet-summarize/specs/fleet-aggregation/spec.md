# Fleet Aggregation Specification

## ADDED Requirements

### Requirement: Fleet Manifest Ingestion
`adrkeep fleet-summarize` SHALL read a `fleet.toml` manifest (defaulting to `./fleet.toml`, overridable via `--manifest <path>`) that lists local repository paths to audit.

#### Scenario: Valid fleet manifest with multiple repositories
- **WHEN** `adrkeep fleet-summarize` runs with a valid `fleet.toml` listing two readable repositories
- **THEN** it scans both repositories and exits with code `0`

#### Scenario: Missing or unreadable repository path in manifest
- **WHEN** `adrkeep fleet-summarize` runs with a `fleet.toml` containing a non-existent or unreadable repository path
- **THEN** it reports the path error and exits with a non-zero code

### Requirement: Multi-Format Fleet Reporting
`adrkeep fleet-summarize` SHALL support `--format text` (default), `--format json` (conforming to `schemas/cli-envelope.schema.json`), and `--format markdown`, reporting per-repo and fleet-wide totals for status counts, `active_waivers`, `expired_waivers`, `stale_drafts`, and audit `errors` / `warnings`.

#### Scenario: JSON output conforms to CLI envelope
- **WHEN** `adrkeep fleet-summarize --format json` runs on a valid manifest
- **THEN** stdout is a valid JSON object matching `schemas/cli-envelope.schema.json` with `ok: true`, `command: "fleet-summarize"`, and aggregated `repos` and `totals` in `data`

#### Scenario: Waiver and stale draft metrics are aggregated accurately
- **WHEN** `adrkeep fleet-summarize --format json` runs on repositories containing active waivers, expired waivers, and stale drafts
- **THEN** each repo entry and fleet `totals` include accurate `active_waivers`, `expired_waivers`, and `stale_drafts` counts

#### Scenario: Markdown output renders governance table
- **WHEN** `adrkeep fleet-summarize --format markdown` runs on a valid manifest
- **THEN** stdout contains a Markdown table summarizing per-repo and fleet-wide ADR counts and audit findings

### Requirement: Audit Findings Do Not Fail Aggregation
Completed scans with repository-level ADR audit errors or warnings SHALL be aggregated into the summary without causing `fleet-summarize` to exit non-zero, whereas scan-time I/O or access failures SHALL exit non-zero.

#### Scenario: Repository with ADR audit errors
- **WHEN** a listed repository has `ADR001` or `ADR004` audit errors
- **THEN** `fleet-summarize` includes those error counts in the repo and fleet totals and exits with code `0`

#### Scenario: Scan-time access failure inside a readable repository
- **WHEN** a listed repository directory is readable but contains an unreadable ADR file or subdirectory
- **THEN** `fleet-summarize` reports the access error and exits with a non-zero code
