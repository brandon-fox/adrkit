## Context
Existing repos (pyadr, 400-record MADR 2.1.2) have no template ADR; they must not break on upgrade.

## Decisions
- Single source: the template ADR is the authority, `default_archetype` is its cache, so there is one owner per fact and a mismatch is a hard error.
- "Latest" = the one non-superseded accepted template ADR, not the highest ID, so the check needs no git history.
- No template ADR is a warning (remedy: `propose --type template-decision`), upgraded to an error once the repo sets `enforce_strict_after_id`.
- Rejected: a new `template` config key (second owner of the fact); regex-only placeholder detection of `{...}` (false positives in prose, so tokens come from the archetype's own unfilled text).
- Risk: archetype names become an ADR contract, so renaming a built-in is a breaking change.
