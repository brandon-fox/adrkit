# Tasks: Fleet Aggregation (`adrkeep fleet-summarize`)

## 1. SDD & Contracts
- [ ] Review and validate `openspec/changes/fleet-summarize/` with `OPENSPEC_TELEMETRY=0 DO_NOT_TRACK=1 openspec validate --all --strict`.
- [ ] Document `fleet-summarize` `data` payload in `schemas/cli-envelope.schema.json` (if needed).

## 2. BDD Scenarios
- [ ] Add `tests/features/fleet_summarize.feature` covering valid manifest, missing repo path, unreadable ADR file (`ok: false`, non-zero), `text`/`json`/`markdown` formats, waiver and stale-draft counts (30/31-day boundary), unparseable ADRs, and audit-error exit code `0`.

## 3. TDD Implementation
- [ ] Expose parsed records from the audit run (no second parse) for status, waiver and stale-draft counts.
- [ ] Add `fleet.toml` manifest parser and `FleetSummary` aggregator in `crates/adrkeep-core` with unit tests.
- [ ] Wire `fleet-summarize` subcommand (`--manifest`, `--format`) in `crates/adrkeep-cli` with integration tests.
- [ ] Verify `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `adrkeep audit --pre-merge --deny-warnings --format json`.
