---
status: accepted
date: 2026-12-11
archetype: default
owners:
  - "@brandon-fox"
tags:
  - architecture
  - packaging
  - security
affects:
  - "Cargo.toml"
  - "pyproject.toml"
  - "crates/**"
---

# Rust Multi-Call Binary and Zero-Dependency `maturin` Python Wheels

## Context and Problem Statement

`pyadr` enforces `python < 3.12` and pulls `GitPython`, `cleo 0.8.1`, `loguru`, and `python-slugify` into every consuming repository's lockfile across our organization. This blocks Python 3.12+ upgrades, creates CVE/Dependabot noise, and prevents polyglot (Go/TS/Terraform) repositories from sharing one ADR governance tool.

## Considered Options

* **Option 1:** Fork `pyadr` directly on Python 3.12+.
* **Option 2:** Build a pure Python 3.11+ replacement (`click`, `PyYAML`, `Jinja2`).
* **Option 3:** Compile a single safe Rust multi-call static binary (`#![forbid(unsafe_code)]`) packaged both natively and inside zero-dependency `maturin` `py3-none-<platform>.whl` wheels.

## Decision Outcome

Chosen option: **Option 3 (Rust multi-call binary + `maturin` `bindings = "bin"` wheels with `dependencies = []`)**.

### Consequences

* Good: Works unchanged on Python 3.10, 3.11, 3.12, 3.13, 3.14, 3.15+, PyPy, and Python-free repositories without lockfile conflicts.
* Good: Eliminates `GitPython` / `libgit2-sys` / `openssl-sys` vulnerability classes by invoking the system `git` binary safely with explicit `--` separators.
* Good: Sub-5ms startup for `pre-commit` hooks and coding agent MCP/CLI queries.
* Trade-off: Release distribution requires cross-platform CI wheel builds (`manylinux`, macOS, Windows) via `maturin`.
