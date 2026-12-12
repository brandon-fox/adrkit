## Why

"Lean, no-sorry" means the audit, not reviewer attention, proves the log is closed: no unproven gap (placeholder or empty section), and no template drift from what an accepted ADR says. Verified gaps today (see #119): hand-editing `default_archetype` is invisible, MADR 3/4 `{...}` placeholders are not in the forbidden list, and an accepted ADR can have an empty `## Decision`.

## What Changes

- `ADR012` (error): `default_archetype` must equal the `template` of the single live (accepted, not superseded) ADR with `decides: template`. Two live template ADRs, or a template ADR naming an unknown archetype, also fail. No template ADR at all produces no finding (opt-in), so upgrades stay green.
- `ADR013` (error): an accepted record has a required section that is empty (heading with no text), the "sorry" check. `ADR005` still catches `TBD`/`TODO`/unfilled tokens in accepted records.
- Records are validated against the template in force at their ID (highest-ID template ADR below it, superseded ones included; earlier records keep their own archetype); `0000`/`0001` axioms are checked against the template ADR itself.
- Grandfathering via `enforce_strict_after_id` applies to ADR013 and ADR005 but never to ADR012.

## Impact

- Affected spec: `templates-and-audit`. Needs `capabilities --json` rule list and SARIF/JSON schema enums updated for `ADR012`/`ADR013`.
- Does NOT detect edits to accepted bodies (including 0000/0001) or the `.adr.toml` edit bypass without a template ADR; that is #119 (git-based immutability) and the axioms inherit it when it lands.
