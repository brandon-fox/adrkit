---
status: proposed
date: 2026-12-12
archetype: default
owners:
  - "@brandon-fox"
tags:
  - "scope"
  - "release"
affects:
  - "docs/PRD.md"
  - "openspec/specs/**"
  - "README.md"
---

# Scope v0.1 to the pyadr replacement core

## Context

The PRD baseline (FR-01 to FR-08) describes a governance platform: fleet audits, SARIF, six archetypes, migration, an MCP server, and release gates. The job that actually brings teams to `adrkeep` is narrower. They run `pyadr` as a pre-commit check and as a CLI for creating and accepting ADRs, and they are stuck on Python < 3.12 with a heavy dependency tree. A first public release that corporate teams can install from a PyPI mirror is worth more than any further feature, and every extra surface adds to what must be verified (open issues #6, #7, #8, #10) before it ships.

## Decision

v0.1 is the drop-in `pyadr` replacement. Commands fall into three tiers. Nothing is deleted; tiers decide what is documented, tested on every platform, and covered by semver.

**Supported (v0.1 contract):** `init`, `propose`/`new`, `accept`, `reject`, `deprecate`, `supersede`, `index`/`toc`, `sync`, `list`, `inspect`, `audit`/`check-adr-repo` (text, json and github output), `pre-merge-checks`, `helper`, `commit`, `config`, the `pyadr` and `git-adr` personas, the `default` and `legacy-madr2` archetypes, the `--json` envelope, and the pre-commit hooks in `.pre-commit-hooks.yaml`.

**Experimental (shipped, outside semver, may change or go):** `mcp`, `context`, `capabilities`, `schema`, `init --agents`, and the read-only `release` gates (ADR-0007; release-please owns cutting releases).

**Deferred (frozen, undocumented, no new work until a user asks):** SARIF output, `migrate`, FR-08 fleet aggregation, the `security-waiver`, `data-contract`, `vendor-eval` and `rfc-lite` archetypes and org template packs.

**Platforms:** wheels and static binaries for Linux (glibc and musl, x86_64 and aarch64), macOS (x86_64 and arm64) and Windows x86_64. Before v0.1 ships, CI must run the test suite on Linux, macOS and Windows; today it runs only on Linux.

**Release bar:** v0.1.0 ships when the supported tier has no known data-loss or path-escape defect, a clean `pip install adrkeep` on Python 3.12 installs zero third-party packages on all three OSes, and the pre-commit hook plus `pyadr new/accept/toc/check-adr-repo` pass unchanged against a pyadr-format fixture repo.

## Consequences

* Good: a small, verifiable surface gets to PyPI quickly; corporate teams get the one thing they need.
* Good: open issues are triaged by tier, so experimental and deferred defects no longer block the release (security defects in shared code paths still do).
* Trade-off: PRD FR-04 (SARIF, fleet), FR-07 and FR-08 move past v0.1; the PRD and README must say so to avoid over-promising.
* Kill criterion: if v0.1.0 is not on PyPI by 2027-01-31, cut scope again rather than extend the date.
