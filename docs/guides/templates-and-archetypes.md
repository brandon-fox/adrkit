# Templates & Archetypes

`adrkeep` pairs sandboxed Jinja2 templates (`template.md.j2`) rendered via `minijinja` with optional declarative governance contracts (`schema.yaml`).

## 3-Tier Resolution Precedence

When resolving an archetype name (validated strictly against `[a-z0-9_-]+` to prevent path traversal), `adrkeep-core` checks tiers in order:

```mermaid
flowchart LR
    T1["Tier 1: Repo-Local<br/>&lt;records_dir&gt;/.templates/&lt;name&gt;/"] -->|"not found"| T2["Tier 2: Org Pack<br/>template_pack_dir or XDG_CACHE_HOME"]
    T2 -->|"not found"| T3["Tier 3: Built-In<br/>6 embedded archetypes"]
```

If a repo-local or org-pack directory provides `template.md.j2` without a local `schema.yaml`, it automatically inherits the built-in schema when overriding a built-in archetype name (or defaults to standard placeholder rules for brand-new names).

List active archetypes and see which tier won:

```bash
adrkeep templates list
adrkeep templates show security-waiver
```

---

## Built-In Archetypes (Tier 3)

| Archetype | Format | Required Frontmatter | Required Sections (`##`) | Extra Bounds |
| :--- | :--- | :--- | :--- | :--- |
| `default` | Format v2 | `status`, `date` | `Context`, `Decision`, `Consequences` | — |
| `legacy-madr2` | Format v1 | `* Status:`, `* Date:` | `Context and Problem Statement`, `Decision Outcome` | `pyadr` compatible |
| `security-waiver` | Format v2 | `owners` (>= 1), `review_after` | `Context`, `Decision`, `Consequences`, `Security Risk & Mitigations` | `max_ttl_days: 180` |
| `data-contract` | Format v2 | `owners` (>= 1), `affects` (globs >= 1) | `Context`, `Decision`, `Schema & Compatibility`, `Consequences` | Non-empty globs |
| `vendor-eval` | Format v2 | `status`, `date` | `Context`, `Decision`, `Evaluated Alternatives`, `Consequences` | — |
| `rfc-lite` | Format v2 | `status`, `date` | `Context`, `Decision`, `Consequences` | — |

---

## Sandboxed Template Variables

Templates run inside a `minijinja::Environment` with a fuel limit of `50_000` operations and no filesystem loader (runaway loops and `include`/`extends` escapes fail cleanly).

Available template context variables:

* `title`, `status`, `date`, `archetype`
* `owners`, `deciders`, `tags`, `affects` (lists of strings)
* `review_after` (optional `YYYY-MM-DD` string)
* `context`, `decision`, `consequences` (prose strings)

---

## Authoring a Custom Archetype

Create a directory under `<records_dir>/.templates/<archetype-name>/`:

=== "`docs/adr/.templates/api-change/schema.yaml`"

    ```yaml
    description: Breaking or additive public API contract change
    max_ttl_days: 365
    forbid_placeholders:
      - TBD
      - TODO
      - YYYY-MM-DD
    required_frontmatter:
      - key: owners
        field_type: list_str
        required: true
        min_items: 1
      - key: affects
        field_type: list_glob
        required: true
        min_items: 1
      - key: review_after
        field_type: date
        required: true
    required_sections:
      - heading: Context
        required: true
        aliases: ["Context and Problem Statement"]
      - heading: Decision
        required: true
      - heading: Backward Compatibility
        required: true
      - heading: Consequences
        required: true
    ```

=== "`docs/adr/.templates/api-change/template.md.j2`"

    ```jinja
    ---
    status: {{ status }}
    date: {{ date }}
    archetype: api-change
    review_after: {{ review_after }}
    owners:
    {% for o in owners %}  - {{ o | tojson }}
    {% endfor %}affects:
    {% for a in affects %}  - {{ a | tojson }}
    {% endfor %}---

    # {{ title }}

    ## Context

    {{ context }}

    ## Decision

    {{ decision }}

    ## Backward Compatibility

    Document versioning, deprecation window, and migration path.

    ## Consequences

    {{ consequences }}
    ```

Verify it is discovered at `repo_local` tier and test creating a draft:

```bash
adrkeep templates list
adrkeep propose "Introduce v2 Pagination Cursor" \
  --type api-change \
  --owner "@platform-api" \
  --affects "crates/**" \
  --review-after 2027-06-01
```
