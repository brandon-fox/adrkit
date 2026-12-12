---
status: superseded
date: 2026-12-12
archetype: default
owners:
- '@brandon-fox'
tags:
- ci
- draft-prs
affects:
- scripts/ci_changes.py
- tests/ci/**
supersedes:
- '0011'
superseded_by: '0016'
---

# Run only fast CI checks on draft PRs and the full set on ready for review

## Context

[ADR-0011](./0011-path-filter-ci-inside-one-workflow-and-require-a-single-gate-job.md) path-filters CI inside `ci.yml` and requires a single `CI gate`. It did not say what a draft PR should run. Drafts are work in progress and push often, and a draft cannot be merged, so the macOS and Windows test matrix, coverage upload, three-OS wheel builds and the docs site build mostly burn runner time and cache quota on commits that will change again. `ready_for_review` is not a default `pull_request` trigger type, so promoting a draft started no new run.

## Decision

**Drafts run fast feedback only; promoting a draft starts the full run.** Accepted by Brandon, 2026-12-12. Supersedes ADR-0011.

* Draft PRs run: spec validation, lint (fmt, clippy, rustdoc), Linux tests (docs drift checks, governance audit), cargo-deny, zizmor, links and the CI self-test.
* Draft PRs skip: macOS and Windows tests, coverage, wheel builds and the docs site build.
* `ci.yml` and `docs.yml` also trigger on `ready_for_review`, which starts a fresh full run and cancels any draft run still going (per-PR concurrency group).
* Path filtering and the gate carry over unchanged from ADR-0011, restated here because it is superseded: `scripts/ci_changes.py` classifies changed files into `code`, `docs`, `wheel` and `deny` groups (unknown paths run everything; main pushes, manual runs and changes to the CI definition run everything); zizmor always runs because code scanning waits for its results; a single always-running `CI gate` job passes when every needed job succeeded or was skipped and is the only required CI check. Required checks are `CI gate`, `Conventional PR title`, `pre-commit.ci - pr`, `Analyze (rust)` and `Analyze (python)`; matrix jobs are never required by name. No third-party path-filter action is used.

## Consequences

* Good: faster, cheaper feedback loop while a PR is a draft; fewer cache writes and runner minutes.
* Trade-off: a draft's `CI gate` can be green while slow-platform failures are still hidden. Mitigation: a draft cannot merge, and promotion triggers the full run before any merge is possible.
* Trade-off: platform-specific bugs show up later, at promotion. Authors who want early cross-platform signal can promote or run the workflow manually.
* The AI spec review workflow also skips drafts but does not start on promotion; it is slated for removal and is left as is.
* Kill criteria: if more than two PRs in a month reach `ready_for_review` and then fail only on macOS, Windows or wheel jobs that a draft would have caught earlier, run the full set on drafts again and keep the path filter.
