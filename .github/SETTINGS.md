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
- Required checks: `CI gate` (the single job in `ci.yml` that needs every other
  CI job), `Conventional PR title`, `pre-commit.ci - pr`, CodeQL's
  `Analyze (rust)` / `Analyze (python)`, and the code-scanning check runs
  `CodeQL` and `zizmor` (GitHub Advanced Security app, integration id 57789). A check name must match the job `name:`
  exactly: rename a job and the PR waits forever on the old name.
- Path filtering lives inside `ci.yml` (`scripts/ci_changes.py`), never in a
  required workflow's `on:` triggers. A skipped job passes `CI gate`; a workflow
  that never starts would block the merge. Matrix jobs must not be required by
  name: a skipped matrix job reports its unexpanded `${{ matrix.os }}` name.
- No "Require code scanning results" rule: it kept merges blocked for minutes
  after every check was green (PR 115). The `CodeQL` and `zizmor` check runs gate
  on the same alert thresholds. zizmor still runs on every PR (never
  path-filtered), because its check run must exist for the merge.
- Changing the ruleset and the check names it requires: import the new ruleset
  before merging the PR that renames jobs, so that PR can satisfy it.

## Actions

- Settings > Actions > General > Actions permissions: allow the owner's actions
  and select non-owner actions, with "Require actions to be pinned to a full-length
  commit SHA" on. Allowlist (non-GitHub owners):
  `dtolnay/rust-toolchain@*, Swatinem/rust-cache@*, taiki-e/install-action@*,
  EmbarkStudios/cargo-deny-action@*, PyO3/maturin-action@*, zizmorcore/zizmor-action@*,
  amannn/action-semantic-pull-request@*, crazy-max/ghaction-github-labeler@*,
  autofix-ci/action@*, codacy/codacy-coverage-reporter-action@*,
  SonarSource/sonarqube-auth-action@*,
  SonarSource/sonarqube-scan-action@*,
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

- `CODACY_PROJECT_TOKEN`: coverage upload in `rust.yml`, called from `ci.yml` (step skips when unset).
- Nothing else: PyPI uses trusted publishing, everything else uses `GITHUB_TOKEN`.

## GitHub Apps installed

Advisory only; none of these are required checks.

- pre-commit.ci (required check `pre-commit.ci - pr`)
- autofix.ci
- Codacy, SonarCloud (project key still `brandon-fox_adrkit`; automatic analysis today via `.sonarcloud.properties`; CI analysis with coverage via `sonar-project.properties`, secretless (OIDC, no token), once repository variable `SONAR_ENABLED=true` and automatic analysis is off)
- CodeRabbit, Greptile
- Socket Security
- Claude
