# Lifecycle Graph Specification

## ADDED Requirements

### Requirement: Axiomatic init
`adrkeep init` in Format v2 MUST create exactly two accepted records, `0000` recording the decision to use ADRs and `0001` recording the chosen template with frontmatter `decides: template` and `template: <name>`, both free of placeholders and both passing `adrkeep audit --deny-warnings` for every built-in template.

#### Scenario: Fresh init lays down both axioms
- **WHEN** `adrkeep init --template madr-4 --json` runs in an empty directory
- **THEN** `0000-record-architecture-decisions.md` and `0001-use-madr-4-as-the-adr-template.md` exist with `status: accepted`, `0001` has `template: madr-4`, and `adrkeep audit --deny-warnings` exits `0`

#### Scenario: Init on an existing log never renumbers
- **WHEN** `adrkeep init` runs in a repository that already has records but no template ADR
- **THEN** no `0001` is written and the output names `propose --type template-decision` as the remedy

#### Scenario: pyadr persona stays byte-compatible
- **WHEN** `pyadr init` runs in an empty directory
- **THEN** the written files equal the pyadr 0.19 `init` output

### Requirement: Template changes are decisions
`adrkeep propose --type template-decision --template <name>` SHALL draft an ADR with `decides: template`, and `adrkeep accept` on it MUST supersede the previous live template ADR and set `default_archetype` in `.adr.toml` in one atomic write, leaving the repository unchanged if any step fails.

#### Scenario: Switching template via a new ADR
- **WHEN** a `template-decision` ADR naming `madr-4-minimal` is accepted in a repository whose live template ADR is `0001`
- **THEN** `0001` has `status: superseded` with `superseded_by` the new record and `.adr.toml` has `default_archetype = "madr-4-minimal"`
