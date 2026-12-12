# Repository settings that are not code

The branch ruleset lives in [`rulesets/main.json`](rulesets/main.json). Everything
else below is set by hand in the GitHub UI. Check it after a fork, a transfer, or
when a workflow starts failing for no code reason.

## Ruleset: import, export, update

- Import: Settings > Rules > Rulesets > New ruleset > Import a ruleset, pick
  `.github/rulesets/main.json`, review, Create. Ruleset names are unique, so
  delete or rename the old `main` ruleset first.
- Export: Settings > Rules > Rulesets > `main` > ... menu > Export ruleset.
  Commit the export over `main.json`, dropping `id`, `source`, `source_type`,
  `node_id`, `_links`, `created_at`, `updated_at` and `current_user_can_bypass`.
- A required check name must match the job `name:` (with the matrix value) exactly.
  Rename a job and the PR waits forever on the old name: change both in one PR.
- Never require a check from a workflow with `paths:` filters (today: `docs.yml`).
  A required check that never runs blocks the merge.

## Actions

- Settings > Actions > General > Actions permissions: allow the owner's actions
  and select non-owner actions, with "Require actions to be pinned to a full-length
  commit SHA" on. Allowlist (non-GitHub owners):
  `dtolnay/rust-toolchain@*, Swatinem/rust-cache@*, taiki-e/install-action@*,
  EmbarkStudios/cargo-deny-action@*, PyO3/maturin-action@*, zizmorcore/zizmor-action@*,
  amannn/action-semantic-pull-request@*, codelytv/pr-size-labeler@*,
  toshimaru/auto-author-assign@*, crazy-max/ghaction-github-labeler@*,
  autofix-ci/action@*, codacy/codacy-coverage-reporter-action@*,
  googleapis/release-please-action@*, pypa/gh-action-pypi-publish@*,
  ossf/scorecard-action@*`. GitHub-owned (`actions/*`, `github/codeql-action/*`)
  are covered by "Allow actions created by GitHub". Regenerate the list with
  `grep -rhoE 'uses: [^@ ]+@' .github/workflows | sort -u`.
- Workflow permissions: read repository contents only (jobs ask for more themselves).
- "Allow GitHub Actions to create and approve pull requests": on (release-please).
- Fork pull request workflows: require approval for first-time contributors.
  Bot-opened release PRs also need "Approve and run workflows" before required
  checks report.

## Code security

- CodeQL: default setup, languages actions, python, rust. Its `Analyze (rust)` and
  `Analyze (python)` checks are required, so do not switch to advanced setup
  without renaming the jobs to match.
- Dependabot alerts on; `dependabot.yml` drives version updates.

## Environments

- `pypi`: required reviewer Brandon. Deployment branch/tag limits: check the
  current value in Settings > Environments (not readable from the API here).
  Used by the publish job in `release.yml`. PyPI trusted publisher points at
  `release.yml` + environment `pypi`.

## Secrets (names only)

- `CODACY_PROJECT_TOKEN`: coverage upload in `ci.yml` (job skips when unset).
- Nothing else: PyPI uses trusted publishing, everything else uses `GITHUB_TOKEN`.

## GitHub Apps installed

Advisory only; none of these are required checks.

- pre-commit.ci (required check `pre-commit.ci - pr`)
- autofix.ci
- Codacy, SonarCloud (project key still `brandon-fox_adrkit`)
- CodeRabbit, Greptile
- Socket Security
- Claude
