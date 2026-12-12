# Spec 005: Changelog, Change Tooling, Release-Cut Gates, and Multi-Channel Release Engineering (M5)

**Milestone:** M5  
**Schemas:** [release-report.schema.json](../schemas/release-report.schema.json), [cli-envelope.schema.json](../schemas/cli-envelope.schema.json)  
**Companion ADR:** [0007-changelog-version-cut-gates-and-multi-channel-release-pipeline.md](../docs/adr/0007-changelog-version-cut-gates-and-multi-channel-release-pipeline.md)  
**BDD Suite:** `tests/features/m5_release_and_changelog.feature`

## 1. Purpose & Design Invariants

`adrkeep` ships across two synchronized distribution ecosystems (Rust static multi-call binaries + zero-dependency `maturin` Python wheels/sdist) plus `.pre-commit-hooks.yaml`. To eliminate version drift, empty/chore-only release cuts, manual changelog merge conflicts, and unverified deployments, M5 introduces offline-first release engineering primitives directly in `adrkeep-core` and `adrkeep-cli`:

1. `#![forbid(unsafe_code)]`, **zero** new external Cargo dependencies, **zero** Python runtime dependencies (`pyproject.toml` `dependencies = []`), and **zero** network calls during `adrkeep changelog` and `adrkeep release`.
2. Strict alignment with `schemas/cli-envelope.schema.json` and `schemas/release-report.schema.json` across every `--json` invocation.
3. Transactional, atomic writes (`atomic_write_str`) during `adrkeep release cut` so any pre-cut gate failure leaves manifests, `CHANGELOG.md`, `.changes/`, and git refs completely unmodified on disk.

---

## 2. `CHANGELOG.md` Contract (Keep a Changelog 1.1.0 + SemVer 2.0.0)

* Location: `<repo_root>/CHANGELOG.md`.
* Required top-level heading: `# Changelog`.
* Required mutable staging heading: `## [Unreleased]`.
* Released headings: `## [X.Y.Z] - YYYY-MM-DD` (exact SemVer 2.0.0 core + optional prerelease `-alpha.N` / `-beta.N` / `-rc.N` + valid Gregorian calendar date `YYYY-MM-DD`).
* Canonical `###` category headings in deterministic render order:
  1. `Added`
  2. `Changed`
  3. `Deprecated`
  4. `Removed`
  5. `Fixed`
  6. `Security`
* Optional ADR traceability suffix on bullets: `(ADR-NNNN)` referencing an accepted decision in `<records_dir>`.
* Footer comparison links:
  * `[Unreleased]: <repo_url>/compare/v<latest>...HEAD`
  * `[<version>]: <repo_url>/compare/v<prev>...v<version>` (or `<repo_url>/releases/tag/v<first>` for the initial release).

---

## 3. Conflict-Free Change Tooling (`.changes/*.md` + Conventional Commits)

### 3.1 Change Fragments (`.changes/<slug>.md`)

Pull requests author isolated change fragments in `<repo_root>/.changes/<slug>.md` to avoid concurrent merge conflicts on `CHANGELOG.md`. Files named `README.md` or starting with `.` inside `.changes/` are ignored.

Fragment schema:

```markdown
---
category: added # added | changed | deprecated | removed | fixed | security
bump: minor     # patch | minor | major
adrs:
  - "0004"      # optional 4-digit ADR numeric IDs
---

Short, user-facing description of the change.
```

Validation invariants:
* `category` MUST be one of the 6 canonical Keep a Changelog categories (case-insensitive normalized to lowercase).
* `bump` MUST be one of `patch`, `minor`, `major`.
* `adrs`, if present, MUST contain valid 4-digit ADR numeric IDs (`[0-9]{4}`).
* Markdown summary body MUST be non-empty and free of unfilled placeholders (`TBD`, `TODO`, `FIXME`, `YYYY-MM-DD` outside fenced code blocks).

### 3.2 Conventional Commit Classification

When analyzing git commits since the latest `v*` tag (via `GitClient::commit_messages_since`):
* **Breaking changes** (`type!:` or `type(scope)!:` or `BREAKING CHANGE:` / `BREAKING-CHANGE:` in commit footer):
  * Minimum required bump: `Minor` when current version is `0.y.z` (SemVer 2.0.0 Section 4 initial development), or `Major` when current version is `>= 1.0.0`.
* **Feature commits** (`feat`, `feat(scope)`): minimum bump `Minor`.
* **Releasable fix/security/deprecation/perf commits** (`fix`, `perf`, `security`, `deprecate`, `revert`): minimum bump `Patch`.
* **Non-releasable housekeeping commits** (`chore`, `ci`, `docs`, `test`, `style`, `build`, `refactor` without `!`): counted toward `total_commits`, NOT counted as `releasable_commits` (`recommended_bump = none`).

---

## 4. SemVer 2.0.0 + PEP 440 Cross-Ecosystem Version Synchronization

All workspace version files MUST remain synchronized to a single active version:

| Artifact | Location | Format |
| :--- | :--- | :--- |
| Rust workspace | `Cargo.toml` (`[workspace.package].version`) | SemVer 2.0.0 (`X.Y.Z` or `X.Y.Z-rc.N`) |
| Workspace crates | `Cargo.toml` (`[workspace.dependencies]`), `crates/*/Cargo.toml` | `version.workspace = true` + matching pinned `version` |
| Rust lockfile | `Cargo.lock` (`[[package]]` for `adrkeep-core`, `adrkeep-mcp`, `adrkeep-cli`) | SemVer 2.0.0 |
| Python wheel/sdist | `pyproject.toml` (`[project].version`) | PEP 440 mapped from SemVer (`-alpha.N`->`aN`, `-beta.N`->`bN`, `-rc.N`->`rcN`, stable identical) |

Target bump calculation (`0.y.z` vs `>= 1.0.0`):
* Stable `Patch`: `(x, y, z + 1)`
* Stable `Minor`: `(x, y + 1, 0)`
* Stable `Major`: `(x + 1, 0, 0)`
* Explicit version targets (`X.Y.Z` or `X.Y.Z-pre.N`) MUST be strictly greater than `current_version` and every prior `CHANGELOG.md` entry and `v*` git tag.
* Under `0.y.z`, breaking changes require at least `Minor` (`0.(y+1).0`); under `>= 1.0.0`, breaking changes require `Major` (`(x+1).0.0`).

---

## 5. Rigorous Release-Cut Gate Rules (`REL001`–`REL010`)

`adrkeep release gates` evaluates 10 deterministic checks across 4 modes (`ci`, `pre-cut`, `verify-cut`, `tag`):

| Gate ID | Name | Modes | Blocking Condition & Contract |
| :--- | :--- | :--- | :--- |
| **`REL001`** | Manifest SemVer & Parity | All | `Cargo.toml` workspace/crate pins, `Cargo.lock` workspace packages, and `pyproject.toml` parse as valid SemVer/PEP 440 and match identically. |
| **`REL002`** | Changelog & Fragment Integrity | All | `CHANGELOG.md` exists, has `## [Unreleased]`, uses only valid Keep a Changelog sections and calendar dates, contains zero unfilled placeholders (`TBD`, `TODO`, `FIXME`, `YYYY-MM-DD` outside fences), and every `.changes/*.md` fragment parses cleanly. |
| **`REL003`** | Releasable Change Delta | `pre-cut`, `verify-cut`, `tag` | **When to Cut Gate:** In `pre-cut`, blocks empty or chore-only cuts unless at least one `.changes/*.md` fragment, `[Unreleased]` item, or (`--from-commits`) releasable commit exists (overridable only via `--allow-empty`). In `verify-cut`/`tag`, requires a non-empty `## [<version>] - YYYY-MM-DD` section in `CHANGELOG.md` AND zero leftover `.changes/*.md` fragments. |
| **`REL004`** | SemVer Monotonicity & Bump Alignment | `pre-cut`, `verify-cut`, `tag` | Target/current version strictly exceeds all previous `CHANGELOG.md` versions and `v*` git tags, and the cut bump level is `>=` the highest required bump across `.changes/*.md` fragments and Conventional Commits since the last `v*` tag. |
| **`REL005`** | Strict ADR Governance Gate | All | Runs `adrkeep-core::audit::run_audit` (`AuditMode::PreMerge`): requires `0` errors, `0` non-grandfathered warnings, `0` proposed/`XXXX-*` ADRs (`ADR006`), and `0` expired decisions or waivers (`ADR008`). |
| **`REL006`** | ADR Index Freshness | All | `<records_dir>/index.md` exists and byte-equals `render_index_preview` (preserving Mermaid mode when present). |
| **`REL007`** | Supply-Chain & Portability Invariants | All | `pyproject.toml` has `dependencies = []` and `[tool.maturin] bindings = "bin"`, `Cargo.toml` has `unsafe_code = "forbid"`, and `Cargo.lock` contains zero banned C `-sys` crates (`libgit2-sys`, `openssl-sys`). |
| **`REL008`** | PR Change-Entry Gate | When `--require-entry --diff <base>` | If changed paths since `<base>` touch `crates/**`, `schemas/**`, `Cargo.toml`, `pyproject.toml`, or `.pre-commit-hooks.yaml`, requires a modified `CHANGELOG.md` or `.changes/*.md` fragment. |
| **`REL009`** | Git Worktree & Branch Hygiene | Unless `--no-git` | Requires clean worktree (unless `--allow-dirty`) and branch equal to `cfg.base_branch` or `release/*` (unless `--allow-branch` or detached tag `HEAD` in `tag` mode). |
| **`REL010`** | Git Tag Integrity & Non-Collision | `pre-cut`, `tag` | In `pre-cut`, ensures `v<target>` tag does not exist. In `tag` (`--verify-tag vX.Y.Z`), verifies `v` prefix, exact equality with manifest & `CHANGELOG.md` version, tag resolves to `HEAD` when present, and (when `origin/<base_branch>` ref exists) `HEAD` is reachable from `origin/<base_branch>` or a `release/*` branch. |

---

## 6. CLI Command Surfaces

### 6.1 `adrkeep changelog`
* `adrkeep changelog add --category <added|changed|deprecated|removed|fixed|security> --summary <text> [--bump patch|minor|major] [--adr NNNN]... [--slug <name>] [--json]`
  * Writes `.changes/<slug>.md` atomically and emits `ReleaseReport` (`action: "changelog_add"`).
* `adrkeep changelog status [--diff <base>] [--require-entry] [--since-tag <tag>] [--json]`
  * Reports current manifest version, pending `.changes/*.md` fragments, `[Unreleased]` entry counts, Conventional Commit analysis, recommended SemVer bump, and optional `REL008` PR change-entry status (`action: "changelog_status"`).
* `adrkeep changelog notes [--version <X.Y.Z>] [--json]`
  * Extracts release notes markdown for `<version>` (or current manifest version when omitted), suitable for `--notes-file` in GitHub Releases (`action: "changelog_notes"`).

### 6.2 `adrkeep release`
* `adrkeep release gates [--mode ci|pre-cut|verify-cut|tag] [--target <bump|X.Y.Z>] [--verify-tag <vX.Y.Z>] [--from-commits] [--allow-empty] [--allow-dirty] [--allow-branch] [--no-git] [--format text|json|github]`
  * Evaluates `REL001`–`REL010` according to mode (`action: "release_gates"`, exit code `0` when `ready == true`, exit code `1` when any gate fails).
* `adrkeep release cut <bump_or_version> [--date YYYY-MM-DD] [--from-commits] [--allow-empty] [--allow-dirty] [--allow-branch] [--no-git] [--dry-run] [--commit] [--tag] [--json]`
  * Evaluates `pre-cut` gates (`REL001`–`REL010`). If any gate fails, exits `1` without touching disk.
  * When gates pass: collects `.changes/*.md` fragments + `[Unreleased]` entries (plus releasable commits if `--from-commits`), promotes to `## [<target>] - <date>` in `CHANGELOG.md` with comparison links, synchronizes `Cargo.toml`, `Cargo.lock`, and `pyproject.toml`, removes consumed `.changes/*.md` fragments (unless `--dry-run`), and optionally creates release commit `chore(release): cut v<target>` (`--commit`) and annotated tag `v<target>` (`--tag`).

---

## 7. Multi-Channel Release & Deployment Pipeline (`.github/workflows/release.yml`)

Triggered on version tag push `v[0-9]+.[0-9]+.[0-9]+*` or manual `workflow_dispatch`:
1. **`release-gate`**: Full checkout (`fetch-depth: 0`), `cargo fmt`, `cargo clippy`, `cargo test --workspace`, `cargo-deny`, `adrkeep release gates --mode tag --verify-tag "$RELEASE_TAG"` (or `verify-cut`), and `adrkeep changelog notes` extraction.
2. **`build-binaries`**: Cross-platform static release binary matrix (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-pc-windows-msvc`), strict `< 5 MiB` footprint gate, binary smoke verification, `.tar.gz`/`.zip` + `.sha256` packaging.
3. **`build-wheels-and-sdist`**: `PyO3/maturin-action` wheel matrix across Linux `x86_64`, Linux `aarch64`, macOS `x86_64`, macOS `aarch64`, Windows `x86_64`, plus `maturin sdist`, verified on native runners via `tests/wheel_smoke.py`.
4. **`publish-github-release`**: Merges all binary archives, wheels, sdist, unified `SHA256SUMS.txt`, signs SLSA build provenance attestations (`actions/attest-build-provenance`), and creates the GitHub Release via `gh release create --verify-tag`.
5. **`deploy-pypi`**: Environment-gated (`pypi` environment + `vars.ENABLE_PYPI_PUBLISH == 'true'`) OIDC Trusted Publishing via `pypa/gh-action-pypi-publish` with PEP 740 attestations (`attestations: true`).
