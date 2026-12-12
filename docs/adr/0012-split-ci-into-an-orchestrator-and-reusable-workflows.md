---
status: accepted
date: 2026-12-12
archetype: default
owners:
- '@brandon-fox'
tags:
- ci
- github-actions
affects:
- scripts/ci_changes.py
- tests/ci/**
---

# Split CI into an orchestrator and reusable workflows

## Context

`ci.yml` grew to 150 lines with eight jobs, and the rest of the checks lived in `security.yml`, `links.yml` and `docs.yml`, with the same check run twice (cargo-deny, required both times) and the SARIF job required for a deferred feature (#92). A PR ran 7 workflows. Reviewing or changing one concern meant reading the whole file, and concurrent PRs (#94, #111) collided on it.

Related: [ADR-0007](./0007-read-only-release-readiness-gates-alongside-release-please.md) (the release gates step moves to main pushes only) and [ADR-0009](./0009-choose-the-feature-test-runner-for-gherkin-scenarios.md) (the pytest-bdd runner now runs inside `rust.yml`). The pipeline itself is covered by `tests/ci/`: drift from this design (gate coverage, ruleset names, caching, timeouts, path classification) fails the CI self-test, and is treated as a bug.

Facts: required checks are matched by job name, not workflow name; a job in a reusable workflow appears as `caller job / called job`; the repo already calls `release-verify.yml` and `links.yml` as reusable workflows from `release.yml`, so the pattern works here.

## Options

* **A. One big `ci.yml`.** Simple to find, but it is the thing that grew too big.
* **B. Independent workflows per concern, each triggered on `pull_request`.** Small files, but no single place to path-filter or gate, and each carries its own required checks (what we had).
* **C. An orchestrator `ci.yml` calling reusable workflows (`rust.yml`, `wheel.yml`, `supply-chain.yml`, `links.yml`), with one gate job.** Small files, one trigger, one required check.

## Decision

**Option C.** Accepted by Brandon, 2026-12-12. `ci.yml` only decides what runs (`changes`), calls the reusable workflows and ends in `CI gate`. Each reusable workflow owns one concern and has no `pull_request` trigger of its own. Scheduled housekeeping (weekly cargo-deny, label sync) lives in `maintenance.yml`; `scorecard.yml` stays separate because Scorecard's publish step requires a minimal workflow.

## Consequences

* Good: each file is under about 160 lines and has one reason to change; a PR shows one workflow run from this repo.
* Good: duplicated cargo-deny and the SARIF job are removed.
* Trade-off: check names are nested (`Rust / Tests (macos-latest)`), so they are no longer stable required-check names; this is what the gate job in the path-filtering ADR solves.
* Trade-off: reusable workflows cannot read caller secrets implicitly; `CODACY_PROJECT_TOKEN` is passed explicitly.
* Kill criteria: if a contributor cannot find where a check is defined within a minute, or the split makes a PR slower by more than 15 s, merge the reusable workflows back.
