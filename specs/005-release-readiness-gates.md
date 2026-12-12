# Spec 005: Release Readiness Gates (read-only, alongside release-please)

**Companion ADR:** [0007-read-only-release-readiness-gates-alongside-release-please.md](../docs/adr/0007-read-only-release-readiness-gates-alongside-release-please.md)
**Contract:** [`schemas/release-report.schema.json`](../schemas/release-report.schema.json)

## Ownership

| Concern | Owner |
|---|---|
| Release PR, version bumps, `CHANGELOG.md`, tags, GitHub Release, PyPI | release-please (`release.yml`) |
| Readiness verification, bump recommendation, tag integrity checks | `adrkeep release` (read-only) |

`adrkeep release` MUST NOT modify any file, create commits, or create tags.

## Commands

* `adrkeep release gates --mode <ci|pre-cut|verify-cut|tag> [--target <patch|minor|major|X.Y.Z>] [--verify-tag vX.Y.Z] [--allow-empty] [--allow-dirty] [--allow-branch] [--no-git] [--require-conventional] [--format text|json|github]`
* `adrkeep release status [--since-tag vX.Y.Z] [--require-conventional] [--no-git]`

Both emit `CliEnvelope<ReleaseReport>` (`command: "release"`). Exit `0` when every gate passes, `1` when any gate fails, `2` on usage errors. On failure `ok=false` and `diagnostics[]` contains one entry per failed gate (`code` = gate id).

## Modes

* `ci` – structural gates only (every PR / push to main).
* `pre-cut` – additionally requires a releasable Conventional Commit delta (REL003) and, with `--target`, validates SemVer monotonicity and bump alignment (REL004).
* `verify-cut` – asserts the merged release PR left manifests monotonic across tags.
* `tag` – requires `--verify-tag` and checks tag/manifest/HEAD integrity (REL010).

## Gates

| ID | Gate | Fails when |
|---|---|---|
| REL001 | Manifest SemVer & Parity | `Cargo.toml`, `Cargo.lock`, and `pyproject.toml` versions differ (PEP 440 aligned), are invalid, or the version has no PEP 440 form (prereleases must be `alpha`/`beta`/`rc`/`pre`/`preview`/`dev` with an optional number) |
| REL002 | Release-Please Config Integrity | `release-please-config.json` / `.release-please-manifest.json` missing, invalid, tracking a different version, or `extra-files` omit `Cargo.toml`, `pyproject.toml`, or `Cargo.lock` |
| REL003 | Releasable Change Delta | (`pre-cut`) no `feat`/`fix`/`perf`/breaking commit since the latest `v*` tag and no `--allow-empty`, or commit history cannot be read |
| REL004 | SemVer Monotonicity & Bump Alignment | target ≤ current or ≤ latest tag, has no PEP 440 form, or is smaller than the bump required by Conventional Commits; in `verify-cut`/`tag`, manifest version not above other tags, or the bump from the previous release tag is smaller than its commits require; any commit-history read failure fails the gate |
| REL005 | Strict ADR Governance | `audit --pre-merge` reports errors (drafts, proposed ADRs, ...) |
| REL006 | ADR Index Freshness | `docs/adr/index.md` differs from live records |
| REL007 | Supply-Chain & Portability | `unsafe_code` not forbidden, non-empty Python `dependencies`, non-`bin` maturin bindings, or banned `libgit2-sys`/`openssl-sys` in `Cargo.lock` |
| REL008 | Conventional Commit Hygiene | (`--require-conventional`) a non-merge commit since the latest tag (or `--since-tag`) is not a Conventional Commit, or commit history cannot be read |
| REL009 | Git Worktree & Branch Hygiene | dirty worktree, or (non-`ci` modes) branch is not the base branch or `release/*` |
| REL010 | Git Tag Integrity | (`tag`/`verify-cut --verify-tag`) tag is not `vX.Y.Z`, differs from the manifest version, does not exist, does not point at HEAD, or is not reachable from a `release/*` branch or the base branch (`origin/<base>`, else local `<base>`; neither present fails with a fetch hint); verification under `--no-git` fails; (`pre-cut`) target tag already exists |

## Bump rules (mirror release-please, `bump-minor-pre-major`)

`feat` → minor; `fix`/`perf`/`revert` → patch; `!` or `BREAKING CHANGE:` → major (minor while `0.x`); everything else → none.

## Release report

See the schema. `recommended_bump` is `none|patch|minor|major`; `commit_summary` lists commits analyzed since `latest_tag`.
