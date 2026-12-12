# `adrkit`

**Fast, portable, agent-native Architecture Decision Record (ADR) lifecycle, template, and governance CLI** built in pure safe Rust (`#![forbid(unsafe_code)]`) and distributed as a static multi-call binary (`adr`, `pyadr`, `git-adr`) and zero-dependency `maturin` Python wheels (`py3-none-<platform>.whl`).

Designed to replace `pyadr` across multi-repository engineering organizations—supporting **Python 3.10–3.15+** and polyglot repositories with **zero Python runtime dependencies**, drop-in `pyadr` / `git-adr` compatibility, schema-backed archetypes, SARIF/JSON governance audits, and deterministic AI coding agent tooling.

**[Documentation Site](https://brandon-fox.github.io/adrkeep/)** · **[Getting Started](./docs/getting-started/index.md)** · **[Codebase Walkthrough](./docs/contributing/codebase-walkthrough.md)** · **[Contributing Guide](./CONTRIBUTING.md)**

---

## Implementation Status (Milestones M0–M5)

* **Shipped today (M0–M4):** Layered configuration (`.adr.toml`, `pyproject.toml`, `.adr`, `.git/config`, `ADR_*`), dual Format v1 (`MADR 2.1.2`) / Format v2 (`YAML` frontmatter) parser and format-preserving atomic writer, full lifecycle (`init --agents/--mcp`, `propose`, `accept`, `reject`, `deprecate`, atomic DAG `supersede`, `index --mermaid`, `sync`, `migrate --dry-run`), `pyadr` & `git-adr` personas, 3-tier sandboxed `minijinja` templates (6 built-in archetypes + `schema.yaml`), `ADR001`–`ADR011` audit engine (`text` / `json` / `sarif` / `github`), token-budgeted `adr context` (`Invariant I6`), and full stdio `adr mcp` (12 tools, `adr://` resources/templates, and prompts).
* **Scheduled next (M5):** Published PyPI / GitHub release artifacts (`maturin` build and `tests/wheel_smoke.py` already run in CI).

---

## Key Capabilities

* **Fast & Portable Multi-Call Static Binary (`< 5 MiB`):** Dispatches `adr`, `pyadr`, and `git-adr` via thin sibling launchers and `ADRKIT_INVOKED_AS`—zero `GitPython`, `cleo`, `libgit2-sys`, or `openssl-sys`.
* **Drop-In `pyadr` & `git-adr` Compatibility:** Reads legacy `.adr` INI configs and Format v1 MADR 2.1.2 records natively while adding `deprecate`, atomic `supersede`, `git-adr commit`, and fixed `Proposed Records` index rendering.
* **Schema-Backed Templates & Repo Audits (`ADR001`–`ADR011`):** Fuel-bounded `minijinja` sandbox (`50_000` fuel) across repo-local, org-pack, and 6 built-in archetypes (`default`, `legacy-madr2`, `security-waiver`, `data-contract`, `vendor-eval`, `rfc-lite`), grandfathering watermarks (`enforce_strict_after_id`), and `text` / `json` / `sarif` / `github` output.
* **Agent-Native From Commit 0:** Universal `--json` envelope (`schemas/cli-envelope.schema.json`), automatic non-interactive detection (`!stdin.is_terminal()`, `CI`, `ADR_AGENT`), `adr capabilities --json`, offline `adr schema`, token-budgeted `adr context` with `do_not_follow` negative guardrails (`I6`), `adr init --agents` bootstrapping, and zero-extra-dependency stdio `adr mcp`.
* **SDD -> BDD -> TDD Verified:** Draft 2020-12 schemas (`schemas/*.schema.json`), subsystem specs (`specs/*.md`), executable Cucumber BDD scenarios (`tests/features/*.feature`), unit/`proptest` tests, Rustdoc checks, and clean-venv Python wheel smoke checks.

---

## Quickstart (From Source)

### Build & Install with Cargo

```bash
cargo install --path crates/adrkit-cli
# or build locally without installing:
cargo build --release
```

Initialize a repository (plus `.agents/skills/adr/SKILL.md`, `AGENTS.md`, and `.mcp.json`), propose a draft, accept it, query scoped context, and run an audit:

```bash
adr init --agents
adr propose "Use PostgreSQL for Primary Storage"
adr accept
adr context --diff origin/main --json
adr index --mermaid
adr audit --pre-merge
```

All three entrypoints (`adr`, `pyadr`, `git-adr`) share the same engine:

```bash
adr capabilities --json
pyadr check-adr-repo
git-adr pre-merge-checks
```

### Build a Local Zero-Dependency Wheel (`maturin`)

```bash
pip install maturin
maturin build --release --out dist
python3 tests/wheel_smoke.py ./dist/adrkit-*.whl
```

---

## Workspace Architecture (For Contributors)

| Crate | Path | Responsibility |
| :--- | :--- | :--- |
| **`adrkit-core`** | [`crates/adrkit-core/`](./crates/adrkit-core/src/lib.rs) | Pure safe Rust domain engine: config layering, Format v1/v2 parser & writer, slugifier, lifecycle state machine & DAG, 3-tier `minijinja` templates, `ADR001`–`ADR011` audit & reporters, scoped context resolver & search (`I6`), agent bootstrapper, hardened `git` CLI wrapper. |
| **`adrkit-mcp`** | [`crates/adrkit-mcp/`](./crates/adrkit-mcp/src/lib.rs) | Blocking line-delimited JSON-RPC 2.0 MCP server (`adr mcp`: 12 tools, `adr://` resources/templates, prompts) with zero HTTP/async dependencies. |
| **`adrkit-cli`** | [`crates/adrkit-cli/`](./crates/adrkit-cli/src/main.rs) | `clap` multi-call `adr` binary plus thin `pyadr` / `git-adr` sibling launchers, SDD contract tests, and Cucumber BDD harness. |

Explore [`CONTRIBUTING.md`](./CONTRIBUTING.md) and the [Codebase Walkthrough](./docs/contributing/codebase-walkthrough.md) for a detailed module-by-module tour.

---

## Documentation, Specifications & Governance

* **Getting Started & User Guides:** [`docs/getting-started/index.md`](./docs/getting-started/index.md) · [`docs/guides/cli-reference.md`](./docs/guides/cli-reference.md) · [`docs/guides/auditing-and-ci.md`](./docs/guides/auditing-and-ci.md)
* **Product Requirements Document:** [`docs/PRD.md`](./docs/PRD.md)
* **Entity-Relationship Diagram & JSON Schemas:** [`docs/ERD.md`](./docs/ERD.md) · [`schemas/`](./schemas)
* **Technical, Agent-Native & SDD/BDD/TDD Specification:** [`docs/SPEC.md`](./docs/SPEC.md) · [`specs/`](./specs)
* **Dogfood ADRs:** [`docs/adr/index.md`](./docs/adr/index.md)

## License

MIT — see [LICENSE](./LICENSE).
