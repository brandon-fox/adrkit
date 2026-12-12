# `adrkit`

**Fast, portable, agent-native Architecture Decision Record (ADR) lifecycle, template, and governance CLI** built in pure safe Rust (`#![forbid(unsafe_code)]`) and distributed as both standalone static binaries and zero-dependency `maturin` Python wheels (`py3-none-<platform>.whl`).

Designed to replace `pyadr` across multi-repository engineering organizations—supporting **Python 3.10–3.15+** and polyglot repositories with **zero Python runtime dependencies**, drop-in `pyadr` / `git-adr` compatibility, schema-backed archetypes, SARIF/JSON governance audits, and deterministic AI coding agent tooling.

---

## Key Capabilities

* **Fast & Portable Single Static Binary (`< 5 MB`):** Multi-call `argv[0]` dispatch for `adr`, `pyadr`, and `git-adr` via one stripped Rust binary—no `GitPython`, no `cleo`, no `libgit2-sys`, and no Python version ceiling.
* **Drop-In `pyadr` & `git-adr` Compatibility:** Reads legacy `.adr` INI configs and MADR 2.1.2 records natively while completing `deprecate`, `supersede`, and `git-adr commit`.
* **Schema-Backed Templates & Repo Audits (`ADR001`–`ADR011`):** Sandboxed Jinja2 (`minijinja`) archetypes paired with `schema.yaml` contracts, grandfathering watermarks (`enforce_strict_after_id`), and `text` / `json` / `sarif` / `github` output.
* **Agent-Native From Commit 0:** Universal `--json` envelope, TTY-aware `--non-interactive` execution, `adr capabilities --json`, token-budgeted `adr context` with `do_not_follow` negative guardrails, built-in stdio `adr mcp`, and `adr init --agents`.
* **SDD + BDD + TDD Verified:** Contracts (`schemas/*.schema.json` + `specs/*.md`), executable Gherkin scenarios (`tests/features/*.feature`), unit/property tests, and Python wheel E2E checks.

---

## Quickstart

### Python (`uvx` / `pip` — Zero Transitive Dependencies)

```bash
pip install adrkit
# or run without mutating project lockfiles:
uvx adrkit capabilities --json
```

All three CLI entrypoints are available immediately across Python 3.10–3.15+:

```bash
adr capabilities --json
pyadr --version
git-adr --version
```

### Build From Source (Cargo)

```bash
cargo build --release
./target/release/adr capabilities --json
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
