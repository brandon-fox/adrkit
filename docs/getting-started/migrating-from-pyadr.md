# Migrating from `pyadr` and `git-adr`

`adrkeep` removes the Python 3.12+ upgrade block and the `GitPython` / `cleo` lockfile churn that `pyadr` brings, without a flag-day rewrite of existing repositories. It reads a `pyadr` repository as it is: the `.adr` INI config, MADR 2.1.2 records, and `XXXX-` drafts. Nothing needs converting.

## Drop-In Compatibility Guarantees

1. **Zero Config Changes Required:** `adrkeep` reads legacy `.adr` INI (`[adr]` `records-dir = ...`) and `.git/config` sections natively.
2. **Format-Preserving Updates (`Invariant I4`):** Mutating a Format v1 (`MADR 2.1.2`) ADR via `accept`, `reject`, `deprecate`, or `supersede` patches only `* Status:`, `* Date:`, and `* Supersedes:` bullets in place—leaving prose, bullet style (`*` vs `-`), and CRLF/LF line endings intact.
3. **pyadr Global Options Accepted:** `-n`/`--no-interaction` (same as `--non-interactive`), `-q`/`--quiet`, `-v`/`-vv`/`-vvv`/`--verbose`, `--ansi`, and `--no-ansi` work before or after any command, so existing scripts keep running. Only `-n` changes behavior; the rest have no effect.
4. **Bug Fixes Over Upstream `pyadr`:**
   * `pyadr toc` (`adrkeep index`) renders `Proposed Records` cleanly alongside accepted, superseded, deprecated, and rejected sections.
   * `pyadr check-adr-repo` (`adrkeep audit --compat-pyadr`) permits `XXXX-` drafts while still enforcing `ADR001`, `ADR002` (status/prefix), `ADR003`, and `ADR009`.
   * `deprecate`, `supersede`, and `git-adr commit` are implemented end-to-end.

---

## Side-by-Side Command Mapping

| Legacy Command | `adrkeep` Equivalent | Notes |
| :--- | :--- | :--- |
| `pyadr init` / `git adr init` | `adrkeep init [--format v1]` | `pyadr`/`git-adr` personas default to Format v1 unless `.adr.toml` exists; `git-adr init` runs `git init` if needed |
| `pyadr new "Title"` | `adrkeep propose "Title"` | Auto-detects Format v1 repos and uses the built-in `legacy-madr2` template (like `pyadr`, a repo `template.md` is not read) |
| `git adr new "Title"` | `adrkeep propose "Title" --branch --stage` | Creates `adr/propose-<slug>` from `base_branch` and stages file |
| `pyadr accept [<target>]` | `adrkeep accept [<target>]` | Auto-resolves sole `proposed` ADR if target is omitted |
| `pyadr reject [<target>]` | `adrkeep reject [<target>]` | Promotes to sequential `NNNN-<slug>.md` with status `rejected` |
| `pyadr deprecate <id>` | `adrkeep deprecate <id> [--reason "..."]` | Newly implemented (was missing upstream) |
| `pyadr supersede <old> <new>` | `adrkeep supersede <old> <new> [--accept]` | Newly implemented with DAG cycle detection and atomic write |
| `pyadr toc` | `adrkeep index [--mermaid]` | Fixed `Proposed Records` rendering |
| `pyadr check-adr-repo` | `adrkeep audit --compat-pyadr` | Permits `XXXX-` drafts |
| `git adr pre-merge-checks` | `adrkeep audit --pre-merge` | Blocks `proposed` / `XXXX-` drafts with `ADR006` |
| `pyadr helper title-slug ...` | `adrkeep helper title-slug ...` | Also supports `title-lowercase` and `sync-filename` |

---

## Gradual Adoption Strategy

### Step 1: Swap the Package Without Touching ADRs

```bash
pip uninstall pyadr
pip install adrkeep
```

The wheel installs a `pyadr` command, so scripts and habits keep working. This is the classic `pyadr` workflow running on `adrkeep` (the block runs in CI against the current binary):

```console
$ pyadr init
init: 0000 (accepted) -> docs/adr/0000-record-architecture-decisions.md

$ pyadr new "Use PostgreSQL for Primary Storage"
propose: XXXX (proposed) -> docs/adr/XXXX-use-postgresql-for-primary-storage.md

$ pyadr accept
accept: 0001 (accepted) -> docs/adr/0001-use-postgresql-for-primary-storage.md

$ pyadr toc
index: 1 file(s) updated

$ pyadr check-adr-repo
OK: audited 2 ADR record(s) and 0 source file(s) with 0 errors and 0 warnings (0 grandfathered).

```

In an existing repository, run `pyadr check-adr-repo` once and commit. Existing records are not rewritten; status changes edit only the header bullets.

### Step 2: Point `pre-commit` at the PyPI Package

Replace the `pyadr` hook with a `local` hook that installs the `adrkeep` wheel, as shown in [Auditing & CI](../guides/auditing-and-ci.md#pre-commit-hooks), using `entry: pyadr check-adr-repo`. Referencing this Git repository instead makes `pre-commit` build the Rust source, which needs a Rust toolchain.

### Step 3: Introduce `.adr.toml` with Grandfathering Watermarks

To enforce placeholder checks (`ADR005`) and non-empty `affects:` globs (`ADR010`) on **new** ADRs without breaking historical records, add a grandfathering watermark:

```toml
records_dir = "doc/decisions"
default_archetype = "default"
id_strategy = "draft-xxxx"

[audit]
enforce_strict_after_id = 45
# or by date:
# enforce_strict_after_date = "2026-01-01"
```

Records with ID `<= 0045` have `ADR002` (slug drift), `ADR004`, `ADR005`, and `ADR010` findings marked `is_grandfathered: true`, keeping the CI exit code at `0`.

## Differences from `pyadr` Worth Knowing

* `pyadr new` uses `adrkeep`'s built-in MADR template. Like `pyadr`, it does not read a repo `template.md`.
* Slugs transliterate letters such as `ß`, `ø`, and `æ` (`Straße` gives `strasse`), as `python-slugify` does.
* Converting Format v1 records to YAML frontmatter (`adrkeep migrate`) is deferred past v0.1 and not supported yet. Format v1 repositories are fully supported as they are.
