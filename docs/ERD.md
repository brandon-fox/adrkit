# Entity-Relationship Diagram (ERD) & Canonical Data Model: `adrkeep`

**Status:** Baseline v0.1 Domain Model (Normative Wire Schemas in [schemas/](https://github.com/brandon-fox/adrkeep/tree/main/schemas/) & Living Specs in [openspec/specs/](https://github.com/brandon-fox/adrkeep/tree/main/openspec/specs/))  
**Companion Documents:**
* Product Requirements Document: [PRD.md](./PRD.md)
* Technical Architecture Overview: [SPEC.md](./SPEC.md)
* Living Capability Specifications: [openspec/specs/](https://github.com/brandon-fox/adrkeep/tree/main/openspec/specs/)

---

## 1. Git-Native Persistence Projection

`adrkeep` treats the local Git repository and filesystem as the single source of truth—no external database is required. At runtime, `adrkeep-core` projects configuration files (`.adr.toml`, `pyproject.toml`, `.adr`, `git config`), template packs (`template.md.j2` + `schema.yaml`), Markdown ADRs (`docs/adr/*.md`), and source tree references (`# ADR-NNNN`) deterministically into an in-memory relational and directed-acyclic-graph (DAG) model in under 5 milliseconds. An optional generated manifest (`docs/adr/.index.json`) mirrors the projected graph for CI scorecards and zero-parse tooling integration.

---

## 2. Canonical Entity-Relationship Diagram

```mermaid
erDiagram
    REPOSITORY {
        string repo_id PK "SHA-256 of canonical repo root or git remote"
        string root_path "Absolute path to git working tree root"
        string records_dir "Configured ADR directory default docs/adr"
        string config_source "toml | pyproject | legacy_ini | default"
        string id_strategy "draft-xxxx | sequential"
        string default_archetype "Fallback archetype name e.g. default"
        int strict_after_id "Nullable grandfathering ID watermark"
        date strict_after_date "Nullable grandfathering ISO date watermark"
    }

    TEMPLATE_PACK {
        string pack_id PK "Unique pack identifier e.g. builtin or acme-pack"
        string source_tier "builtin | org_pack | repo_local"
        string source_uri "Embedded URI, local dir path, or git remote URL"
        string pinned_revision "Nullable immutable commit SHA or semver tag"
    }

    ARCHETYPE {
        string archetype_id PK "Composite pack_id::name"
        string pack_id FK "Owning template pack"
        string name "e.g. default, security-waiver, data-contract"
        string inherits_from "Nullable parent archetype name"
        int max_ttl_days "Nullable max review_after window in days"
        string_array forbid_placeholders "Disallowed tokens e.g. TBD, TODO"
    }

    SCHEMA_CONSTRAINT {
        string constraint_id PK "Deterministic hash of archetype + key"
        string archetype_id FK "Target archetype"
        string target_kind "frontmatter | section"
        string key_or_heading "Frontmatter key or Markdown H2 heading"
        string value_type "string | list_str | list_glob | date | markdown"
        bool is_required "Whether missing field triggers ADR004 error"
        string validation_rule "Nullable regex, min_items, or date bound"
    }

    ADR_RECORD {
        string adr_uid PK "Canonical relative file path or UUID"
        string repo_id FK "Owning repository"
        string archetype_id FK "Resolved archetype governing validation"
        int numeric_id UK "Nullable 0000-9999; null only while XXXX draft"
        bool is_draft_xxxx "True when filename starts with XXXX-"
        string slug "ASCII kebab-case slug derived from title"
        string file_path UK "Repo-relative Markdown file path"
        string format_version "v1_madr2 | v2_frontmatter"
        string title "H1 title text"
        string status "proposed | accepted | rejected | deprecated | superseded"
        date date "ISO-8601 frontmatter date (frontmatter.date)"
        date review_after "Nullable ISO-8601 expiry or revisit date"
        string content_sha256 "File digest for deterministic caching"
    }

    ADR_SECTION {
        string section_id PK "adr_uid::heading_slug"
        string adr_uid FK "Parent ADR record"
        int heading_level "Markdown heading depth 1..6"
        string heading_text "Raw heading label without # prefix"
        int line_start "1-indexed start line from pulldown-cmark"
        int line_end "1-indexed inclusive end line"
        string body_markdown "Raw section Markdown body"
    }

    ADR_STAKEHOLDER {
        string stakeholder_id PK "adr_uid::role::principal"
        string adr_uid FK "Parent ADR record"
        string role "owner | decider | reviewer | consulted"
        string principal "GitHub handle, team slug, or email"
    }

    ADR_LINK {
        string link_id PK "source_adr_uid::relation::target_numeric_id"
        string source_adr_uid FK "Originating ADR record"
        int target_numeric_id "Target 4-digit ADR number"
        string relation_type "supersedes | superseded_by | relates_to | amends"
        bool is_reciprocal "True if target file contains matching backlink"
        int line_number "1-indexed line where link is declared"
    }

    CODE_SCOPE_GLOB {
        string scope_id PK "adr_uid::glob_pattern"
        string adr_uid FK "Owning ADR record"
        string glob_pattern "Glob expression from frontmatter affects"
        int matched_files_count "Count of non-ignored repo files matched"
    }

    CODE_CITATION {
        string citation_id PK "source_file::line_number::cited_numeric_id"
        string repo_id FK "Owning repository"
        int cited_numeric_id "Parsed NNNN from ADR-NNNN source comment"
        string source_file "Repo-relative source file path"
        int line_number "1-indexed line number in source file"
        string line_excerpt "Trimmed source line for SARIF/context preview"
    }

    AUDIT_RUN {
        string run_id PK "UUIDv7 or deterministic timestamp-hash"
        string repo_id FK "Audited repository"
        string mode "full | pre_merge | compat_pyadr"
        datetime executed_at "UTC RFC-3339 timestamp"
        int error_count "Total error-severity findings"
        int warning_count "Total warning-severity findings"
        int exit_code "0 pass | 1 audit errors | 2 usage/config error"
    }

    AUDIT_FINDING {
        string finding_id PK "run_id::rule_id::file_path::line_start"
        string run_id FK "Owning audit run"
        string adr_uid FK "Nullable ADR record associated with finding"
        string rule_id "ADR001 .. ADR011"
        string severity "error | warning | info"
        string file_path "Affected ADR or source file path"
        int line_start "1-indexed start line for SARIF/GitHub"
        int line_end "1-indexed end line"
        bool is_grandfathered "True if suppressed by strict_after watermark"
        string remediation_hint "Actionable human + agent fix instruction"
    }

    AGENT_CONTEXT_BUNDLE {
        string bundle_id PK "SHA-256 of query paths, diff base, and HEAD SHA"
        string repo_id FK "Target repository"
        string diff_base "Nullable git ref e.g. origin/main"
        int token_budget "Requested soft token cap for decision summaries"
        int token_estimate "Estimated tokens in rendered active_decisions"
        datetime generated_at "UTC RFC-3339 timestamp"
    }

    REPOSITORY ||--o{ ADR_RECORD : "contains"
    REPOSITORY ||--o{ CODE_CITATION : "indexes"
    REPOSITORY ||--o{ AUDIT_RUN : "executes"
    REPOSITORY ||--o{ AGENT_CONTEXT_BUNDLE : "scopes"
    TEMPLATE_PACK ||--|{ ARCHETYPE : "bundles"
    ARCHETYPE ||--o{ SCHEMA_CONSTRAINT : "declares"
    ARCHETYPE ||--o{ ADR_RECORD : "validates"
    ADR_RECORD ||--|{ ADR_SECTION : "parses_into"
    ADR_RECORD ||--o{ ADR_STAKEHOLDER : "assigns"
    ADR_RECORD ||--o{ ADR_LINK : "declares"
    ADR_RECORD ||--o{ CODE_SCOPE_GLOB : "governs"
    ADR_RECORD |o--o{ CODE_CITATION : "referenced_by"
    AUDIT_RUN ||--o{ AUDIT_FINDING : "emits"
    ADR_RECORD |o--o{ AUDIT_FINDING : "flagged_in"
    AGENT_CONTEXT_BUNDLE }o--o{ ADR_RECORD : "selects_active_or_guardrail"
```

---

## 3. Domain Integrity Invariants (I1–I6)

Every mutation and audit pass enforces six formal invariants defined in `adrkeep-core`:

| Invariant | Formal Rule | Enforcing Subsystem |
| :--- | :--- | :--- |
| **I1: Draft & Numeric ID Exclusivity** | `is_draft_xxxx == true` implies `numeric_id == null` AND `status == proposed`. Once promoted (`accept` or `reject`), `numeric_id` is non-null, zero-padded to 4 digits (`0000`–`9999`), and strictly unique across `ADR_RECORD` in a `REPOSITORY`. | `lifecycle.rs` & `ADR001`/`ADR002` |
| **I2: Supersession DAG & Reciprocity** | Edges of type `supersedes` and `superseded_by` form a strict Directed Acyclic Graph (zero self-loops, zero cycles). Every `superseded` record MUST declare `superseded_by -> NNNN`, and target `NNNN` MUST carry a reciprocal `supersedes` link (`is_reciprocal == true`) and resolve to an active or chain-terminating `accepted` record. | `lifecycle::supersede` & `ADR009` |
| **I3: Monotonic Terminal States** | `rejected`, `deprecated`, and `superseded` are terminal sink states. Lifecycle commands refuse transitions out of terminal states unless forced by explicit manual override (`--force`). | `lifecycle.rs` state machine |
| **I4: Format-Preserving Updates** | Mutating metadata or links on a `format_version == v1_madr2` record writes updates back in MADR 2.1.2 bullet syntax without rewriting untouched sections; conversion to `v2_frontmatter` occurs only via explicit `adrkeep migrate`. | `crates/adrkeep-core/src/parser/writer.rs` |
| **I5: Bounded Waiver TTL** | If an `ARCHETYPE` defines `max_ttl_days`, then `review_after` MUST be present and satisfy `date < review_after <= date + max_ttl_days`. Any `accepted` record with `today > review_after` triggers `ADR008`. | `templates/schema.rs` & `ADR004`/`ADR008` |
| **I6: Negative-Constraint Completeness** | Whenever an `AGENT_CONTEXT_BUNDLE` matches a file path via `CODE_SCOPE_GLOB` or `CODE_CITATION` to an `ADR_RECORD` with status `superseded`, `rejected`, or `deprecated`, that record MUST NOT appear in `active_decisions` and MUST appear in `do_not_follow`. | `agent/context.rs` |

---

## 4. Authoritative SDD JSON Schema Contracts (`schemas/`)

Under `adrkeep`'s Spec-Driven Development discipline, these Draft 2020-12 JSON Schemas are committed under `schemas/` before code implementation and validated automatically on every test run.

### 4.1 `schemas/adr-frontmatter.schema.json`

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "urn:adrkeep:schema:v1:adr-frontmatter",
  "title": "ADRFormatV2Frontmatter",
  "type": "object",
  "required": ["status", "date"],
  "additionalProperties": true,
  "properties": {
    "status": {
      "type": "string",
      "enum": ["proposed", "accepted", "rejected", "deprecated", "superseded"]
    },
    "date": {
      "type": "string",
      "format": "date"
    },
    "archetype": {
      "type": "string",
      "pattern": "^[a-z0-9][a-z0-9-]*$",
      "default": "default"
    },
    "owners": {
      "type": "array",
      "items": { "type": "string", "minLength": 1 }
    },
    "deciders": {
      "type": "array",
      "items": { "type": "string", "minLength": 1 }
    },
    "tags": {
      "type": "array",
      "items": { "type": "string", "minLength": 1 },
      "uniqueItems": true
    },
    "affects": {
      "type": "array",
      "items": { "type": "string", "minLength": 1 }
    },
    "review_after": {
      "type": ["string", "null"],
      "format": "date"
    },
    "supersedes": {
      "type": "array",
      "items": { "type": "string", "pattern": "^[0-9]{4}$" }
    },
    "superseded_by": {
      "type": ["string", "null"],
      "pattern": "^[0-9]{4}$"
    },
    "relates_to": {
      "type": "array",
      "items": { "type": "string", "pattern": "^[0-9]{4}$" }
    },
    "deprecation_reason": {
      "type": ["string", "null"]
    }
  }
}
```

### 4.2 `schemas/cli-envelope.schema.json`

Every `adrkeep <subcommand> --json` invocation returns an instance matching this envelope so coding agents parse outcomes and self-heal failures uniformly:

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "urn:adrkeep:schema:v1:cli-envelope",
  "title": "AdrCliJsonEnvelope",
  "type": "object",
  "required": ["schema_version", "ok", "command", "exit_code", "data", "diagnostics"],
  "additionalProperties": false,
  "properties": {
    "schema_version": {
      "type": "string",
      "const": "1.0"
    },
    "ok": {
      "type": "boolean"
    },
    "command": {
      "type": "string"
    },
    "exit_code": {
      "type": "integer",
      "minimum": 0
    },
    "data": {
      "type": ["object", "array", "null"]
    },
    "diagnostics": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["code", "severity", "message"],
        "properties": {
          "code": { "type": "string" },
          "severity": { "type": "string", "enum": ["error", "warning", "info"] },
          "file_path": { "type": ["string", "null"] },
          "line_start": { "type": ["integer", "null"], "minimum": 1 },
          "line_end": { "type": ["integer", "null"], "minimum": 1 },
          "message": { "type": "string" },
          "remediation_hint": { "type": ["string", "null"] }
        }
      }
    }
  }
}
```

### 4.3 `schemas/context-bundle.schema.json`

Defines the `data` payload returned by `adrkeep context --json` and the `adr_context_for_paths` MCP tool:

```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "urn:adrkeep:schema:v1:context-bundle",
  "title": "AgentContextBundle",
  "type": "object",
  "required": [
    "queried_paths",
    "token_budget",
    "token_estimate",
    "truncated",
    "active_decisions",
    "do_not_follow"
  ],
  "additionalProperties": false,
  "properties": {
    "queried_paths": {
      "type": "array",
      "items": { "type": "string" }
    },
    "diff_base": {
      "type": ["string", "null"]
    },
    "token_budget": {
      "type": "integer",
      "minimum": 100
    },
    "token_estimate": {
      "type": "integer",
      "minimum": 0
    },
    "truncated": {
      "type": "boolean"
    },
    "active_decisions": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["id", "title", "status", "path", "matched_by", "decision_summary"],
        "properties": {
          "id": { "type": "string", "pattern": "^[0-9]{4}$" },
          "title": { "type": "string" },
          "status": { "type": "string", "const": "accepted" },
          "archetype": { "type": "string" },
          "path": { "type": "string" },
          "matched_by": {
            "type": "array",
            "items": { "type": "string" }
          },
          "owners": {
            "type": "array",
            "items": { "type": "string" }
          },
          "review_after": { "type": ["string", "null"], "format": "date" },
          "decision_summary": { "type": "string" },
          "key_consequences": {
            "type": "array",
            "items": { "type": "string" }
          }
        }
      }
    },
    "do_not_follow": {
      "type": "array",
      "items": {
        "type": "object",
        "required": ["id", "title", "status", "path", "notice"],
        "properties": {
          "id": { "type": "string" },
          "title": { "type": "string" },
          "status": { "type": "string", "enum": ["rejected", "deprecated", "superseded"] },
          "superseded_by": { "type": ["string", "null"] },
          "path": { "type": "string" },
          "notice": { "type": "string" }
        }
      }
    }
  }
}
```
