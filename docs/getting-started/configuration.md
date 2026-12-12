# Configuration

`adrkeep` resolves configuration deterministically without external databases or network calls. Legacy `pyadr` / `git-adr` repositories work out of the box alongside modern `.adr.toml` projects.

## Precedence Order

Settings layer from **lowest** to **highest** precedence:

| Priority | Source | Example Keys | Notes |
| :--- | :--- | :--- | :--- |
| 1 (Highest) | CLI flags | `--records-dir`, `--repo-root` | Scoped to a single invocation; `--records-dir` beats every other source |
| 2 | Environment variables | `ADR_RECORDS_DIR`, `ADR_DEFAULT_ARCHETYPE`, `ADR_BASE_BRANCH`, `ADR_ID_STRATEGY` | Sets `config_source = "env"` when any override is non-empty |
| 3 | `.adr.toml` | `[tool.adr]`, `[adr]`, or root keys + `[audit]` | Recommended for new projects |
| 4 | `pyproject.toml` | `[tool.adr]` + `[tool.adr.audit]` | Ideal for Python projects already tracking tooling in `pyproject.toml` |
| 5 | `.adr` INI | `[adr]` `records-dir = ...` | Legacy `pyadr` configuration format |
| 6 | `.git/config` INI | `[adr]` or `[git-adr]` sections | Parsed directly by `adrkeep-core` without spawning `git` |
| 7 (Lowest) | Built-in defaults | `records_dir = "docs/adr"`, `id_strategy = "draft-xxxx"`, `default_archetype = "default"` | Always available even in empty directories |

Inspect the active resolved configuration and winning source at any time:

```bash
adrkeep config --json
```

---

## `.adr.toml` Reference

`adrkeep` accepts top-level keys (written by `adrkeep init`), `[adr]`, or `[tool.adr]` inside `.adr.toml`:

```toml
records_dir = "docs/adr"
default_archetype = "default"
id_strategy = "draft-xxxx"          # or "sequential"
base_branch = "main"

[audit]
enforce_strict_after_id = 45        # grandfather records <= 0045
enforce_strict_after_date = "2026-01-01"
max_proposed_age_days = 30          # ADR007 warning threshold (clamped >= 1)
scan_code_refs = true               # ADR011 source citation scanner
```

### Equivalent `pyproject.toml` Layout

If you prefer keeping configuration inside `pyproject.toml` (while keeping `dependencies = []`):

```toml
[tool.adr]
records_dir = "docs/adr"
default_archetype = "default"
id_strategy = "draft-xxxx"
base_branch = "main"

[tool.adr.audit]
enforce_strict_after_id = 45
max_proposed_age_days = 30
scan_code_refs = true
```

---

## Configuration Fields

| Key | Type | Default | Description |
| :--- | :--- | :--- | :--- |
| `records_dir` | string | `"docs/adr"` | Repository-relative folder storing ADR Markdown files (INI alias: `records-dir`). |
| `id_strategy` | string | `"draft-xxxx"` | `"draft-xxxx"` writes `XXXX-<slug>.md` drafts until promotion; `"sequential"` assigns `NNNN-<slug>.md` immediately. |
| `default_archetype` | string | `"default"` | Fallback archetype used by `adrkeep propose` when `--type` is omitted (Format v1 repos auto-select `"legacy-madr2"`). v0.1 supports `default` and `legacy-madr2`. |
| `base_branch` | string | `"main"` | Base git ref used when `git-adr` creates `adr/propose-<slug>` branches. |
| `audit.enforce_strict_after_id` | integer? | `None` | Marks `ADR002` (slug drift), `ADR004`, `ADR005`, and `ADR010` findings as `is_grandfathered = true` when `numeric_id <= limit`. |
| `audit.enforce_strict_after_date` | string? | `None` | Marks the same strict rules as grandfathered when `date <= enforce_strict_after_date` (`YYYY-MM-DD`). |
| `audit.max_proposed_age_days` | integer | `30` | Days before an open `proposed` ADR triggers warning `ADR007`. |
| `audit.scan_code_refs` | bool | `true` | Enables scanning repository source comments for stale `ADR-NNNN` references (`ADR011`). |

---

## Environment Variables

| Variable | Overrides |
| :--- | :--- |
| `ADR_RECORDS_DIR` | `records_dir` |
| `ADR_DEFAULT_ARCHETYPE` | `default_archetype` |
| `ADR_BASE_BRANCH` | `base_branch` |
| `ADR_ID_STRATEGY` | `id_strategy` (`draft-xxxx`, `draft_xxxx`, `sequential`) |
| `ADR_AGENT` | Not a config key: `1`/`true`/`yes` forces non-interactive mode (so does `CI` or a non-TTY `stdin`) |

`template_pack_dir` / `ADR_TEMPLATE_PACK_DIR` (organization template packs) are still parsed but deferred past v0.1 per [ADR-0008](../adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md), so they are not documented here.
