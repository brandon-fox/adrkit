## Why

Teams adopting adrkeep want the ADR format they already use: MADR 2/3/4 (full or minimal) or pyadr's. Today only `default` and `legacy-madr2` ship, `legacy-madr2` is a simplified MADR 2 (real MADR 2.1.2 records fail ADR004 on every `## Consequences` check, see #79), MADR 3/4 are absent, and the template is chosen by `default_archetype` with no `init` flag. Brandon's ask, 2026-12-12: "MADR format and pyadr setup needs to be expanded; template used should be configurable."

## What Changes

- New built-in archetypes: `madr-2` (true MADR 2.1.2 full), `madr-3` (3.0.0), `madr-4` and `madr-4-minimal` (4.0.0). `legacy-madr2` stays as the pyadr template (byte-compatible with pyadr 0.19's `madr-template.md`).
- MADR bare variants are NOT shipped: their empty sections would fail the no-placeholder rules by design (see `template-decision-audit`).
- `default_archetype` in `.adr.toml` is the one configured template (no second key). `adrkeep init --template <name>` sets it; `adrkeep templates list --json` marks the active one.
- `migrate` of MADR 2.1.2 records targets `madr-2` (resolves #79).
- Unfilled MADR placeholders (`{short title`, `{Describe`) join each MADR archetype's `forbid_placeholders`.

## Impact

- Affected spec: `templates-and-audit`. Affected schema: `schemas/templates-list.schema.json` (active marker) VERIFY name.
- Depends on nothing; `axiomatic-init` and `template-decision-audit` build on it.
- Deferred-tier note (ADR-0008): extra archetypes were deferred; this change re-admits only the four MADR ones. An ADR amending ADR-0008 is required (see tasks).
