# Proposal: Fleet Aggregation (`adrkeep fleet-summarize`)

## Why
Per [ADR-0008](../../../docs/adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md), FR-08 (Fleet Scorecard Aggregation) was deferred past `v0.1.0` so the initial release could focus on the `pyadr` replacement core. For `v0.2.0`, platform governance leads and staff architects (Persona P3) need a deterministic, offline way to audit and summarize ADR compliance across multiple local repositories from a single manifest.

## What Changes
- Add a new `adrkeep fleet-summarize` subcommand (with `--manifest <path>` defaulting to `fleet.toml` and `--format text|json|markdown`).
- Define a `fleet.toml` manifest format listing local repository paths (and optional display names).
- Scan each listed repository directly using the existing `adrkeep` audit engine, aggregating per-repo and fleet-wide metrics (total ADRs, status breakdown, active vs. expired waivers, stale drafts, and audit error/warning counts).
- Emit `text` (default), `json` (conforming to `schemas/cli-envelope.schema.json`), and `markdown` outputs.
- Exit non-zero when `fleet.toml` is missing/invalid, any listed repository path is missing/unreadable, or a scan-time I/O/access failure occurs; completed scans with repository-level ADR audit findings are reported in the summary with exit code `0`.

## Scope Changes vs. PRD FR-08
- **Input:** FR-08 describes `fleet-summarize <reports...>` over saved JSON audit payloads. This change scans repositories listed in `fleet.toml` instead, so the summary cannot drift from the code it describes and status/waiver data (absent from `AuditReport`) is available.
- **Adoption rates:** FR-08's "adoption rates per repo" is out of scope for this change. The PRD does not define the rate's numerator or denominator, and the per-repo counts above are enough to derive one later. Revisit if a governance user asks for it.

## Impact
- **Specs:** Introduces new capability spec `openspec/specs/fleet-aggregation/spec.md`.
- **Schemas:** Extends or documents the `fleet-summarize` `data` payload under `schemas/cli-envelope.schema.json`.
- **Code:** Adds manifest parsing and fleet aggregation in `crates/adrkeep-core` and CLI subcommand wiring in `crates/adrkeep-cli`.
- **Tests:** Adds Gherkin scenarios in `tests/features/` and unit/integration tests for manifest parsing, aggregation, output formats, and exit codes.
