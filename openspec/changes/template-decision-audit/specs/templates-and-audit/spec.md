# Templates and Audit Engine Specification

## ADDED Requirements

### Requirement: Template decision consistency (ADR012)
`adrkeep audit` MUST report `ADR012` as an error when `default_archetype` differs from the `template` of the single accepted, non-superseded ADR with `decides: template`, when two such ADRs are live, or when the named template is not a known archetype. A repository with no template ADR MUST produce no `ADR012` finding, so upgrades never fail `--deny-warnings`; `adrkeep audit --json` instead lists `template_decision: null` under `data.summary`.

#### Scenario: Config edited without a decision
- **WHEN** `.adr.toml` is changed to `default_archetype = "madr-3"` while the live template ADR names `default`
- **THEN** `adrkeep audit --format json` reports `ADR012` and exits `1`

#### Scenario: Legacy repository without a template ADR stays green
- **WHEN** `adrkeep audit --deny-warnings` runs on a pyadr-migrated repository with no `decides: template` record
- **THEN** it exits `0`, reports no `ADR012`, and `--json` shows `template_decision: null`

#### Scenario: First template ADR turns enforcement on
- **WHEN** the same repository accepts its first `template-decision` ADR and `.adr.toml` is then hand-edited to another template
- **THEN** `adrkeep audit` reports `ADR012` and exits `1`

### Requirement: Empty required sections (ADR013)
`adrkeep audit` MUST report `ADR013` as an error for an accepted record whose required section holds no text outside comments and code fences, honoring `enforce_strict_after_id` grandfathering.

#### Scenario: Empty Decision section fails
- **WHEN** accepted `0007` has a `## Decision` heading followed directly by `## Consequences`
- **THEN** `adrkeep audit` reports `ADR013` for `0007` and exits `1`

### Requirement: Records follow the template in force
`adrkeep audit` SHALL validate each record against the template named by the template ADR with the highest ID below the record's ID, counting superseded template ADRs as history, and MUST report `ADR004` when its sections do not match. Records below every template ADR keep their own `archetype` (v2) or `legacy-madr2` (v1). IDs are assigned at `accept`, so a template ADR's effective boundary is its acceptance time; a draft accepted after a switch is validated against the new template.

#### Scenario: Record written before a template switch keeps its template
- **WHEN** `0003` uses `default` and template ADR `0005` switches to `madr-4`
- **THEN** `adrkeep audit --deny-warnings` exits `0` and `0006` written as `default` reports `ADR004`

#### Scenario: Draft accepted after a switch uses the new template
- **WHEN** a `default` draft is proposed before template ADR `0005` (`madr-4`) is accepted, then accepted as `0006`
- **THEN** `adrkeep audit` reports `ADR004` for `0006` with a hint to redraft under `madr-4`

#### Scenario: Record before the first template ADR
- **WHEN** `0002` predates the first template ADR `0010` and declares `archetype: security-waiver`
- **THEN** `adrkeep audit` validates `0002` against `security-waiver`, not the template named by `0010`
