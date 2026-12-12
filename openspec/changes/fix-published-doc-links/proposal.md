## Why

The v0.1.0 PyPI page 404s on every README link (for example
`https://pypi.org/project/adrkeep/docs/getting-started/index.md`). PyPI renders `README.md`
as the long description with no repository base, so the 27 relative links in the README
resolve under `pypi.org/project/adrkeep/`. `tests/wheel_smoke.py` run against the
published `adrkeep-0.1.0` wheel reproduces all 27. Nothing checked links before release.

## What Changes

- README links become absolute `https://github.com/brandon-fox/adrkeep/blob/main/...` URLs.
- `scripts/check_pypi_readme.py` fails on any relative link in `README.md`; `tests/wheel_smoke.py`
  applies the same check to every built wheel's `METADATA` description.
- New `.github/workflows/links.yml` checks that every link in `README.md`, `CHANGELOG.md`
  (the GitHub Release notes source), `CONTRIBUTING.md` and `docs/` resolves (lychee, hash-pinned
  release binary). It runs on
  every PR, including the release-please Release PR, and `release.yml` requires it before
  PyPI publish.

## Impact

- Affected spec: `packaging-and-compat`.
- No Rust, schema, or CLI change; no Python runtime dependency.
