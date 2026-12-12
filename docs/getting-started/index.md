# Getting Started

This guide walks you through installing `adrkeep` from source, initializing a repository, driving an Architecture Decision Record (ADR) through its lifecycle, and running governance audits.

## 1. Install `adrkeep`

### From Source via Cargo (Recommended Today)

Prerequisites: Rust `1.88+` and `git` on `PATH`.

```bash
git clone https://github.com/brandon-fox/adrkeep.git
cd adrkeep
cargo install --path crates/adrkeep-cli
```

This installs all three CLI entrypoints onto `~/.cargo/bin/`:

* `adr` — the primary modern CLI and stdio MCP server
* `pyadr` — thin drop-in launcher dispatching with `ADRKEEP_INVOKED_AS=pyadr`
* `git-adr` — thin drop-in launcher (`git adr ...`) with `ADRKEEP_INVOKED_AS=git-adr`

Verify the installation:

```bash
adrkeep --version
adrkeep capabilities --json
```

### Build a Local Zero-Dependency Python Wheel (`maturin`)

If you want to test the `py3-none-<platform>.whl` packaging locally across Python `3.10+`:

```bash
python3 -m venv .venv
source .venv/bin/activate
pip install maturin
maturin build --release --out dist
pip install --no-deps dist/adrkeep-*.whl
```

> **Note:** Published PyPI (`pip install adrkeep` / `uvx adrkeep`) and prebuilt GitHub release binaries are tracked under Milestone M5. Until then, install from source with Cargo or build the `maturin` wheel locally.

---

## 2. Initialize Your Repository

In any repository root, run:

```bash
adrkeep init
# Or include agent/MCP workspace files (.agents/skills/adr/SKILL.md, AGENTS.md, .mcp.json):
adrkeep init --agents
```

This creates:

* `.adr.toml` with default settings (`records_dir = "docs/adr"`, `default_archetype = "default"`, `id_strategy = "draft-xxxx"`)
* `docs/adr/0000-record-architecture-decisions.md` (`accepted`)
* `docs/adr/index.md`
* When `--agents` or `--mcp` is passed: idempotent `.mcp.json` (`adrkeep mcp`) and `AGENTS.md` / `.agents/skills/adr/SKILL.md` governance setup

Legacy `pyadr` teams can initialize MADR 2.1.2 Format v1 instead via `adrkeep init --format v1` (or `pyadr init`).

---

## 3. Propose, Inspect, and Accept an ADR

By default (`id_strategy = "draft-xxxx"`), new proposals use an `XXXX-` filename prefix so parallel pull requests never collide on numeric IDs:

```bash
adrkeep propose "Use PostgreSQL for Primary Storage"
# propose: XXXX (proposed) -> docs/adr/XXXX-use-postgresql-for-primary-storage.md
```

Edit the generated Markdown file under `docs/adr/`, or supply metadata non-interactively via flags or `--from-json`:

```bash
adrkeep propose "Allow Temporary TLS 1.2 Fallback" \
  --type security-waiver \
  --owner "@appsec-team" \
  --review-after 2027-06-01
```

List and inspect records at any time:

```bash
adrkeep list
adrkeep inspect XXXX-use-postgresql-for-primary-storage
```

Once reviewed, accept the proposal to assign its unique 4-digit sequential ID (`0001`, `0002`, ...) and automatically refresh `docs/adr/index.md` if present:

```bash
# Omit the target when exactly one proposed/XXXX draft exists:
adrkeep accept
# accept: 0001 (accepted) -> docs/adr/0001-use-postgresql-for-primary-storage.md
```

---

## 4. Supersede or Deprecate Decisions

Architecture evolves—never edit history silently. `adrkeep` enforces **monotonic terminal states** (`rejected`, `deprecated`, `superseded`) and validates a strict Directed Acyclic Graph (DAG) on supersession:

```mermaid
stateDiagram-v2
    [*] --> Proposed : "adr propose (XXXX-slug.md)"
    Proposed --> Accepted : "adr accept (NNNN-slug.md)"
    Proposed --> Rejected : "adr reject (NNNN-slug.md)"
    Accepted --> Deprecated : "adr deprecate --reason ..."
    Accepted --> Superseded : "adr supersede old new"
```

To replace `0001` with a new proposal in a single atomic transaction:

```bash
adrkeep propose "Adopt CockroachDB for Multi-Region Writes"
adrkeep supersede 0001 XXXX-adopt-cockroachdb-for-multi-region-writes --accept
```

This promotes the replacement to `0002` (`accepted` with `supersedes: ["0001"]`), marks `0001` as `superseded` (`superseded_by: "0002"`), and refreshes `index.md`.

To retire a decision without a direct replacement:

```bash
adrkeep deprecate 0002 --reason "Replaced by managed cloud service"
```

---

## 5. Regenerate `index.md` with Lineage Graph & Run Audits

Render a complete Markdown index (with an optional Mermaid lineage diagram):

```bash
adrkeep index --mermaid
adrkeep context --diff origin/main
adrkeep audit
adrkeep audit --pre-merge
adrkeep audit --format sarif
```

Next steps:

* Customize directories, ID strategies, and grandfathering watermarks in [Configuration](configuration.md).
* Configure scoped agent context and stdio MCP tools in [Agent-Native & MCP](../guides/agent-native-and-mcp.md).
* Migrating an older repo? Read [Migrating from `pyadr`](migrating-from-pyadr.md).
