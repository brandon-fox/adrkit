# Templates and Audit Engine Specification

## ADDED Requirements

### Requirement: Template decision consistency (ADR012)
`adrkeep audit` MUST report `ADR012` as an error when `default_archetype` differs from the `template` of the single accepted, non-superseded ADR with `decides: template`, when two such ADRs are live, or when the named template is not a known archetype, and as a warning when no template ADR exists.

#### Scenario: Config edited without a decision
- **WHEN** `.adr.toml` is changed to `default_archetype = "madr-3"` while the live template ADR names `default`
- **THEN** `adrkeep audit --format json` reports `ADR012` and exits `1`

#### Scenario: Legacy repository without a template ADR
- **WHEN** `adrkeep audit --deny-warnings` runs on a pyadr-migrated repository with no `decides: template` record
- **THEN** it reports `ADR012` as a warning whose hint names `propose --type template-decision`

### Requirement: Empty required sections (ADR013)
`adrkeep audit` MUST report `ADR013` as an error for an accepted record whose required section holds no text outside comments and code fences, honoring `enforce_strict_after_id` grandfathering.

#### Scenario: Empty Decision section fails
- **WHEN** accepted `0007` has a `## Decision` heading followed directly by `## Consequences`
- **THEN** `adrkeep audit` reports `ADR013` for `0007` and exits `1`

### Requirement: Records follow the template in force
`adrkeep audit` SHALL validate each record against the template named by the latest live template ADR with a lower ID, and MUST report `ADR004` when its sections do not match.

#### Scenario: Record written before a template switch keeps its template
- **WHEN** `0003` uses `default` and template ADR `0005` switches to `madr-4`
- **THEN** `adrkeep audit --deny-warnings` exits `0` and `0006` written as `default` reports `ADR004`
