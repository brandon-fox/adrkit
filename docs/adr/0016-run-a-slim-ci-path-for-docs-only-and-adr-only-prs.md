---
status: accepted
date: 2026-12-12
archetype: default
owners:
- '@brandon-fox'
affects:
- scripts/ci_changes.py
- tests/ci/**
supersedes:
- '0014'
---

# Run a slim CI path for docs-only and ADR-only PRs

## Context

[ADR-0014](./0014-run-only-fast-ci-checks-on-draft-prs-and-the-full-set-on-ready-for-review.md) path-filters CI into `code`, `docs`, `wheel` and `deny` groups, but any docs change still ran OpenSpec validation and the full Linux `cargo test --workspace` plus pytest-bdd, because the docs drift checks and the governance audit lived in that job. An ADR-only PR (PR 132: one ADR and its index) therefore started the same Rust job set as a code change. Only the audit needs the built binary, and only three test binaries read `docs/` or `openspec/`.

## Decision

**Docs-only and ADR-only PRs run a slim path.** Requested by Brandon, 2026-12-12 (#133). Supersedes ADR-0014.

* `scripts/ci_changes.py` classifies into seven groups: `code` (lint, three-OS tests, coverage), `linux` (full Linux cargo test, pytest-bdd, audit), `docs` (links, docs build, governance audit), `doctests` (`docs_examples`, `cli_reference`, `sdd_contracts`), `specs` (OpenSpec validation), `wheel`, `deny`.
* `docs/adr/*` alone runs `docs`. Other docs, mkdocs and README add `doctests`. `openspec/*` adds `doctests` and `specs`. Agent context files run `docs`.
* The slim path never runs lint, the macOS/Windows matrix, coverage, wheels or cargo-deny. The audit runs in a `docs-checks` job with the identical command used by the full Linux job.
* Everything ADR-0014 decided about drafts, the single `CI gate`, always-on zizmor and required checks carries over unchanged, with unknown paths, main pushes and CI-definition changes running everything. Required checks are now `CI gate`, `Conventional PR title`, `pre-commit.ci - pr`, `Analyze (rust)`, `Analyze (python)`, `CodeQL` and `zizmor`; the code scanning rule was removed because it stalled merges (PR 115).
* `Analyze (rust)` comes from CodeQL default setup and still runs on every PR; a workflow filter cannot shorten it.

## Consequences

* Good: an ADR-only PR skips cargo tests, BDD, lint, matrix, wheels and coverage.
* Trade-off: the audit and the doc tests are split from `cargo test`, so they must stay the same commands; `tests/ci` asserts the classification and that docs-only never runs the heavy groups.
* Kill criteria: revert if a docs-only PR merges that would have failed the full suite, or if the slim path is not at least 40% faster than the full path for an ADR-only PR, measured on the first two.
