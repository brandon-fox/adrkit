# `adrkeep`

**Fast, portable, agent-native Architecture Decision Record (ADR) lifecycle, template, and governance CLI** built in pure safe Rust (`#![forbid(unsafe_code)]`) and packaged as standalone static binaries and zero-dependency `maturin` Python wheels (`py3-none-<platform>.whl`).

Designed to replace `pyadr` across multi-repository engineering organizations—supporting **Python 3.10–3.15+** and polyglot repositories with **zero Python runtime dependencies**, drop-in `pyadr` / `git-adr` compatibility (shipping `adrkeep` rather than bare `adr` to avoid colliding with `adr-tools` and `mbeacom/adrkit`), schema-backed archetypes, SARIF/JSON governance audits, and deterministic AI coding agent tooling.

---

## Current Status & Capabilities (Milestones M0–M4 Implemented; M5 Planned)

* **Fast & Portable Single Static Binary (`< 5 MB`):** Multi-call dispatch (`adrkeep`, `pyadr`, `git-adr`) via one stripped Rust binary—no `GitPython`, no `cleo`, no `libgit2-sys`, and no Python version ceiling.
* **Drop-In `pyadr` & `git-adr` Compatibility:** Reads and writes `.adr` INI / `.adr.toml` configs, parses Format v1 (MADR 2.1.2) and Format v2 (YAML frontmatter) records cleanly, and implements `init`, `propose`/`new`, `accept`, `reject`, `deprecate`, atomic DAG-checked `supersede`, `index`/`toc` (`--mermaid`), `sync`, `migrate [--dry-run]`, `commit`, `helper`, `config [get|set|list]`, and `pyadr check-adr-repo` / `git-adr pre-merge-checks`.
* **Schema-Backed Templates & Repo Audits (`ADR001`–`ADR011`):** 3-tier sandboxed Jinja2 (`minijinja`) archetypes paired with `schema.yaml` contracts, grandfathering watermarks (`enforce_strict_after_id`), `--fix`, and `text` / `json` / `sarif` / `github` output.
* **Agent-Native CLI, Scoped Context & Full Stdio MCP:** Universal `--json` envelope (`schemas/cli-envelope.schema.json`), TTY-aware `--non-interactive` execution, `adrkeep capabilities --json`, offline `adrkeep schema <name>`, token-budgeted `adrkeep context` with `do_not_follow` guardrails (`I6`), built-in 12-tool/resource/prompt stdio JSON-RPC 2.0 `adrkeep mcp` server, and idempotent `adrkeep init --agents` / `--mcp` bootstrapping.
* **SDD + BDD + TDD Verified:** Living behavioral specs ([openspec/specs/](./openspec/specs/)) + Draft 2020-12 JSON Schemas ([schemas/](./schemas/)), executable Gherkin scenarios (`tests/features/*.feature`), unit/property tests, and Python wheel E2E checks (`tests/wheel_smoke.py`).
* **Planned (Milestone M5):** Cross-platform PyPI wheel publication, Criterion SLO benchmarks, and `adrkeep fleet-summarize`.

---

## Quickstart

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

## Engineering Specifications & Governance

* **Living Behavioral Specifications (OpenSpec):** [openspec/specs/](./openspec/specs/)
* **Draft 2020-12 Wire Schemas:** [schemas/](./schemas/)
* **Architecture Overview & Milestone Status:** [docs/SPEC.md](./docs/SPEC.md)
* **Product Requirements Baseline:** [docs/PRD.md](./docs/PRD.md)
* **Entity-Relationship Domain Model:** [docs/ERD.md](./docs/ERD.md)
* **Dogfood ADRs:** [docs/adr/index.md](./docs/adr/index.md)

## License

MIT — see [LICENSE](./LICENSE).
