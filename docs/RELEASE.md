# Release Engineering & Cut Runbook (`adrkeep`)

This document defines **when** `adrkeep` is permitted to cut a release, **how** changes are authored without changelog conflicts, and **how** version cuts are verified and deployed across GitHub Releases, static binaries, PyPI (`maturin` wheels + sdist), and `pre-commit`.

Companion specifications:
* [Spec 005: Changelog, Change Tooling & Release Engineering](../specs/005-changelog-and-release-engineering.md)
* [ADR-0007: Changelog, Version-Cut Gates, and Multi-Channel Release Pipeline](./adr/0007-changelog-version-cut-gates-and-multi-channel-release-pipeline.md)

---

## 1. When to Cut a Release (Rigorous Go / No-Go Criteria)

### Quantitative Cut Triggers (Patch vs Minor vs Major)

| Target Bump | Required Trigger Condition | Examples |
| :--- | :--- | :--- |
| **Patch (`0.1.Z`)** | At least one pending `.changes/*.md` fragment, `[Unreleased]` entry, or releasable commit (`fix`, `perf`, `security`, `deprecate`) with **no** breaking changes or new public CLI/MCP surface. | Parser edge-case fix, audit rule bugfix, CVE dependency bump, security hardening. |
| **Minor (`0.Y.0`)** | Backward-compatible new CLI subcommand, MCP tool/resource/prompt, audit rule, archetype, output format, or — while `0.y.z` (SemVer initial development) — a breaking contract change. | Adding `adrkeep changelog` / `adrkeep release`, adding `ADR012`, new `--format` option. |
| **Major (`X.0.0`)** | Once `>= 1.0.0`, any incompatible change to `schemas/*.schema.json`, CLI exit codes/flags, MCP schemas, or drop-in `pyadr`/`git-adr` behavior. | Removing deprecated flag or bumping `cli-envelope` `schema_version` to `"2.0"`. |

### Hard No-Go Freeze Conditions (Release Cut Blocked Automatically)

`adrkeep release gates` / `adrkeep release cut` **blocks** cutting a release if **any** of `REL001`–`REL010` fails:

1. **`REL001` — Manifest Parity Drift:** `Cargo.toml`, `Cargo.lock`, and `pyproject.toml` disagree on version or contain invalid SemVer / PEP 440 strings.
2. **`REL002` — Broken Changelog or Fragment:** `CHANGELOG.md` lacks `## [Unreleased]`, has invalid category headings or calendar dates, contains placeholders (`TBD`, `TODO`, `FIXME`, `YYYY-MM-DD` outside fences), or `.changes/*.md` fails frontmatter validation.
3. **`REL003` — Empty or Chore-Only Cut:** Zero pending `.changes/*.md` fragments, zero `[Unreleased]` items, and (with `--from-commits`) zero releasable commits exist since the latest `v*` tag (preventing empty chore/docs-only tags unless explicitly overridden with `--allow-empty`). In `verify-cut`/`tag` mode, `CHANGELOG.md` lacks the cut version heading or uncollected `.changes/*.md` fragments remain.
4. **`REL004` — SemVer Regression or Under-Bumped Breaking Change:** Target version is `<=` an existing `CHANGELOG.md` entry or `v*` tag, or the bump is smaller than required by `.changes/*.md` fragments / commits (e.g., attempting a `patch` cut when a `minor` or breaking change is queued).
5. **`REL005` — Active ADR Governance Violation:** Any `ADR001`–`ADR011` error, non-grandfathered warning, unaccepted `proposed` / `XXXX-*` draft (`ADR006`), or expired waiver (`ADR008`) exists.
6. **`REL006` — Stale ADR Index:** `docs/adr/index.md` does not match `adr index`.
7. **`REL007` — Supply-Chain & Zero-Dep Violation:** `pyproject.toml` `dependencies` is non-empty, `[tool.maturin] bindings` is not `"bin"`, `Cargo.toml` removes `unsafe_code = "forbid"`, or `Cargo.lock` contains `libgit2-sys` / `openssl-sys`.
8. **`REL008` — Unrecorded Code Change in PR:** A pull request modified `crates/`, `schemas/`, `Cargo.toml`, `pyproject.toml`, or `.pre-commit-hooks.yaml` without adding a `.changes/<slug>.md` fragment or updating `CHANGELOG.md`.
9. **`REL009` — Dirty Tree or Invalid Branch:** Working tree has uncommitted modifications (unless `--allow-dirty`) or branch is neither `main` nor `release/*` (unless `--allow-branch`).
10. **`REL010` — Tag Collision or Branch Divergence:** Tag `v<target>` already exists in `pre-cut`, or during `tag` verification the pushed tag does not equal manifest + `CHANGELOG.md` versions, does not point to `HEAD`, or `HEAD` is not reachable from `origin/main` / `release/*`.

---

## 2. Day-to-Day Authoring Workflow

1. Implement code/docs changes following **SDD -> BDD -> TDD** (`AGENTS.md`).
2. Record the user-visible change as a conflict-free fragment:
   ```bash
   adrkeep changelog add \
     --category added \
     --bump minor \
     --adr 0007 \
     --summary "Describe the user-facing change."
   ```
3. Verify PR readiness locally before pushing:
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   adr audit --pre-merge --deny-warnings --format json
   adrkeep changelog status --require-entry --diff origin/main
   ```

---

## 3. Step-by-Step Release Cut Procedure

### Step 3.1: Verify Pre-Cut Gates

```bash
git checkout main && git pull --ff-only
adrkeep changelog status
adrkeep release gates --mode pre-cut --target minor
```

### Step 3.2: Preview the Cut (`--dry-run`)

```bash
adrkeep release cut minor --dry-run
```

Inspect the planned version bump, `CHANGELOG.md` promotion, manifest updates, and removed `.changes/*.md` files.

### Step 3.3: Execute the Atomic Cut, Commit, and Annotated Tag

```bash
adrkeep release cut minor --commit --tag
```

This single atomic transaction:
1. Validates all `REL001`–`REL010` pre-cut gates.
2. Promotes pending `.changes/*.md` fragments and `## [Unreleased]` items into `## [<version>] - <date>` in `CHANGELOG.md` and updates comparison links.
3. Updates `Cargo.toml`, `Cargo.lock`, and `pyproject.toml` (PEP 440 aligned) in sync.
4. Removes consumed `.changes/*.md` fragments.
5. Re-verifies post-cut gates (`REL001`–`REL009`).
6. Stages modified/removed files, commits `chore(release): cut v<version>`, and creates annotated tag `v<version>`.

### Step 3.4: Push Commit & Tag to Trigger Automated Release Pipeline

```bash
git push origin main --follow-tags
# Or push commit + explicit tag:
git push origin main
git push origin "v0.2.0"
```

---

## 4. Multi-Channel Automated Deployment Architecture

```mermaid
flowchart TD
    tag["Push tag vX.Y.Z (or workflow_dispatch dry_run)"] --> gate["Job 1: release-gate (fmt, clippy, test, cargo-deny, adrkeep release gates --mode tag)"]
    gate --> bins["Job 2: build-binaries (Linux musl x64/arm64, macOS x64/arm64, Windows x64, under 5 MB check)"]
    gate --> wheels["Job 3: build-wheels-and-sdist (maturin wheels across 5 targets + wheel_smoke.py + sdist)"]
    bins --> ghr["Job 4: publish-github-release (SHA256SUMS.txt + SLSA attestations + gh release create)"]
    wheels --> ghr
    ghr --> pypi["Job 5: deploy-pypi (environment: pypi, OIDC Trusted Publishing + PEP 740 attestations)"]
    tag --> precommit["Channel: pre-commit hooks consume git tag vX.Y.Z directly"]
```

### Distribution Channels Covered

1. **GitHub Releases (`publish-github-release`):**
   * Static stripped archives (`adrkeep-vX.Y.Z-<target>.tar.gz` / `.zip`) bundling `adr`, `pyadr`, and `git-adr` binaries plus `.sha256` files.
   * Zero-dependency Python wheels (`py3-none-<platform>.whl`) and source distribution (`adrkeep-<pep440>.tar.gz`).
   * Unified `SHA256SUMS.txt` and SLSA v1 build provenance attestations (`actions/attest-build-provenance`).
   * Release notes extracted directly from `CHANGELOG.md` via `adrkeep changelog notes --version X.Y.Z`.
2. **PyPI (`deploy-pypi`, gated by `pypi` environment + `vars.ENABLE_PYPI_PUBLISH == 'true'`):**
   * Uses OIDC Trusted Publishing (`id-token: write`, no long-lived PyPI API tokens stored in secrets) with PEP 740 attestations enabled.
3. **`pre-commit` (`pre-commit-hooks.yaml`):**
   * Consumes `rev: vX.Y.Z` directly from GitHub tags (`adr-audit`, `adr-pre-merge`, `pyadr-check-adr-repo`, `adr-release-gates`).

---

## 5. One-Time GitHub Repository Setup for Deployment

1. **Create GitHub Environment `pypi`:**
   * Repository **Settings -> Environments -> New environment**: name it `pypi`, and configure required reviewers if manual sign-off before PyPI upload is desired.
2. **Register PyPI Trusted Publisher:**
   * On PyPI (**Publishing -> Add a new pending publisher**): owner `brandon-fox`, repository `adrkeep`, workflow `.github/workflows/release.yml`, environment `pypi`.
3. **Enable PyPI Publishing Variable:**
   * Repository **Settings -> Secrets and variables -> Actions -> Variables**: set `ENABLE_PYPI_PUBLISH` to `true` once Trusted Publishing is configured.
4. **Protect Release Tags:**
   * Configure a tag ruleset for `v*` preventing deletion and force-pushes by non-maintainers.

---

## 6. Post-Release Verification, Rollback & Hotfix Playbook

### Post-Release Verification

```bash
# Verify GitHub Release assets and SLSA provenance attestations
gh release view "v0.1.0" -R brandon-fox/adrkeep
gh attestation verify SHA256SUMS.txt --repo brandon-fox/adrkeep

# Verify zero-dep Python execution via uvx / pip
uvx --from "adrkeep==0.1.0" adr capabilities --json
```

### Rollback / Bad Release Handling

* **Before tag push:** Reset the local release commit and tag (`git tag -d vX.Y.Z && git reset --hard HEAD~1`).
* **After GitHub Release, before PyPI publish:** Reject/cancel the `pypi` environment approval, delete the broken pre-release or mark it pre-release with a warning, and cut a forward patch `vX.Y.(Z+1)`.
* **After PyPI publish:** **Never** delete or re-upload an already-published version on PyPI (immutable filenames). **Yank** the broken release on PyPI with a reason note, restore the prior known-good version recommendation, and immediately cut a forward patch release `vX.Y.(Z+1)` fixing the regression.
