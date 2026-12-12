# Packaging and Compatibility Specification

## Purpose

Defines multi-call persona dispatch (`adrkeep`, `pyadr`, `git-adr`), hardened `git` CLI wrapping without `libgit2-sys`, drop-in `pyadr`/`git-adr` compatibility, and zero-dependency `maturin` Python wheel packaging (`ADR-0001`, `ADR-0004`).

## Requirements

### Requirement: Multi-call persona dispatch without bare adr collision

The `adrkeep` binary MUST resolve `InvocationPersona` (`adrkeep`, `pyadr`, or `git-adr`) from `ADRKEEP_INVOKED_AS` or `argv[0]` stem, while companion binaries `pyadr` and `git-adr` SHALL exec `adrkeep` directly (using Unix `CommandExt::arg0` without leaking `ADRKEEP_INVOKED_AS` into child git hooks) and MUST NOT install a bare `adr` binary.

#### Scenario: Companion binaries and hooks preserve clean environment
- **WHEN** `adrkeep`, `pyadr`, and `git-adr` binaries execute `capabilities --json` and git hooks run under `git-adr new`
- **THEN** `data.invoked_as` matches each binary and child git hooks observe `ADRKEEP_INVOKED_AS` unset

### Requirement: Hardened git CLI wrapper

All repository git operations SHALL invoke the system `git` binary via `std::process::Command` (`shell = false`), validate branch refs against option injection and path traversal (`validate_git_ref`), and separate paths with explicit `--` delimiters without `libgit2-sys` or `openssl-sys`.

#### Scenario: Unsafe git branch ref is rejected before spawning git
- **WHEN** `validate_git_ref` receives `"--upload-pack=evil"` or `"feat/../main"`
- **THEN** it returns an error without invoking `git`

### Requirement: Drop-in pyadr and git-adr workflow shims

`pyadr` and `git-adr` shims MUST honor `.adr` INI and MADR 2.1.2 records (`init` defaulting to Format v1 unless `.adr.toml` exists, `new`/`propose`, `accept`, `reject`, `deprecate`, `supersede`, `toc`, `check-adr-repo` permitting `XXXX-` drafts, `pre-merge-checks` enforcing `ADR006`, `commit`, and `helper`).

#### Scenario: pyadr accepts legacy MADR 2.1.2 draft while preserving format
- **WHEN** `pyadr accept` runs in a repo with `.adr` (`records-dir = doc/decisions`) and sole `XXXX-replace-pyadr.md`
- **THEN** it promotes `0002-replace-pyadr.md` in MADR 2.1.2 format and removes `XXXX-replace-pyadr.md`

### Requirement: Zero-dependency maturin Python wheels

The repository MUST build `#![forbid(unsafe_code)]` Rust packaged via `maturin` (`bindings = "bin"`) into `py3-none-<platform>.whl` wheels with `pyproject.toml` `dependencies = []`, zero `Requires-Dist` wheel metadata entries, and `< 5 MB` stripped binary size verified by `tests/wheel_smoke.py`.

#### Scenario: Built wheel metadata declares zero Python runtime dependencies
- **WHEN** `tests/wheel_smoke.py` inspects the built wheel `METADATA` and invokes `adrkeep`, `pyadr`, and `git-adr` in a clean Python 3.12+ venv
- **THEN** zero `Requires-Dist` entries exist and all three CLI entrypoints execute cleanly

### Requirement: pyadr global options are accepted

Every persona SHALL accept pyadr's cleo global options (`-n/--no-interaction`, `-q/--quiet`, `-v/--verbose` repeated, `--ansi`, `--no-ansi`) before or after the subcommand. `-n` MUST imply `--non-interactive`; the other options have no effect.

#### Scenario: pyadr global options do not break scripted commands
- **WHEN** `pyadr init -n`, `pyadr -q -vvv new "Use Postgres"`, `git-adr --no-ansi --ansi -v toc` and `pyadr check-adr-repo --no-interaction --quiet --verbose` run in a fresh repository
- **THEN** each exits 0 with the same effect as the command without those options
