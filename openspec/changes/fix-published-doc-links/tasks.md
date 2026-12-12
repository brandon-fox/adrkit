## 1. Spec

- [x] 1.1 Add the published-links requirement and scenarios to `packaging-and-compat`

## 2. Test first

- [x] 2.1 `tests/wheel_smoke.py` (via `scripts/check_pypi_readme.py`) fails on the published 0.1.0 wheel (27 relative links)
- [x] 2.2 `tests/wheel_smoke.py` runs it on every built wheel

## 3. Fix

- [x] 3.1 Make every README link absolute
- [x] 3.2 Add `links.yml` (lychee) on PRs, pushes to main, and as a `release.yml` publish gate
