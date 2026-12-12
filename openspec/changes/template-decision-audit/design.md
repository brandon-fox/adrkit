## Context
Existing repos (pyadr, 400-record MADR 2.1.2) have no template ADR; they must not break on upgrade.

## Decisions
- Single source: the template ADR is the authority, `default_archetype` is its cache, so there is one owner per fact and a mismatch is a hard error.
- "Latest" = the one non-superseded accepted template ADR, not the highest ID, so the check needs no git history.
- No template ADR means no ADR012 finding at all (silent opt-in), so upgrades never break `--deny-warnings`; enforcement starts when the first template ADR is accepted. No watermark interaction: ADR012 is never grandfathered.
- History: lookup uses all template ADRs including superseded ones, keyed by ID (assigned at accept), so out-of-order drafts cannot rewrite history.
- Rejected: a new `template` config key (second owner of the fact); regex-only placeholder detection of `{...}` (false positives in prose, so tokens come from the archetype's own unfilled text).
- Risk: archetype names become an ADR contract, so renaming a built-in is a breaking change.
