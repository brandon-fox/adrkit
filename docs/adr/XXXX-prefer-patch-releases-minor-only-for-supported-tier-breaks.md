---
status: proposed
date: 2026-12-12
archetype: default
owners:
  - "@brandon-fox"
tags:
  - "release"
  - "versioning"
affects:
  - "release-please-config.json"
  - "AGENTS.md"
  - "CONTRIBUTING.md"
---

# Prefer patch releases; minor only for supported-tier breaks

## Context

release-please derives the next version from Conventional Commit types. Its default treats every `feat:` as a minor bump, so a pre-1.0 project that tags each new capability as `feat:` releases a new minor every few days. Minors then stop carrying meaning, and corporate adopters pinning `adrkeep==0.x` cannot tell a safe update from a risky one. Brandon prefers patches. ADR-0008 already defines which surface semver covers (the supported tier); this ADR defines which changes move which number while on 0.x.

## Decision

Version numbers describe risk to the supported tier (ADR-0008), not the amount of new work.

| Bump | Criteria (any one) | Commit signal |
| --- | --- | --- |
| Major (1.0.0) | Reserved. Cut deliberately when the supported tier is declared stable. Never automatic. | `Release-As: 1.0.0` footer |
| Minor (0.N.0) | A breaking change to the supported tier: a removed or renamed command or flag, changed exit codes 0/1/2, a changed or removed `--json` envelope field or type, a breaking schema major bump, a changed ADR file or config format that needs user action, or dropping a supported platform. A maintainer may also cut a minor on purpose to mark a milestone. | `type!:` or a `BREAKING CHANGE:` footer, or `Release-As: 0.N.0` |
| Patch (0.N.P) | Everything else that releases: bug fixes; new commands, flags or additive `--json` fields (additive schema minor); deprecations that still work; experimental or deferred-tier changes of any kind. `docs`, `ci`, `test`, `chore`, `refactor` and `build` commits never release on their own; they ship in the next patch. | `feat:`, `fix:`, `perf:`, `revert:` |

Commit-type rules for contributors and agents:

* Use `feat:` for user-visible new behavior. It releases as a patch.
* Use `!` or `BREAKING CHANGE:` only when the table's minor criteria are met. Breaking changes to experimental or deferred tiers are not breaking for versioning, so they use plain `feat:` or `fix:`.
* `docs:`, `ci:`, `test:`, `chore:`, `refactor:` and `build:` do not trigger a release on their own.

release-please is configured to match: `bump-minor-pre-major: true` (breaking changes bump minor, not major) and `bump-patch-for-minor-pre-major: true` (`feat:` bumps patch). Both only apply below 1.0.0. After 1.0.0 this ADR must be revisited, since standard semver (feat = minor) would then apply.

This follows the stability rule in issue #98: the user-facing support page will cite this table.

## Consequences

* Good: a minor is a rare, meaningful signal; pinning `~=0.N.0` (for example `~=0.1.0`) is safe for the supported tier.
* Good: criteria are testable by inspection of the diff against the supported-tier list, and enforced by commit type.
* Trade-off: additive features share a version bump with fixes, so the changelog heading (Features vs Bug Fixes) carries the distinction instead of the number.
* Trade-off: this departs from strict semver, where new functionality is a minor. Acceptable while 0.x declares no stability beyond what is stated here.
* Kill criterion: if a patch release breaks a supported-tier user, or minors are cut more than once a month for non-breaking work, revisit.
