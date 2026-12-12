## Why

The versioning ADR (patch-first, PR #125) makes release-please bump patch for `feat:` while below 1.0 (`bump-patch-for-minor-pre-major`). The release gates still recommend a minor for `feat`, so `REL004` would fail every feature release cut as a patch and block publishing.

## What Changes

- Below 1.0, `feat` recommends a patch bump; at 1.0 and above it still recommends minor.
- Breaking changes are unchanged: minor while `0.x`, major after.

## Impact

- Affected spec: `release-readiness-gates`.
- Core only (`classify_commit`); no schema or CLI change.
