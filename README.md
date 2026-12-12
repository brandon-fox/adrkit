# `adrkeep`

<!-- badges:start (absolute URLs so they render on PyPI) -->
[![CI](https://github.com/brandon-fox/adrkeep/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/brandon-fox/adrkeep/actions/workflows/ci.yml)
[![Security](https://github.com/brandon-fox/adrkeep/actions/workflows/security.yml/badge.svg?branch=main)](https://github.com/brandon-fox/adrkeep/actions/workflows/security.yml)
[![CodeQL](https://github.com/brandon-fox/adrkeep/actions/workflows/github-code-scanning/codeql/badge.svg)](https://github.com/brandon-fox/adrkeep/actions/workflows/github-code-scanning/codeql)
[![pre-commit.ci](https://results.pre-commit.ci/badge/github/brandon-fox/adrkeep/main.svg)](https://results.pre-commit.ci/latest/github/brandon-fox/adrkeep/main)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/brandon-fox/adrkeep/badge)](https://scorecard.dev/viewer/?uri=github.com/brandon-fox/adrkeep)

[![Quality Gate](https://sonarcloud.io/api/project_badges/measure?project=brandon-fox_adrkit&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=brandon-fox_adrkit)
[![Security Rating](https://sonarcloud.io/api/project_badges/measure?project=brandon-fox_adrkit&metric=security_rating)](https://sonarcloud.io/summary/new_code?id=brandon-fox_adrkit)
[![Reliability Rating](https://sonarcloud.io/api/project_badges/measure?project=brandon-fox_adrkit&metric=reliability_rating)](https://sonarcloud.io/summary/new_code?id=brandon-fox_adrkit)
[![Maintainability Rating](https://sonarcloud.io/api/project_badges/measure?project=brandon-fox_adrkit&metric=sqale_rating)](https://sonarcloud.io/summary/new_code?id=brandon-fox_adrkit)

[![PyPI](https://img.shields.io/pypi/v/adrkeep)](https://pypi.org/project/adrkeep/)
[![Python versions](https://img.shields.io/pypi/pyversions/adrkeep)](https://pypi.org/project/adrkeep/)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](https://github.com/brandon-fox/adrkeep/blob/main/LICENSE)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success)](https://github.com/rust-secure-code/safety-dance/)
<!-- badges:end -->

**Fast, portable, agent-native Architecture Decision Record (ADR) lifecycle, template, and governance CLI** built in pure safe Rust (`#![forbid(unsafe_code)]`) and packaged as standalone static binaries and zero-dependency `maturin` Python wheels (`py3-none-<platform>.whl`).

Designed to replace `pyadr` across multi-repository engineering organizations—supporting **Python 3.10–3.15+** and polyglot repositories with **zero Python runtime dependencies**, drop-in `pyadr` / `git-adr` compatibility (shipping `adrkeep` rather than bare `adr` to avoid colliding with `adr-tools` and `mbeacom/adrkeep`), pre-commit audit hooks and a JSON output mode. Archetypes beyond the defaults, SARIF and agent tooling are deferred or experimental (see v0.1 Scope below).

**[Documentation Site](https://brandon-fox.github.io/adrkeep/)** · **[Getting Started](https://github.com/brandon-fox/adrkeep/blob/main/docs/getting-started/index.md)** · **[Codebase Walkthrough](https://github.com/brandon-fox/adrkeep/blob/main/docs/contributing/codebase-walkthrough.md)** · **[Contributing Guide](https://github.com/brandon-fox/adrkeep/blob/main/CONTRIBUTING.md)**

---

## v0.1 Scope

v0.1 is the drop-in `pyadr` replacement (see [ADR-0008](https://github.com/brandon-fox/adrkeep/blob/main/docs/adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md)).

* **Supported (v0.1 contract):** `init`, `propose`/`new`, `accept`, `reject`, `deprecate`, `supersede`, `index`/`toc`, `sync`, `list`, `inspect`, `audit`/`check-adr-repo`, `pre-merge-checks`, `helper`, `commit`, `config`, the `pyadr` and `git-adr` personas, the `default` and `legacy-madr2` archetypes, and the pre-commit hooks.
* **Experimental (outside semver):** `mcp`, `context`, `capabilities`, `schema`, `init --agents`.
* **Deferred (present in the code, not supported):** SARIF output, `migrate`, fleet aggregation, and the extra archetypes (`security-waiver`, `data-contract`, `vendor-eval`, `rfc-lite`).

---

## Current Status & Capabilities (Milestones M0–M4 Implemented; M5 Planned)

* **Fast & Portable Single Static Binary (`< 5 MB`):** Multi-call dispatch (`adrkeep`, `pyadr`, `git-adr`) via one stripped Rust binary—no `GitPython`, no `cleo`, no `libgit2-sys`, and no Python version ceiling.
* **Drop-In `pyadr` & `git-adr` Compatibility:** Reads and writes `.adr` INI / `.adr.toml` configs, parses Format v1 (MADR 2.1.2) and Format v2 (YAML frontmatter) records cleanly, and implements `init`, `propose`/`new`, `accept`, `reject`, `deprecate`, atomic DAG-checked `supersede`, `index`/`toc` (`--mermaid`), `sync`, `migrate [--dry-run]` (deferred), `commit`, `helper`, `config [get|set|list]`, and `pyadr check-adr-repo` / `git-adr pre-merge-checks`.
* **Schema-Backed Templates & Repo Audits (`ADR001`–`ADR011`):** 3-tier sandboxed Jinja2 (`minijinja`) archetypes paired with `schema.yaml` contracts, grandfathering watermarks (`enforce_strict_after_id`), `--fix`, and `text` / `json` / `github` output (`sarif` and the four extra archetypes are deferred).
* **Agent-Native CLI, Scoped Context & Full Stdio MCP (experimental except `--json` and `--non-interactive`):** Universal `--json` envelope (`schemas/cli-envelope.schema.json`), TTY-aware `--non-interactive` execution, `adrkeep capabilities --json`, offline `adrkeep schema <name>`, token-budgeted `adrkeep context` with `do_not_follow` guardrails (`I6`), built-in 12-tool/resource/prompt stdio JSON-RPC 2.0 `adrkeep mcp` server, and idempotent `adrkeep init --agents` / `--mcp` bootstrapping.
* **SDD + BDD + TDD Verified:** Living behavioral specs ([openspec/specs/](https://github.com/brandon-fox/adrkeep/tree/main/openspec/specs)) + Draft 2020-12 JSON Schemas ([schemas/](https://github.com/brandon-fox/adrkeep/tree/main/schemas)), executable Gherkin scenarios (`tests/features/*.feature`), unit/property tests, and Python wheel E2E checks (`tests/wheel_smoke.py`).

---

## Quickstart (From Source)

### Build From Source (Cargo)

```bash
cargo build --release
./target/release/adrkeep capabilities --json
```

### Build Zero-Dependency Python Wheel Locally (`maturin`)

```bash
pip install maturin
maturin build --release --out dist
python3 tests/wheel_smoke.py ./dist/adrkeep-*.whl
```

All three CLI entrypoints execute immediately once built or installed:

```bash
adrkeep capabilities --json
pyadr --version
git-adr --version
```

### Development Environment (Dev Container & Antigravity)

* **Dev Container (VS Code / GitHub Codespaces):** Open the repository in a Dev Container using [`.devcontainer/devcontainer.json`](https://github.com/brandon-fox/adrkeep/blob/main/.devcontainer/devcontainer.json). It provisions Ubuntu 24.04 with Rust stable (`rustfmt`, `clippy`), Python 3.12, `gh`, and runs [`scripts/setup-env.sh`](https://github.com/brandon-fox/adrkeep/blob/main/scripts/setup-env.sh) via `postCreateCommand`.
* **Antigravity Cloud Environment / Local Bootstrap:** [`.agents/environment.json`](https://github.com/brandon-fox/adrkeep/blob/main/.agents/environment.json) invokes [`scripts/setup-env.sh`](https://github.com/brandon-fox/adrkeep/blob/main/scripts/setup-env.sh) automatically after cloning to idempotently install `cargo-deny`, hash-verified `maturin`, `pre-commit`, and `shellcheck`, warm Cargo dependencies, and install `adr`, `pyadr`, and `git-adr` onto `~/.local/bin`.

---

## Migrating from pyadr

adrkeep reads an existing pyadr repository as it is: the `.adr` INI config (`[adr] records-dir`), MADR 2.1.2 records, and `XXXX-` drafts. Nothing needs converting.

1. Swap the package: `pip uninstall pyadr && pip install adrkeep`. The wheel has no Python dependencies and installs a `pyadr` command, so your scripts and muscle memory keep working (`pyadr new`, `pyadr accept`, `pyadr toc`, `pyadr check-adr-repo`). It works through an internal PyPI mirror like any other wheel.
2. Point pre-commit at the PyPI package rather than this Git repo. Installing from Git builds the Rust source, which needs a Rust toolchain:

   ```yaml
   - repo: local
     hooks:
       - id: pyadr-check-adr-repo
         name: Check ADR repository
         entry: pyadr check-adr-repo
         language: python
         additional_dependencies: ["adrkeep==0.1.0"] # x-release-please-version
         pass_filenames: false
         always_run: true
   ```

   Use `entry: adrkeep audit --pre-merge` in the same shape to block unaccepted `XXXX`/proposed drafts from merging.
3. Run `pyadr check-adr-repo` once and commit. Your existing records are not rewritten. Status changes edit only the header bullets.

Differences from pyadr worth knowing:

* `pyadr new` uses adrkeep's built-in MADR template. Like pyadr, it does not read a repo `template.md`.
* Slugs transliterate letters such as `ß`, `ø` and `æ` (`Straße` gives `strasse`), as python-slugify does.
* `adrkeep` adds `reject`, `deprecate`, `supersede` and `--json` output. The commands listed under "Experimental" above may change between releases.

## Workspace Architecture (For Contributors)

| Crate | Path | Responsibility |
| :--- | :--- | :--- |
| **`adrkeep-core`** | [`crates/adrkeep-core/`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-core/src/lib.rs) | Pure safe Rust domain engine: config layering, Format v1/v2 parser & writer, slugifier, lifecycle state machine & DAG, 3-tier `minijinja` templates, `ADR001`–`ADR011` audit & reporters, scoped context resolver & search (`I6`), agent bootstrapper, hardened `git` CLI wrapper. |
| **`adrkeep-mcp`** | [`crates/adrkeep-mcp/`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-mcp/src/lib.rs) | Blocking line-delimited JSON-RPC 2.0 MCP server (`adrkeep mcp`: 12 tools, `adr://` resources/templates, prompts) with zero HTTP/async dependencies. |
| **`adrkeep-cli`** | [`crates/adrkeep-cli/`](https://github.com/brandon-fox/adrkeep/blob/main/crates/adrkeep-cli/src/main.rs) | `clap` multi-call `adrkeep` binary plus thin `pyadr` / `git-adr` sibling launchers, and SDD contract tests. Gherkin features in `tests/features/` run from `tests/bdd/` (pytest-bdd, ADR-0009). |

Explore [`CONTRIBUTING.md`](https://github.com/brandon-fox/adrkeep/blob/main/CONTRIBUTING.md) and the [Codebase Walkthrough](https://github.com/brandon-fox/adrkeep/blob/main/docs/contributing/codebase-walkthrough.md) for a detailed module-by-module tour.

---

## Documentation, Specifications & Governance

* **Getting Started & User Guides:** [`docs/getting-started/index.md`](https://github.com/brandon-fox/adrkeep/blob/main/docs/getting-started/index.md) · [`docs/reference/cli.md`](https://github.com/brandon-fox/adrkeep/blob/main/docs/reference/cli.md) · [`docs/guides/auditing-and-ci.md`](https://github.com/brandon-fox/adrkeep/blob/main/docs/guides/auditing-and-ci.md)
* **Living Behavioral Specifications (OpenSpec):** [openspec/specs/](https://github.com/brandon-fox/adrkeep/tree/main/openspec/specs)
* **Draft 2020-12 Wire Schemas:** [schemas/](https://github.com/brandon-fox/adrkeep/tree/main/schemas)
* **Architecture Overview & Milestone Status:** [docs/SPEC.md](https://github.com/brandon-fox/adrkeep/blob/main/docs/SPEC.md)
* **Product Requirements Baseline:** [docs/PRD.md](https://github.com/brandon-fox/adrkeep/blob/main/docs/PRD.md)
* **Entity-Relationship Domain Model:** [docs/ERD.md](https://github.com/brandon-fox/adrkeep/blob/main/docs/ERD.md)
* **Dogfood ADRs:** [docs/adr/index.md](https://github.com/brandon-fox/adrkeep/blob/main/docs/adr/index.md)

## License

MIT — see [LICENSE](https://github.com/brandon-fox/adrkeep/blob/main/LICENSE).

## Releases

Releases are automated by release-please (Conventional Commits → Release PR → tag → PyPI). `adrkeep release gates|status` adds read-only readiness gates `REL001`–`REL010`. See [`docs/RELEASE.md`](https://github.com/brandon-fox/adrkeep/blob/main/docs/RELEASE.md) and [`openspec/specs/release-readiness-gates/spec.md`](https://github.com/brandon-fox/adrkeep/blob/main/openspec/specs/release-readiness-gates/spec.md).
