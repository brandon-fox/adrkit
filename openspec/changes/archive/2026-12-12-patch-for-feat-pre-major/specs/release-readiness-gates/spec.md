## MODIFIED Requirements

### Requirement: Bump recommendation mirrors release-please

The recommended bump MUST follow release-please with `bump-minor-pre-major` and `bump-patch-for-minor-pre-major`: `feat` → patch while `0.x`, minor from 1.0; `fix`/`perf`/`revert` → patch; `!` or `BREAKING CHANGE:` → major (minor while `0.x`); others → none. `recommended_bump` SHALL be `none|patch|minor|major`, and `commit_summary` SHALL list commits analyzed since `latest_tag`.

#### Scenario: Breaking change pre-1.0 recommends minor
- **WHEN** `adrkeep release status` runs on `0.1.0` after a `feat!:` commit
- **THEN** `recommended_bump` is `minor`

#### Scenario: Feature pre-1.0 recommends patch
- **WHEN** `adrkeep release status` runs on `0.1.0` after a `feat:` commit
- **THEN** `recommended_bump` is `patch`
