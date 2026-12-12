---
status: accepted
date: 2026-12-12
archetype: default
owners:
- '@brandon-fox'
tags:
- testing
- bdd
affects:
- tests/**
- crates/adrkeep-cli/tests/**
- deny.toml
---

# Choose the feature-test runner for Gherkin scenarios

## Context

[ADR-0002](./0002-adopt-sdd-bdd-and-tdd-verification-pyramid-from-commit-zero.md) runs `tests/features/*.feature` with `cucumber-rs`. Today that is 10 feature files, 49 scenarios and 511 steps, driven by 88 step definitions in `crates/adrkeep-cli/tests/bdd.rs` (1,245 lines of Rust). Two needs push on that choice:

1. **Readability.** Step definitions are where a contributor reads what a scenario actually does. Matching the product language (Rust) is not a requirement. Most people who will file or review scenarios come from Python teams leaving `pyadr`.
2. **Feature coverage and an issue-to-test pipeline.** Line coverage reached by feature tests should be reported apart from unit tests, and a Gherkin scenario written in an issue should become a runnable (pending) test with little manual work.

Facts checked on main at 568c9bd (2026-12-12):

* `cargo llvm-cov --test bdd` already traces the `adrkeep` binary the steps spawn: 67.7% line coverage, `main.rs` 67.5%. No extra setup.
* A Python runner gets the same tracing: `cargo llvm-cov show-env`, build the binary, run the runner against `$CARGO_LLVM_COV_TARGET_DIR/debug/adrkeep`, then `cargo llvm-cov report`. Probed with behave 1.3.3; one scenario produced 16.5% of `main.rs`.
* 13 places in `bdd.rs` call `adrkeep_core` in-process (parser, slug, config) as test oracles. A black-box runner must assert on files and JSON output instead.
* Codacy, the single coverage tracker, merges uploads; it has no per-suite flags. A separate feature-coverage number has to live in the CI job summary or an artifact.
* Runner versions: behave 1.3.3 (last release 2025-09), pytest-bdd 9.0.1 (2026-10, official Gherkin parser, needs pytest).

## Options

| | A. Keep cucumber-rs | B. behave (Python) | C. pytest-bdd (Python) |
|---|---|---|---|
| Step readability | Rust; verbose for string and JSON handling | Plain Python; runs `.feature` files as-is | Plain Python; one `scenarios("features")` call binds all files |
| Binary coverage | Works today, zero config | Works via `show-env`; about 4 CI lines | Same as B |
| Windows/macOS CI | Already in `cargo test` on both | Add `setup-python` and hashed dev deps to the matrix | Same as B |
| Tests the shipped wheel | No, debug build only | Yes, can point at the wheel's binary in the existing wheel-smoke jobs | Same as B |
| Parallel runs | Yes (49 scenarios in ~46 s with coverage) | No built-in parallel | Yes, with pytest-xdist |
| Undefined-step stubs for the issue pipeline | Reports skipped steps; no snippets | Prints step snippets | `--generate-missing` |
| One-time cost | None | Port 88 steps; replace 13 in-process oracles | Same as B |

## Decision

**Option C: pytest-bdd driving the `adrkeep` binary as a black box** (chosen by Brandon, 2026-12-12).

* Feature tests exercise only the public CLI (binary or installed wheel), which is what BDD should verify, and the 13 in-process oracles become output assertions.
* Python step definitions are shorter and readable by the audience filing scenarios; `.feature` files stay unchanged.
* pytest-bdd over behave: it is maintained more recently, uses the official Gherkin parser (same dialect GitHub issues will contain), and runs in parallel.
* Feature coverage: the coverage job builds an instrumented binary, runs the Python suite against it, and publishes a separate feature-only LCOV and summary in the job summary; Codacy keeps the combined number.
* The port happens in one PR that deletes `bdd.rs` and the `cucumber` dev-dependency, so there is never a second runner. This amends the BDD bullet of ADR-0002.

## Consequences

* Good: readable steps; black-box tests that can run against the released wheel on all three OSes; a clean base for turning issue Gherkin into pending tests.
* Good: drops `cucumber` and `tokio` from dev-dependencies. The `humantime` advisory waiver (RUSTSEC-2026-0542) stays, because `trycmd` also pulls it in.
* Trade-off: Python dev dependencies (pytest, pytest-bdd and their deps) pinned with hashes in CI; contributors need Python 3.12+ to run feature tests locally (already needed for the wheel smoke test).
* Trade-off: a one-time port of 1,245 lines of working Rust. This is a rewrite of a suite that passes today; the gain is readability and wheel testing, not new coverage.
* Kill criteria: abandon the port and keep cucumber-rs if (1) the ported suite takes more than twice as long in CI as today, (2) Windows needs per-OS step branches in more than three steps, or (3) the port PR is not merged by 2027-01-15.
