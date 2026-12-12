# Getting Started

This guide installs `adrkeep`, initializes a repository, drives an Architecture Decision Record (ADR) through its lifecycle, and runs the repository audit.

## 1. Install `adrkeep`

### From PyPI (Recommended)

```bash
pip install adrkeep
```

The wheel declares no Python dependencies (`dependencies = []`), supports Python 3.10 and newer, and installs from an internal PyPI mirror like any other package. `pipx install adrkeep` and `uv tool install adrkeep` work the same way.

The wheel puts three commands on `PATH`, all backed by one binary:

* `adrkeep`: the primary CLI
* `pyadr`: drop-in persona for existing `pyadr` scripts and hooks
* `git-adr`: drop-in persona for `git adr ...` workflows

Verify the installation:

```bash
adrkeep --version
adrkeep list
```

### From Source (Cargo)

Prerequisites: Rust `1.88+` and `git` on `PATH`.

```bash
git clone https://github.com/brandon-fox/adrkeep.git
cd adrkeep
cargo install --path crates/adrkeep-cli
```

This installs `adrkeep`, `pyadr`, and `git-adr` into `~/.cargo/bin/`. To build the wheel locally instead, run `maturin build --release --out dist` and `pip install --no-deps dist/adrkeep-*.whl`.

---

## 2. Initialize Your Repository

In the repository root, run:

```bash
adrkeep init
```

This creates:

* `.adr.toml` with default settings (`records_dir = "docs/adr"`, `default_archetype = "default"`, `id_strategy = "draft-xxxx"`)
* `docs/adr/0000-record-architecture-decisions.md` (`accepted`)
* `docs/adr/index.md`

Teams that want `pyadr`'s MADR 2.1.2 format (Format v1) run `adrkeep init --format v1` or `pyadr init` instead.

---

## 3. Propose, Inspect, and Accept an ADR

By default (`id_strategy = "draft-xxxx"`), new proposals use an `XXXX-` filename prefix so parallel pull requests never collide on numeric IDs:

```bash
adrkeep propose "Use PostgreSQL for Primary Storage"
# propose: XXXX (proposed) -> docs/adr/XXXX-use-postgresql-for-primary-storage.md
```

Edit the generated Markdown file under `docs/adr/`. You can also supply metadata up front with flags when proposing (shown for reference; the rest of this walkthrough assumes only the PostgreSQL draft exists):

```bash
adrkeep propose "Adopt OpenTelemetry for Tracing" \
  --owner "@platform-team" \
  --tag observability \
  --affects "services/**"
```

List and inspect records at any time:

```bash
adrkeep list
adrkeep inspect XXXX-use-postgresql-for-primary-storage
```

Once reviewed, accept the proposal. It gets the next 4-digit sequential ID (`0001`, `0002`, ...), and `docs/adr/index.md` is refreshed if present:

```bash
# Omit the target when exactly one proposed draft exists:
adrkeep accept
# accept: 0001 (accepted) -> docs/adr/0001-use-postgresql-for-primary-storage.md
```

`adrkeep reject` works the same way for proposals that are turned down.

---

## 4. Supersede or Deprecate Decisions

Never edit history silently. `adrkeep` treats `rejected`, `deprecated`, and `superseded` as terminal states and checks that supersession links form a directed acyclic graph:

```mermaid
stateDiagram-v2
    [*] --> Proposed : adrkeep propose
    Proposed --> Accepted : adrkeep accept
    Proposed --> Rejected : adrkeep reject
    Accepted --> Deprecated : adrkeep deprecate
    Accepted --> Superseded : adrkeep supersede
```

To replace `0001` with a new proposal in one atomic step:

```bash
adrkeep propose "Adopt CockroachDB for Multi-Region Writes"
adrkeep supersede 0001 XXXX-adopt-cockroachdb-for-multi-region-writes --accept
```

This promotes the replacement to `0002` (`accepted`, with `supersedes: ["0001"]`), marks `0001` as `superseded` (`superseded_by: "0002"`), and refreshes `index.md`.

To retire a decision without a direct replacement:

```bash
adrkeep deprecate 0002 --reason "Replaced by managed cloud service"
```

---

## 5. Regenerate the Index and Run Audits

```bash
# Rebuild index.md, optionally with a Mermaid lineage graph
adrkeep index --mermaid

# Full audit (ADR001-ADR011)
adrkeep audit

# Pre-merge gate: also fails on proposed / XXXX- drafts (ADR006)
adrkeep audit --pre-merge
```

Next steps:

* Wire the audit into `pre-commit` and CI with [Auditing & CI](../guides/auditing-and-ci.md).
* Customize directories, ID strategies, and grandfathering watermarks in [Configuration](configuration.md).
* Migrating an older repo? Read [Migrating from `pyadr`](migrating-from-pyadr.md).
