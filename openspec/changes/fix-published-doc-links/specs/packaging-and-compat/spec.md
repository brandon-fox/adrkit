## ADDED Requirements

### Requirement: Published links resolve on PyPI, GitHub, and release notes

Every link in `README.md` MUST be absolute, because PyPI renders it with no repository base. Every link in `README.md`, `CHANGELOG.md`, `CONTRIBUTING.md` and `docs/` SHALL resolve, checked on every pull request and before PyPI publish.

#### Scenario: Relative README link is rejected before it reaches PyPI
- **WHEN** `scripts/check_pypi_readme.py` (README) or `tests/wheel_smoke.py` (built wheel) inspects a description that links `./docs/getting-started/index.md`
- **THEN** it exits non-zero and names the relative link

#### Scenario: Absolute README links pass the PyPI check
- **WHEN** every README link is an `https://` URL or an in-page `#anchor`
- **THEN** `scripts/check_pypi_readme.py` exits zero and `tests/wheel_smoke.py` passes

#### Scenario: A dead link blocks the release
- **WHEN** a link in `README.md`, `CHANGELOG.md`, `CONTRIBUTING.md` or `docs/` does not resolve
- **THEN** the `links` workflow fails on the pull request and `release.yml` does not publish to PyPI
