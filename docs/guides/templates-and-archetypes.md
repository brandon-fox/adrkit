# Templates & Archetypes

An archetype is a named ADR template: a sandboxed Jinja2 template (`template.md.j2`, rendered with `minijinja`) plus an optional governance contract (`schema.yaml`) that `adrkeep audit` enforces as rule `ADR004`.

## Supported Archetypes (v0.1)

| Archetype | Format | Required Frontmatter | Required Sections (`##`) | Used For |
| :--- | :--- | :--- | :--- | :--- |
| `default` | Format v2 (YAML frontmatter) | `status`, `date` | `Context`, `Decision`, `Consequences` | New `.adr.toml` repositories |
| `legacy-madr2` | Format v1 (MADR 2.1.2) | `* Status:`, `* Date:` | `Context and Problem Statement`, `Decision Outcome` | `pyadr` repositories; auto-selected for Format v1 |

Choose one explicitly with `adrkeep propose "Title" --type <archetype>`, or set `default_archetype` in [Configuration](../getting-started/configuration.md).

Inspect what is installed and which tier each archetype resolves from:

```bash
adrkeep templates list
adrkeep templates show default
```

!!! note "Deferred past v0.1"
    The binary also contains the `security-waiver`, `data-contract`, `vendor-eval`, and `rfc-lite` archetypes, organization template packs (`template_pack_dir`), and `adrkeep templates list` shows them. They are frozen and outside the v0.1 contract per [ADR-0008](../adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md), so they are not documented here.

---

## Sandboxed Template Variables

Templates run inside a `minijinja::Environment` with a fuel limit of `50_000` operations and no filesystem loader (runaway loops and `include`/`extends` escapes fail cleanly).

Available template context variables:

* `title`, `status`, `date`, `archetype`
* `owners`, `deciders`, `tags`, `affects` (lists of strings)
* `review_after` (optional `YYYY-MM-DD` string)
* `context`, `decision`, `consequences` (prose strings)

---

## Repo-Local Overrides

A directory `<records_dir>/.templates/<name>/` containing `template.md.j2` (and optionally `schema.yaml`) takes precedence over the built-in archetype of the same name. Without a local `schema.yaml`, an override of a built-in name inherits the built-in schema. Overrides and brand-new custom archetypes work today but are not part of the v0.1 contract; treat them as experimental.
