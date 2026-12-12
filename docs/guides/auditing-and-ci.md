# Auditing & CI Governance

`adrkeep audit` runs eleven static checks (`ADR001`–`ADR011`) across your ADR directory, archetype schemas, `affects:` path globs, and source code citations in a single `.gitignore`-aware pass.

## Rule Catalog (`ADR001`–`ADR011`)

| Rule ID | Name | Default Severity | Grandfatherable? | What It Checks |
| :--- | :--- | :--- | :--- | :--- |
| `ADR001` | Duplicate ID | `error` | No | Two or more ADRs share the same 4-digit prefix (`0001`, etc.). |
| `ADR002` | Filename / Slug Drift | `error` | Slug drift only (`--fix`) | Prefix disagrees with status (`XXXX-` vs `NNNN-`) or filename slug mismatches `# <Title>`. |
| `ADR003` | Missing Core Metadata | `error` | No | Unclosed YAML fence, missing H1 title, unrecognized status, or invalid ISO-8601 `YYYY-MM-DD` date. |
| `ADR004` | Archetype Schema Violation | `error` | Yes | Unknown archetype, missing/empty required frontmatter key, `max_ttl_days` breach (`Invariant I5`), invalid glob, or missing required `##` heading. |
| `ADR005` | Unfilled Boilerplate | `error` | Yes | Template placeholders (`TBD`, `TODO`, `YYYY-MM-DD`, `[short title`, `[Describe`, `[option 1]`) outside fenced code blocks. |
| `ADR006` | Proposed ADR on Protected Branch | `error` (`--pre-merge`) | No | Blocks merging `proposed` or `XXXX-` drafts under `--pre-merge` (`git adr pre-merge-checks`). |
| `ADR007` | Stale Proposal | `warning` | No | `proposed` ADR older than `max_proposed_age_days` (default `30`). |
| `ADR008` | Expired Decision or Waiver | `error` / `warning` | No | `accepted` record where `review_after < today` (`error` if archetype sets `max_ttl_days`, else `warning`). |
| `ADR009` | Broken or Cyclic Supersession Link | `error` | No | Missing target ID, asymmetric `superseded_by` / `supersedes` link, non-accepted successor, or cycle (`Invariant I2`). |
| `ADR010` | Dead `affects` Path Glob | `warning` | Yes | Frontmatter `affects:` glob pattern matches zero non-ignored repository files. |
| `ADR011` | Stale In-Code Reference | `warning` | No | Source comment matching `ADR-NNNN` cites a `rejected`, `deprecated`, `superseded`, or nonexistent ADR. |

---

## Execution Modes & Auto-Fix

```bash
# Full governance check (ADR001-ADR011, excluding ADR006 draft blocker)
adrkeep audit

# Pre-merge branch gate (enables ADR006; fails on proposed / XXXX- drafts)
adrkeep audit --pre-merge

# Legacy pyadr structural check (permits XXXX- drafts; checks ADR001/ADR002 prefix/ADR003/ADR009)
adrkeep audit --compat-pyadr

# Auto-fix ADR002 filename-slug drift before auditing
adrkeep audit --fix

# Fail CI (exit code 1) on non-grandfathered warnings too
adrkeep audit --pre-merge --deny-warnings
```

---

## Progressive Rollout with Grandfathering

Historical ADRs do not need to be rewritten to adopt `adrkeep`. Configure watermarks in `.adr.toml` or `pyproject.toml`:

```toml
[audit]
enforce_strict_after_id = 45
# Optional date cutoff (YYYY-MM-DD):
enforce_strict_after_date = "2026-01-01"
```

When either threshold applies (`numeric_id <= enforce_strict_after_id` or `date <= enforce_strict_after_date`):

* `ADR002` (title-slug drift), `ADR004`, `ADR005`, and `ADR010` emit findings with `is_grandfathered: true`.
* Grandfathered findings remain visible in JSON output (`grandfathered_count`) without incrementing `error_count` or `warning_count` or failing CI.
* Structural integrity rules (`ADR001`, `ADR003`, `ADR008`, `ADR009`, `ADR011`) always stay enforced.

---

## Reporters & CI Integration

### Output Formats (`--format`)

SARIF output also exists in the binary but is deferred past v0.1 ([ADR-0008](../adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md)).

| Format | Flag | Purpose |
| :--- | :--- | :--- |
| Human terminal | `--format text` | Concise `severity [RULE] file:line: message` lines (default) |
| Structured JSON | `--format json` | `CliEnvelope<AuditReport>` matching [`audit-report.schema.json`](https://github.com/brandon-fox/adrkeep/blob/main/schemas/audit-report.schema.json) |
| GitHub Annotations | `--format github` | Emits `::error` / `::warning` workflow annotations inline on pull requests |

### GitHub Actions Example

```yaml
- name: Install adrkeep
  run: pip install adrkeep

- name: Audit ADRs (pre-merge gate with inline annotations)
  run: adrkeep audit --pre-merge --format github
```

### `pre-commit` Hooks

Install the hook from PyPI with a `local` hook. This avoids building the Rust source, which is what happens when `pre-commit` installs a `language: python` hook straight from this Git repository:

```yaml
- repo: local
  hooks:
    - id: adrkeep-audit
      name: Audit ADRs (adrkeep)
      entry: adrkeep audit
      language: python
      additional_dependencies: ["adrkeep==0.1.1"] # x-release-please-version
      pass_filenames: false
      always_run: true
```

The pin is bumped by release-please on every release. Swap `entry` for `adrkeep audit --pre-merge` or `pyadr check-adr-repo` as needed.

Teams that do have a Rust toolchain can reference this repository directly. These are the hooks it publishes, included from [`.pre-commit-hooks.yaml`](https://github.com/brandon-fox/adrkeep/blob/main/.pre-commit-hooks.yaml):

```yaml
--8<-- ".pre-commit-hooks.yaml"
```
