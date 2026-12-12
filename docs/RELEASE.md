# Release Runbook

Releases are produced by **release-please**; `adrkeep release` provides read-only readiness gates around it. See the [release-readiness-gates spec](https://github.com/brandon-fox/adrkeep/blob/main/openspec/specs/release-readiness-gates/spec.md) and [ADR-0007](./adr/0007-read-only-release-readiness-gates-alongside-release-please.md).

## Flow

1. Merge PRs to `main` using Conventional Commit titles (`feat:`, `fix:`, `perf:`, `docs:`, `feat!:` ...).
2. release-please maintains a **Release PR** that bumps `Cargo.toml`, `pyproject.toml`, `Cargo.lock`, `.release-please-manifest.json`, and `CHANGELOG.md`.
3. CI runs `adrkeep release gates --mode ci` on that PR like any other. Optionally preview locally:
   ```bash
   adrkeep release status                         # recommended bump from commits since the latest tag
   adrkeep release gates --mode pre-cut --target minor
   ```
4. Merging the Release PR creates the tag and GitHub Release; the `Release` workflow builds wheels/sdist and publishes to PyPI via Trusted Publishing.
5. The tag-triggered `Release verification` workflow re-runs the gates with `--mode tag --verify-tag "$TAG"`, builds checksummed binaries (< 5 MiB each), attests provenance, and attaches them to the release.

## Gates

`REL001`–`REL010` are defined in the [release-readiness-gates spec](https://github.com/brandon-fox/adrkeep/blob/main/openspec/specs/release-readiness-gates/spec.md). Use `--format github` for annotations or `--json` for the `release-report` envelope.

## Troubleshooting

* **REL001/REL002** – manifests drifted; fix `release-please-config.json` `extra-files` or `.release-please-manifest.json`.
* **REL005/REL006** – accept/reject proposed ADRs and run `adrkeep index`.
* **REL009** – run from a clean `main` or `release/*` checkout, or pass `--allow-dirty` / `--allow-branch` when previewing.
* **REL010** – wait for release-please to tag, then verify against the tag commit.
