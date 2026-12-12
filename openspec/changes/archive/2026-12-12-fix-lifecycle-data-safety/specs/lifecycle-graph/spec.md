## MODIFIED Requirements

### Requirement: Proposed draft promotion and rejection

`adrkeep accept` and `adrkeep reject` SHALL promote a `proposed` ADR to `accepted` or `rejected` with the next 4-digit `NNNN-<slug>.md`, removing the prior `XXXX-*` file, auto-resolving a sole proposed draft when target is omitted, or failing with `NO_PROPOSED_ADR`/`AMBIGUOUS_PROPOSED_ADR`. A target of `XXXX` (any case) SHALL name the sole `XXXX-*` draft under the same rules.

#### Scenario: Omitted target fails deterministically when multiple drafts exist
- **WHEN** `adrkeep accept --json` runs with two `XXXX-*.md` drafts present
- **THEN** the command exits `2` with diagnostic code `AMBIGUOUS_PROPOSED_ADR` and mutates no files

#### Scenario: XXXX names the lone draft
- **WHEN** `pyadr accept XXXX` runs with exactly one `XXXX-use-d.md` draft
- **THEN** it exits `0`, writes `0001-use-d.md` and removes `XXXX-use-d.md`

## ADDED Requirements

### Requirement: Filename sync never overwrites another file

`adrkeep sync` and `helper sync-filename` MUST fail with `ADR_ALREADY_EXISTS`, writing nothing, when a destination is occupied by a file that is not itself renamed in the same run.

#### Scenario: Targeted sync does not overwrite another ADR
- **WHEN** `XXXX-a.md` is titled `B`, `XXXX-b.md` is titled `A`, and `pyadr helper sync-filename docs/adr/XXXX-a.md` runs
- **THEN** it exits non-zero and both files keep their content
