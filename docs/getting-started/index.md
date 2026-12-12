# Getting Started

This guide installs `adrkeep`, initializes a repository, drives an Architecture Decision Record (ADR) through its lifecycle, and runs the repository audit.

!!! tip "These examples are tested"
    Every `console` block on this page runs in CI, in order, in one empty directory, against the current binary (`crates/adrkeep-cli/tests/docs_examples.rs`). If the output shown here stops matching, the build fails.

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

```console
$ adrkeep --version
adrkeep [..]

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

```console
$ adrkeep init
init: 0000 (accepted) -> docs/adr/0000-record-architecture-decisions.md

```

This creates:

* `.adr.toml` with default settings (`records_dir = "docs/adr"`, `default_archetype = "default"`, `id_strategy = "draft-xxxx"`)
* `docs/adr/0000-record-architecture-decisions.md` (`accepted`)
* `docs/adr/index.md`

Teams that want `pyadr`'s MADR 2.1.2 format (Format v1) run `adrkeep init --format v1` or `pyadr init` instead.

---

## 3. Propose, Inspect, and Accept an ADR

By default (`id_strategy = "draft-xxxx"`), new proposals use an `XXXX-` filename prefix so parallel pull requests never collide on numeric IDs:

```console
$ adrkeep propose "Use PostgreSQL for Primary Storage"
propose: XXXX (proposed) -> docs/adr/XXXX-use-postgresql-for-primary-storage.md

```

Edit the generated Markdown file under `docs/adr/`. List and inspect records at any time:

```console
$ adrkeep list
0000 | accepted   | [..] | Record Architecture Decisions
XXXX | proposed   | [..] | Use PostgreSQL for Primary Storage

$ adrkeep inspect XXXX-use-postgresql-for-primary-storage
XXXX | proposed | [..] | V2Frontmatter | Use PostgreSQL for Primary Storage

```

Once reviewed, accept the proposal. It gets the next 4-digit sequential ID (`0001`, `0002`, ...), and `docs/adr/index.md` is refreshed if present. Omit the target when exactly one proposed draft exists:

```console
$ adrkeep accept
accept: 0001 (accepted) -> docs/adr/0001-use-postgresql-for-primary-storage.md

```

Proposals that are turned down are numbered too. This one also sets metadata with flags instead of editing the file:

```console
$ adrkeep propose "Adopt OpenTelemetry for Tracing" --owner "@platform-team" --tag observability
propose: XXXX (proposed) -> docs/adr/XXXX-adopt-opentelemetry-for-tracing.md

$ adrkeep reject
reject: 0002 (rejected) -> docs/adr/0002-adopt-opentelemetry-for-tracing.md

```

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

```console
$ adrkeep propose "Adopt CockroachDB for Multi-Region Writes"
propose: XXXX (proposed) -> docs/adr/XXXX-adopt-cockroachdb-for-multi-region-writes.md

$ adrkeep supersede 0001 XXXX-adopt-cockroachdb-for-multi-region-writes --accept
supersede: 0001 (superseded) -> docs/adr/0001-use-postgresql-for-primary-storage.md

```

This promotes the replacement to `0003` (`accepted`, with `supersedes: ["0001"]`), marks `0001` as `superseded` (`superseded_by: "0003"`), and refreshes `index.md`.

To retire a decision without a direct replacement:

```console
$ adrkeep deprecate 0003 --reason "Replaced by managed cloud service"
deprecate: 0003 (deprecated) -> docs/adr/0003-adopt-cockroachdb-for-multi-region-writes.md

$ adrkeep list
0000 | accepted   | [..] | Record Architecture Decisions
0001 | superseded | [..] | Use PostgreSQL for Primary Storage
0002 | rejected   | [..] | Adopt OpenTelemetry for Tracing
0003 | deprecated | [..] | Adopt CockroachDB for Multi-Region Writes

```

---

## 5. Regenerate the Index and Run Audits

Rebuild `index.md` (optionally with a Mermaid lineage graph), run the full audit (`ADR001`–`ADR011`), and run the pre-merge gate, which also fails on proposed / `XXXX-` drafts (`ADR006`):

```console
$ adrkeep index --mermaid
index: 1 file(s) updated

$ adrkeep audit
OK: audited 4 ADR record(s) and 0 source file(s) with 0 errors and 0 warnings (0 grandfathered).

$ adrkeep audit --pre-merge
OK: audited 4 ADR record(s) and 0 source file(s) with 0 errors and 0 warnings (0 grandfathered).

```

Next steps:

* Wire the audit into `pre-commit` and CI with [Auditing & CI](../guides/auditing-and-ci.md).
* Customize directories, ID strategies, and grandfathering watermarks in [Configuration](configuration.md).
* Migrating an older repo? Read [Migrating from `pyadr`](migrating-from-pyadr.md).
