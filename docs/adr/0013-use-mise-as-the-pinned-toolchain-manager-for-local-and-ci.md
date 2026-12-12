---
status: accepted
date: 2026-12-12
archetype: default
owners:
- '@brandon-fox'
tags:
- tooling
- ci
affects:
- CONTRIBUTING.md
---

# Use mise as the pinned toolchain manager for local and CI

## Context

Tool versions are owned in several places and none of them is a developer's shell. CI pins OpenSpec v2.4.0 (a curl and checksum in `rust.yml`), lychee 0.24.2 (`links.yml`), maturin (hashed `.github/requirements-ci.txt`), pytest-bdd (hashed `tests/bdd/requirements.txt`), cargo-llvm-cov (`taiki-e/install-action`), cargo-deny and zizmor (marketplace actions), Python 3.12 (`setup-python`) and Rust `stable` (`dtolnay/rust-toolchain`). A contributor reproducing a CI failure has to rediscover each of these by hand. Brandon also wants `mise` as a user-facing install channel (separate work); this ADR is only about the dev toolchain.

Related: [ADR-0009](./0009-choose-the-feature-test-runner-for-gherkin-scenarios.md) (pytest-bdd and its hash-pinned requirements, which mise would install Python for).

Constraints: pins must be checksummed (existing supply-chain posture, no unpinned downloads); Windows, macOS and Linux must all work, because CI covers all three; no new runtime dependency for the product (`pyproject.toml` dependencies stay `[]`); lightweight (YAGNI).

Facts checked 2026-12-12 against the mise docs: `mise.toml` pins tools per project; `mise.lock` records exact versions, artifact checksums and provenance, and `mise lock --check` verifies it offline; mise runs natively on Windows for tools that publish Windows builds; asdf plugins are shell scripts and need a Unix environment; `jdx/mise-action` installs mise in CI and caches installed tools, and can cache the lockfile-verified download store.

## Options

| | A. Status quo (`setup-*` actions + inline curl) | B. mise | C. asdf | D. aqua | E. proto | F. devbox / Nix |
|---|---|---|---|---|---|---|
| One file owns versions, used locally and in CI | No | Yes (`mise.toml`) | Yes (`.tool-versions`) | Yes (`aqua.yaml`) | Yes (`.prototools`) | Yes (`devbox.json`) |
| Checksum lockfile | No | Yes (`mise.lock`) | No | Yes (registry checksums, cosign/SLSA where published) | Partial | Yes (flake.lock) |
| Native Windows | n/a | Yes | No (plugins need a Unix shell) | Yes | Yes | No (WSL only) |
| Covers our tools (Python, openspec, lychee, cargo-llvm-cov, maturin) | Mixed | Yes (aqua/github/pipx/cargo backends) | Via plugins of varying quality | Binary CLIs only; no Python or Rust toolchains | Few tools | Yes, nixpkgs versions lag |
| Task runner / env vars | No | Yes, optional | No | No | Limited | Scripts |
| Install friction for a contributor | None (nothing to install) | One binary | Shell integration plus plugins | One binary | One binary | Nix install, heavy |
| CI action to allowlist | none | `jdx/mise-action` | `asdf-vm/actions` | `aquaproj/aqua-installer` | `moonrepo/setup-toolchain` | `jetify-com/devbox-install-action` |

## Decision

**Option B: mise, adopted in two steps.** Accepted by Brandon, 2026-12-12.

1. Add `mise.toml` and a committed `mise.lock` pinning Python 3.12, OpenSpec, lychee, cargo-llvm-cov and maturin. Contributors run `mise install` to get the exact CI toolset; `mise lock --check` runs in CI so the lockfile cannot drift.
2. CI uses `jdx/mise-action` (pinned by SHA) for those tools, replacing the inline OpenSpec and lychee curl blocks and the `setup-python` and `install-action` steps where they overlap. Rust stays on `rustup` through `dtolnay/rust-toolchain` for now: the toolchain is `stable`, rust-cache already keys on it, and moving it adds risk for no new reproducibility until we pin a Rust version.

Why not the others: asdf has no native Windows and no checksum lock; aqua is excellent for binaries but cannot manage Python; proto and Nix add a larger concept (and Nix no Windows) than a project this size should carry; the status quo keeps the problem that versions live in five files.

## Consequences

* Good: one owner for tool versions, same toolset locally and in CI, checksum-verified; the hand-written OpenSpec and lychee install blocks go away.
* Good: `mise` also becomes available to run common tasks locally if we ever want it, with no commitment now.
* Trade-off: contributors who want exact CI parity install mise (optional; plain `cargo` still works for Rust-only changes).
* Trade-off: one more third-party action (`jdx/mise-action`) in the Actions allowlist (Brandon adds it by hand, SETTINGS.md updated), and mise's release cadence becomes a thing Dependabot must track (the `mise.lock` bump is a PR).
* Open: Windows/macOS jobs that currently use only `rust-toolchain` and `setup-python` keep them until mise is proven on Linux jobs.
* Kill criteria (Brandon judges): revert to the status quo if CI wall-clock rises by more than 15 s on any job after the change, if `mise.lock` breaks CI on Windows more than once in a month, or if no contributor besides the maintainer runs `mise install` by 2027-03-01.
