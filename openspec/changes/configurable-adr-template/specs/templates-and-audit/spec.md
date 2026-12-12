# Templates and Audit Engine Specification

## ADDED Requirements

### Requirement: MADR and pyadr built-in archetypes
The binary MUST embed `madr-2` (MADR 2.1.2 full), `madr-3` (MADR 3.0.0), `madr-4` and `madr-4-minimal` (MADR 4.0.0) alongside `legacy-madr2` (pyadr 0.19 template), each with a `schema.yaml` whose `required_sections` match that MADR version's headings and whose `forbid_placeholders` include the version's unfilled `{...}` tokens.

#### Scenario: MADR 4 minimal renders and passes its own audit
- **WHEN** `adrkeep propose --type madr-4-minimal` is filled with real context, options, outcome and accepted
- **THEN** `adrkeep audit --deny-warnings` exits `0` and the record's `archetype` is `madr-4-minimal`

#### Scenario: Unfilled MADR 4 placeholder is rejected
- **WHEN** an accepted `madr-4` record still contains `{short title, representative of solved problem and found solution}`
- **THEN** `adrkeep audit` reports `ADR005` and exits `1`

### Requirement: Configurable project template
`default_archetype` in `.adr.toml` SHALL be the project's template, and `adrkeep init --template <name>` MUST set it, rejecting an unknown name with `UNKNOWN_TEMPLATE` (exit `2`) before writing any file.

#### Scenario: Init with a chosen template
- **WHEN** `adrkeep init --template madr-4-minimal --json` runs in an empty directory
- **THEN** `.adr.toml` contains `default_archetype = "madr-4-minimal"` and `adrkeep templates list --json` marks it `active: true`

#### Scenario: Unknown template fails before any write
- **WHEN** `adrkeep init --template nope` runs in an empty directory
- **THEN** it exits `2` with `UNKNOWN_TEMPLATE` and creates no files

### Requirement: MADR 2.1.2 migration target
`adrkeep migrate` MUST assign v1 records written in MADR 2.1.2 (`## Decision Outcome` with `### Positive Consequences`) the `madr-2` archetype so ADR004 does not fire on the migrated repository.

#### Scenario: Migrating MADR 2.1.2 records stays audit-clean
- **WHEN** `adrkeep migrate --all` runs on a repository of MADR 2.1.2 records that audited clean before
- **THEN** `adrkeep audit --deny-warnings` reports zero `ADR004` findings
