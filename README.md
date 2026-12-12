# `adrkeep`

**Fast, portable, agent-native Architecture Decision Record (ADR) lifecycle, template, and governance CLI** built in pure safe Rust (`#![forbid(unsafe_code)]`) and packaged as standalone static binaries and zero-dependency `maturin` Python wheels (`py3-none-<platform>.whl`).

Designed to replace `pyadr` across multi-repository engineering organizations—supporting **Python 3.10–3.15+** and polyglot repositories with **zero Python runtime dependencies**, drop-in `pyadr` / `git-adr` compatibility (shipping `adrkeep` rather than bare `adr` to avoid colliding with `adr-tools` and `mbeacom/adrkeep`), schema-backed archetypes, SARIF/JSON governance audits, and deterministic AI coding agent tooling.

**[Documentation Site](https://brandon-fox.github.io/adrkeep/)** · **[Getting Started](./docs/getting-started/index.md)** · **[Codebase Walkthrough](./docs/contributing/codebase-walkthrough.md)** · **[Contributing Guide](./CONTRIBUTING.md)**

---

## Implementation Status (Milestones M0–M5)

* **Shipped today (M0–M4):** Layered configuration (`.adr.toml`, `pyproject.toml`, `.adr`, `.git/config`, `ADR_*`), dual Format v1 (`MADR 2.1.2`) / Format v2 (`YAML` frontmatter) parser and format-preserving atomic writer, full lifecycle (`init --agents/--mcp`, `propose`, `accept`, `reject`, `deprecate`, atomic DAG `supersede`, `index --mermaid`, `sync`, `migrate --dry-run`), `pyadr` & `git-adr` personas, 3-tier sandboxed `minijinja` templates (6 built-in archetypes + `schema.yaml`), `ADR001`–`ADR011` audit engine (`text` / `json` / `sarif` / `github`), token-budgeted `adr context` (`Invariant I6`), and full stdio `adr mcp` (12 tools, `adr://` resources/templates, and prompts).
* **Scheduled next (M5):** Published PyPI / GitHub release artifacts (`maturin` build and `tests/wheel_smoke.py` already run in CI).

---

## Current Status & Capabilities (Milestones M0–M4 Implemented; M5 Planned)

* **Fast & Portable Single Static Binary (`< 5 MB`):** Multi-call dispatch (`adrkeep`, `pyadr`, `git-adr`) via one stripped Rust binary—no `GitPython`, no `cleo`, no `libgit2-sys`, and no Python version ceiling.
* **Drop-In `pyadr` & `git-adr` Compatibility:** Reads and writes `.adr` INI / `.adr.toml` configs, parses Format v1 (MADR 2.1.2) and Format v2 (YAML frontmatter) records cleanly, and implements `init`, `propose`/`new`, `accept`, `reject`, `deprecate`, atomic DAG-checked `supersede`, `index`/`toc` (`--mermaid`), `sync`, `migrate [--dry-run]`, `commit`, `helper`, `config [get|set|list]`, and `pyadr check-adr-repo` / `git-adr pre-merge-checks`.
* **Schema-Backed Templates & Repo Audits (`ADR001`–`ADR011`):** 3-tier sandboxed Jinja2 (`minijinja`) archetypes paired with `schema.yaml` contracts, grandfathering watermarks (`enforce_strict_after_id`), `--fix`, and `text` / `json` / `sarif` / `github` output.
* **Agent-Native CLI, Scoped Context & Full Stdio MCP:** Universal `--json` envelope (`schemas/cli-envelope.schema.json`), TTY-aware `--non-interactive` execution, `adrkeep capabilities --json`, offline `adrkeep schema <name>`, token-budgeted `adrkeep context` with `do_not_follow` guardrails (`I6`), built-in 12-tool/resource/prompt stdio JSON-RPC 2.0 `adrkeep mcp` server, and idempotent `adrkeep init --agents` / `--mcp` bootstrapping.
* **SDD + BDD + TDD Verified:** Living behavioral specs ([openspec/specs/](./openspec/specs/)) + Draft 2020-12 JSON Schemas ([schemas/](./schemas/)), executable Gherkin scenarios (`tests/features/*.feature`), unit/property tests, and Python wheel E2E checks (`tests/wheel_smoke.py`).
* **Planned (Milestone M5):** Cross-platform PyPI wheel publication, Criterion SLO benchmarks, and `adrkeep fleet-summarize`.

---

## Quickstart (From Source)

### Build From Source (Cargo)

```bash
cargo build --release
./target/release/adrkeep capabilities --json
```

### Build Zero-Dependency Python Wheel Locally (`maturin` — PyPI Release Planned in M5)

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

* **Dev Container (VS Code / GitHub Codespaces):** Open the repository in a Dev Container using [`.devcontainer/devcontainer.json`](./.devcontainer/devcontainer.json). It provisions Ubuntu 24.04 with Rust stable (`rustfmt`, `clippy`), Python 3.12, `gh`, and runs [`scripts/setup-env.sh`](./scripts/setup-env.sh) via `postCreateCommand`.
* **Antigravity Cloud Environment / Local Bootstrap:** [`.agents/environment.json`](./.agents/environment.json) invokes [`scripts/setup-env.sh`](./scripts/setup-env.sh) automatically after cloning to idempotently install `cargo-deny`, hash-verified `maturin`, `pre-commit`, and `shellcheck`, warm Cargo dependencies, and install `adr`, `pyadr`, and `git-adr` onto `~/.local/bin`.

---

## Workspace Architecture (For Contributors)

| Crate | Path | Responsibility |
| :--- | :--- | :--- |
| **`adrkeep-core`** | [`crates/adrkeep-core/`](./crates/adrkeep-core/src/lib.rs) | Pure safe Rust domain engine: config layering, Format v1/v2 parser & writer, slugifier, lifecycle state machine & DAG, 3-tier `minijinja` templates, `ADR001`–`ADR011` audit & reporters, scoped context resolver & search (`I6`), agent bootstrapper, hardened `git` CLI wrapper. |
| **`adrkeep-mcp`** | [`crates/adrkeep-mcp/`](./crates/adrkeep-mcp/src/lib.rs) | Blocking line-delimited JSON-RPC 2.0 MCP server (`adrkeep mcp`: 12 tools, `adr://` resources/templates, prompts) with zero HTTP/async dependencies. |
| **`adrkeep-cli`** | [`crates/adrkeep-cli/`](./crates/adrkeep-cli/src/main.rs) | `clap` multi-call `adrkeep` binary plus thin `pyadr` / `git-adr` sibling launchers, SDD contract tests, and Cucumber BDD harness. |

Explore [`CONTRIBUTING.md`](./CONTRIBUTING.md) and the [Codebase Walkthrough](./docs/contributing/codebase-walkthrough.md) for a detailed module-by-module tour.

---

## Documentation, Specifications & Governance

* **Getting Started & User Guides:** [`docs/getting-started/index.md`](./docs/getting-started/index.md) · [`docs/guides/cli-reference.md`](./docs/guides/cli-reference.md) · [`docs/guides/auditing-and-ci.md`](./docs/guides/auditing-and-ci.md)
* **Living Behavioral Specifications (OpenSpec):** [openspec/specs/](./openspec/specs/)
* **Draft 2020-12 Wire Schemas:** [schemas/](./schemas/)
* **Architecture Overview & Milestone Status:** [docs/SPEC.md](./docs/SPEC.md)
* **Product Requirements Baseline:** [docs/PRD.md](./docs/PRD.md)
* **Entity-Relationship Domain Model:** [docs/ERD.md](./docs/ERD.md)
* **Dogfood ADRs:** [docs/adr/index.md](./docs/adr/index.md)

## License

MIT — see [LICENSE](./LICENSE).

## Changelog & Releases

- [`CHANGELOG.md`](CHANGELOG.md) follows Keep a Changelog + SemVer; per-PR entries live in `.changes/` fragments (`adrkeep changelog add`).
- Cut a release with `adrkeep release cut <major|minor|patch|X.Y.Z>`; readiness is enforced by gates REL001–REL010 (`adrkeep release gates`).
- Runbook: [`docs/RELEASE.md`](docs/RELEASE.md). Spec: [`specs/005-changelog-and-release-engineering.md`](specs/005-changelog-and-release-engineering.md).
