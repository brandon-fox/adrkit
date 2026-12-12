---
status: accepted
date: 2026-12-12
archetype: default
owners:
- '@brandon-fox'
tags:
- ci
- branch-protection
affects:
- scripts/ci_changes.py
- tests/ci/**
---

# Path-filter CI inside one workflow and require a single gate job

## Context

Most PRs do not need every check: a docs edit does not need macOS and Windows builds, a workflow edit does not need the Rust suite. But GitHub blocks a merge on a required check that never reports, and a workflow skipped by a `paths:` trigger never reports. A job skipped by `if:` does report (as passed), except matrix jobs, which report their unexpanded name (`Rust tests (${{ matrix.os }})`) and so can never match a required context. Code scanning also waits for results from each required tool, so zizmor must report on every PR. Docs drift checks live in `cargo test` and read `docs/` and the README, so docs changes must still run the Linux tests.

## Options

* **A. `paths:` filters on workflows, requiring each check by name.** Blocks merges when filtered out; rejected.
* **B. A third-party path filter action (`dorny/paths-filter`) plus `if:` on jobs.** Works, adds an action and a supply-chain surface for a small job.
* **C. A small in-repo script (`scripts/ci_changes.py`) classifies changed files; `if:` on jobs; one always-running `CI gate` job that passes when every needed job succeeded or was skipped, and is the only required CI check.** No new action; the rules are reviewable and testable.

## Decision

**Option C.** Accepted by Brandon, 2026-12-12.

* Groups: `code` (Rust suite on three OSes, coverage), `docs` (Linux tests, spec validation, governance audit, links), `wheel`, `deny`. Unknown paths run everything, so a new file can never skip a check by accident. Main pushes and manual runs always run everything. Changes to the CI definition itself run everything.
* zizmor always runs on PRs.
* Draft PRs run only fast feedback (specs, lint, Linux tests, cargo-deny, zizmor, links, self-test). macOS, Windows, coverage, wheels and the docs site build wait for `ready_for_review`, which starts a fresh full run; a draft cannot merge, so the gate is not needed earlier.
* Required checks become `CI gate`, `Conventional PR title`, `pre-commit.ci - pr`, `Analyze (rust)`, `Analyze (python)`; the `adrkeep` code-scanning tool is dropped with the SARIF job (deferred, ADR-0008). Because renamed jobs would never report on the old ruleset, the new `main.json` is imported before the restructuring PR merges.

## Consequences

* Good: docs-only PRs skip the macOS/Windows/wheel/coverage jobs; required checks drop from 15 to 5; renaming a job no longer breaks the ruleset.
* Trade-off: a gate hides which individual job is required; the gate's log lists each job result.
* Trade-off: a misclassified path can skip a needed check. Mitigation: the allowlist errs toward running everything, and every main push runs the full suite.
* Kill criteria: if a regression reaches main that a skipped job would have caught, or any PR is blocked by a check that never reports, revert to running everything on PRs (set all groups true) and keep the gate.
