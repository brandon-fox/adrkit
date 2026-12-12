# Migrating from `pyadr` and `git-adr`

`adrkeep` was built to eliminate Python 3.12+ upgrade blocks and `GitPython` / `cleo` lockfile churn without forcing a flag-day rewrite of existing repositories.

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

| Legacy Command | `adrkeep` Equivalent (`adr`) | Notes |
| :--- | :--- | :--- |
| `pyadr init` / `git adr init` | `adrkeep init [--format v1]` | `pyadr`/`git-adr` personas default to Format v1 unless `.adr.toml` exists; `git-adr init` runs `git init` if needed |
| `pyadr new "Title"` | `adrkeep propose "Title"` | Auto-detects Format v1 repos (`legacy-madr2` + `<records_dir>/template.md` when present) |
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

### Step 1: Swap the CLI Binary Without Touching ADRs

Replace `pyadr` in CI / `.pre-commit-config.yaml` with `adrkeep`'s `pyadr` or `adr` entrypoint. Existing `.adr` files and MADR 2.1.2 history remain valid with zero diffs.

### Step 2: Introduce `.adr.toml` with Grandfathering Watermarks

To enforce modern archetypes, placeholder checks (`ADR005`), and non-empty `affects:` globs (`ADR010`) on **new** ADRs without breaking historical records, add a grandfathering watermark:

```toml
records_dir = "doc/decisions"
default_archetype = "default"
id_strategy = "draft-xxxx"

[audit]
enforce_strict_after_id = 45
# or by date:
# enforce_strict_after_date = "2026-01-01"
```

Records with ID `<= 0045` will have `ADR002` (slug drift), `ADR004`, `ADR005`, and `ADR010` flagged with `is_grandfathered: true`, keeping CI exit code `0`.

### Step 3: Optionally Migrate Format v1 Files to YAML Frontmatter

When your team is ready to adopt YAML frontmatter fields (`owners`, `tags`, `affects`, `review_after`), convert individual ADRs or the entire directory cleanly:

```bash
# Convert a single ADR
adrkeep migrate 0001 --to-v2

# Convert all Format v1 ADRs in records_dir
adrkeep migrate --all --to-v2
```

`migrate` preserves the H1 title, status, date, deciders, supersession links, and Markdown prose verbatim while stripping legacy header bullets.
