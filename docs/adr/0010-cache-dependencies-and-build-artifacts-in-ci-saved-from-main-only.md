---
status: accepted
date: 2026-12-12
archetype: default
owners:
- '@brandon-fox'
tags:
- ci
- caching
affects:
- tests/ci/**
---

# Cache dependencies and build artifacts in CI, saved from main only

## Context

Release-profile wheel builds on macOS and Windows had no cache and were the slowest PR jobs (156 s Windows, 112 s macOS on a warm run, 2026-12-12) while the debug test jobs already used `Swatinem/rust-cache`. GitHub caches are scoped by branch: a PR can read its base branch's caches, not another PR's. The repository cache quota is 10 GB, and Windows Rust caches are large.

## Options

* **A. Cache everywhere on every branch.** Maximum hits for re-pushes to one PR, but each PR writes its own copies and evicts main's warm entries from the quota.
* **B. Cache restore everywhere, save only on `main`.** Every PR starts from main's warm cache; PR pushes rebuild only workspace crates.
* **C. No dependency cache, rely on faster runners.** Not available on the free tier.

## Decision

**Option B.** Accepted by Brandon, 2026-12-12. `Swatinem/rust-cache` with `save-if: github.ref == 'refs/heads/main'` in every job that compiles (lint, test, coverage, wheel, docs, autofix); `setup-python` `cache: pip` keyed on the hash-pinned requirements files. Debug and release profiles get separate caches because jobs differ. Cancel superseded PR runs (`cancel-in-progress`) so stale builds do not hold runners.

## Consequences

* Good: first run of a PR is warm as long as main's last run succeeded; main's entries are not evicted by PR churn.
* Trade-off: a PR that changes `Cargo.lock` rebuilds the changed dependencies on every push, since it never saves a cache.
* Trade-off: caching depends on a green `main` push; a failing main leaves a stale cache.
* Kill criteria: if the median PR wall-clock is not at least 20% below the 2026-12-12 baseline (about 183 s, 7 PRs) after 10 PRs, or the cache quota evicts main's caches weekly, revisit option A for the slowest job only.
