## Why

A repo's ADR log should bootstrap from two accepted axioms and nothing unproven: first, "we record decisions as ADRs"; second, "we use template X". Today `init` writes only 0000, and pyadr's `init` writes two (0000 plus `0001-use-markdown-architectural-decision-records`), so the adrkeep and pyadr starts differ and the template choice is nowhere on record. Brandon's ask: "first ADR is always to use ADRs, second is the template chosen; the template and changes to it are ADRs."

## What Changes

- `adrkeep init` (v2) writes two accepted records: `0000-record-architecture-decisions` (unchanged) and `0001-use-<template>-as-the-adr-template`, which carries `decides: template` and `template: <name>` frontmatter and is rendered with the chosen template so it passes its own audit.
- No placeholders in either record; text is real, not `TBD`.
- Re-running `init` on a repo that has records never retro-creates 0001 (no ID collisions); the audit hint points to the template-decision path instead.
- v1/pyadr persona: `init` output stays byte-identical to pyadr 0.19 (0000 + pyadr's 0001). The axiom rules apply to v2 only.
- New archetype `template-decision` and `propose --type template-decision --template <name>`; `accept` supersedes the previous live template ADR and updates `default_archetype` with ordered per-file atomic writes (config last); a crash is detected by audit and `accept` re-runs idempotently.

## Impact

- Affected spec: `lifecycle-graph`. Depends on `configurable-adr-template`; enforcement is in `template-decision-audit`.
- Decided (Brandon, 2026-12-12): axiom numbers 0000/0001 (pyadr parity, current init).
