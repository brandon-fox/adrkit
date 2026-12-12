# `adrkeep`

**Fast, portable, agent-native Architecture Decision Record (ADR) lifecycle, template, and governance CLI** built in pure safe Rust (`#![forbid(unsafe_code)]`) and distributed as both standalone static binaries and zero-dependency `maturin` Python wheels (`py3-none-<platform>.whl`).

Designed to replace `pyadr` across multi-repository engineering organizations—supporting **Python 3.10–3.15+** and polyglot repositories with **zero Python runtime dependencies**, drop-in `pyadr` / `git-adr` compatibility (while shipping `adrkeep` instead of bare `adr` to avoid colliding with `adr-tools` and `mbeacom/adrkit`), and deterministic AI coding agent tooling.

---

## Current Status & Capabilities

### Available Today (Milestones M0–M2)

* **Fast & Portable Single Static Binary (`< 5 MB`):** Multi-call dispatch (`adrkeep`, `pyadr`, `git-adr`) via one stripped Rust binary—no `GitPython`, no `cleo`, no `libgit2-sys`, and no Python version ceiling.
* **Drop-In `pyadr` & `git-adr` Compatibility:** Reads and writes `.adr` INI / `.adr.toml` configs, parses Format v1 (MADR 2.1.2) and Format v2 (YAML frontmatter) records cleanly, and implements `init`, `propose`/`new`, `accept`, `reject`, `deprecate`, atomic DAG-checked `supersede`, `index`/`toc` (`--mermaid`), `sync`, `migrate`, `commit`, `helper`, `config [get|set|list]`, and baseline audits (`ADR001`, `ADR002`, `ADR003`, `ADR006`, `ADR009`) including `pyadr check-adr-repo` and `git-adr pre-merge-checks`.
* **Agent-Native Foundation:** Universal `--json` envelope (`schemas/cli-envelope.schema.json`), TTY-aware `--non-interactive` execution, `adrkeep capabilities --json`, `adrkeep schema <name>`, and built-in stdio JSON-RPC 2.0 `adrkeep mcp` server.
* **SDD + BDD + TDD Verified:** Contracts (`schemas/*.schema.json` + `specs/*.md`), executable Gherkin scenarios (`tests/features/*.feature`), unit/property tests, and Python wheel E2E checks.

### Planned (Milestones M3–M4)

* **M3 — Sandboxed Templates & Full Audit Engine:** 3-tier `minijinja` archetypes + `schema.yaml` contracts, grandfathering watermarks, `ADR004`–`ADR011` (`--format sarif` and `--format github`).
* **M4 — Scoped Agent Context & Repo Bootstrapper:** Token-budgeted `adrkeep context` / `adr_context_for_paths` with `do_not_follow` negative guardrails and `adrkeep init --agents`.

---

## Quickstart

### Python (`uvx` / `pip` — Zero Transitive Dependencies)

```bash
pip install adrkeep
# or run without mutating project lockfiles:
uvx adrkeep capabilities --json
```

All three CLI entrypoints are available immediately across Python 3.10–3.15+:

```bash
adrkeep capabilities --json
pyadr --version
git-adr --version
```

### Build From Source (Cargo)

```bash
cargo build --release
./target/release/adrkeep capabilities --json
```

### Development Environment (Dev Container & Antigravity)

* **Dev Container (VS Code / GitHub Codespaces):** Open the repository in a Dev Container using [`.devcontainer/devcontainer.json`](./.devcontainer/devcontainer.json). It provisions Ubuntu 24.04 with Rust stable (`rustfmt`, `clippy`), Python 3.12, `gh`, and runs [`scripts/setup-env.sh`](./scripts/setup-env.sh) via `postCreateCommand`.
* **Antigravity Cloud Environment / Local Bootstrap:** [`.agents/environment.json`](./.agents/environment.json) invokes [`scripts/setup-env.sh`](./scripts/setup-env.sh) automatically after cloning to idempotently install `cargo-deny`, hash-verified `maturin`, `pre-commit`, and `shellcheck`, warm Cargo dependencies, and install `adr`, `pyadr`, and `git-adr` onto `~/.local/bin`.

---

## Engineering Specifications & Governance

* **Product Requirements Document:** [docs/PRD.md](./docs/PRD.md)
* **Entity-Relationship Diagram & JSON Schemas:** [docs/ERD.md](./docs/ERD.md)
* **Technical, Agent-Native & SDD/BDD/TDD Specification:** [docs/SPEC.md](./docs/SPEC.md)
* **Dogfood ADRs:** [docs/adr/index.md](./docs/adr/index.md)

## License

MIT — see [LICENSE](./LICENSE).
