# Release Readiness Gates Specification

## Purpose

Defines `adrkeep release gates|status`: read-only Go/No-Go gates `REL001`–`REL010` that run alongside release-please, plus a SemVer bump recommendation from Conventional Commits (`ADR-0007`). Output conforms to `schemas/release-report.schema.json` inside the CLI envelope.

release-please (`release.yml`) owns the release PR, version bumps, `CHANGELOG.md`, tags, the GitHub Release, and PyPI publishing. `adrkeep release` owns readiness verification, the bump recommendation, and tag integrity checks.

## Requirements

### Requirement: Read-only release commands

`adrkeep release` MUST NOT modify any file, create commits, or create tags. `release gates --mode <ci|pre-cut|verify-cut|tag>` (with `--target`, `--verify-tag`, `--allow-empty`, `--allow-dirty`, `--allow-branch`, `--no-git`, `--require-conventional`, `--format text|json|github`) and `release status [--since-tag] [--require-conventional] [--no-git]` SHALL evaluate gates only.

#### Scenario: Pre-cut gates never touch the working tree
- **WHEN** `adrkeep release gates --mode pre-cut` runs and a gate fails
- **THEN** the working tree, commits, and tags are unchanged

### Requirement: Release report envelope and exit codes

In every format both commands MUST exit `0` when every gate passes, `1` when any gate fails, and `2` on usage errors. JSON output MUST be `CliEnvelope<ReleaseReport>` with `command: "release"`; on failure `ok` SHALL be `false` and `diagnostics[]` SHALL hold one entry per failed gate with `code` equal to the gate id.

#### Scenario: Failed gate is reported as a diagnostic
- **WHEN** `Cargo.toml` and `pyproject.toml` versions differ and `adrkeep release gates --mode ci --format json` runs
- **THEN** it exits `1` with `ok = false` and a diagnostic whose `code` is `REL001`

### Requirement: Gate modes

`ci` MUST run structural gates only. `pre-cut` SHALL also require a releasable delta (`REL003`) and, with `--target`, SemVer monotonicity and bump alignment (`REL004`). `verify-cut` SHALL assert the merged release PR left manifests monotonic across tags. `tag` MUST require `--verify-tag` and check tag, manifest, and HEAD integrity (`REL010`).

#### Scenario: Tag mode requires a tag to verify
- **WHEN** `adrkeep release gates --mode tag` runs without `--verify-tag`
- **THEN** it exits `1` and `REL010` fails asking for `--verify-tag vX.Y.Z`

### Requirement: Manifest and release-please gates (REL001, REL002)

`REL001` MUST fail when `Cargo.toml`, `Cargo.lock`, and `pyproject.toml` versions differ (PEP 440 aligned), are invalid, or lack a PEP 440 form (prereleases `alpha`/`beta`/`rc`/`pre`/`preview`/`dev` with optional number). `REL002` MUST fail when release-please config or manifest is missing, invalid, tracks another version, or `extra-files` omit `Cargo.toml`, `pyproject.toml`, or `Cargo.lock`.

#### Scenario: Release-please drift fails REL002
- **WHEN** `release-please-config.json` `extra-files` omits `Cargo.lock`
- **THEN** `REL002` fails

### Requirement: Change delta and SemVer gates (REL003, REL004)

`REL003` (`pre-cut`) MUST fail when no `feat`/`fix`/`perf`/`revert`/breaking commit exists since the latest `v*` tag without `--allow-empty`. `REL004` MUST fail when the target is not above current and latest tag, lacks a PEP 440 form, or is below the required bump; in `verify-cut`/`tag`, when the manifest version is not above other tags or the bump from the previous tag is too small. Unreadable history fails both.

#### Scenario: Under-bumped target is blocked
- **WHEN** a `feat!` commit exists since the latest tag and `--mode pre-cut --target patch` runs on `0.x`
- **THEN** `REL004` fails because the commits require a minor bump

### Requirement: Governance and portability gates (REL005–REL007)

`REL005` MUST fail when `audit --pre-merge` reports errors. `REL006` MUST fail when `docs/adr/index.md` differs from live records. `REL007` MUST fail when `unsafe_code` is not forbidden, Python `dependencies` are non-empty, maturin bindings are not `bin`, or `Cargo.lock` contains `libgit2-sys` or `openssl-sys`.

#### Scenario: Python runtime dependency fails REL007
- **WHEN** `pyproject.toml` declares a non-empty `dependencies` list
- **THEN** `REL007` fails

### Requirement: Commit and worktree hygiene gates (REL008, REL009)

`REL008` (`--require-conventional`) MUST fail when a non-merge commit since the latest tag (or `--since-tag`) is not a Conventional Commit, or history is unreadable. `REL009` MUST fail on a dirty worktree unless `--allow-dirty`, or in non-`ci` modes when the branch is neither the base branch nor `release/*` (detached `HEAD` allowed in `tag`) unless `--allow-branch`.

#### Scenario: Preview from a feature branch with local edits
- **WHEN** `--mode pre-cut --allow-dirty --allow-branch` runs on a dirty `feat/x` branch
- **THEN** `REL009` passes

#### Scenario: Non-conventional commit is rejected
- **WHEN** `adrkeep release status --require-conventional` runs after a commit titled `update stuff`
- **THEN** `REL008` fails

### Requirement: Tag integrity gate (REL010)

In `tag` mode, or `verify-cut` with `--verify-tag`, `REL010` MUST fail when the tag is not `vX.Y.Z`, differs from the manifest version, does not exist, does not point at HEAD, or is not reachable from `release/*` or the base branch (`origin/<base>`, else local `<base>`; neither present fails with a fetch hint). Verification under `--no-git` MUST fail. In `pre-cut`, an existing target tag MUST fail.

#### Scenario: Tag that does not match the manifest fails
- **WHEN** `--mode tag --verify-tag v0.2.0` runs while manifests declare `0.1.0`
- **THEN** `REL010` fails

### Requirement: Bump recommendation mirrors release-please

The recommended bump MUST follow release-please with `bump-minor-pre-major` and `bump-patch-for-minor-pre-major`: `feat` → patch while `0.x`, minor from 1.0; `fix`/`perf`/`revert` → patch; `!` or `BREAKING CHANGE:` → major (minor while `0.x`); others → none. `recommended_bump` SHALL be `none|patch|minor|major`, and `commit_summary` SHALL list commits analyzed since `latest_tag`.

#### Scenario: Breaking change pre-1.0 recommends minor
- **WHEN** `adrkeep release status` runs on `0.1.0` after a `feat!:` commit
- **THEN** `recommended_bump` is `minor`

#### Scenario: Feature pre-1.0 recommends patch
- **WHEN** `adrkeep release status` runs on `0.1.0` after a `feat:` commit
- **THEN** `recommended_bump` is `patch`
