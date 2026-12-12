---
status: proposed
date: 2026-12-12
archetype: default
owners:
  - "@brandon-fox"
tags:
  - "ci"
  - "coverage"
affects:
  - ".github/workflows/rust.yml"
  - ".github/workflows/ci.yml"
  - "sonar-project.properties"
---

# Send coverage to both Codacy and SonarCloud from one CI run

## Context

PR 43 chose Codacy as the single coverage tracker and removed Codecov. SonarCloud was left on automatic analysis, which cannot import coverage (SonarQube Cloud documents this), so its dashboard shows no coverage and the default "Sonar way" new-code coverage condition has nothing to measure. Brandon wants coverage visible in both tools.

## Decision

**Upload the one LCOV from the existing `cargo-llvm-cov` job to both Codacy and SonarCloud.** Proposed; Brandon accepts.

* SonarCloud moves from automatic analysis to CI-based analysis, run by `SonarSource/sonarqube-scan-action` as extra steps of the existing coverage job in `rust.yml`. Reusing that job means no second build and no second test run.
* Project settings live in `sonar-project.properties` (sources, tests, exclusions, `sonar.rust.lcov.reportPaths=lcov.info`). `.sonarcloud.properties` is only read by automatic analysis and is deleted once the switch is done.
* The scan runs only where the coverage job runs: code changes on ready PRs and pushes to main. Docs-only and ADR-only PRs (slim path) and draft PRs get no Sonar analysis. It is not a required check, and it skips itself when `SONAR_TOKEN` is absent (fork PRs, or before setup).
* Codacy's upload is unchanged. Python harness coverage is not sent: the Python code is test and release tooling, and the Rust LCOV already includes everything the black-box suite exercises.
* The scan action is pinned to a full commit SHA and added to the Actions allowlist.

## Consequences

* Good: coverage appears in both dashboards from one test run; Sonar's new-code coverage condition becomes real.
* Trade-off: two trackers can disagree (different line and region accounting). Codacy stays the number quoted in the README and the 90% target; Sonar's figure is informational.
* Trade-off: a `SONAR_TOKEN` secret and one more third-party action to keep pinned.
* Operational: switching has a manual order. Turn automatic analysis off in SonarCloud, then add the secret and allowlist the action. Doing it the other way round makes the scan fail, because SonarCloud rejects CI analysis while automatic analysis is on.
* Kill criteria: if the two trackers differ by more than 5 points for a month with no one acting on the difference, drop Sonar coverage and return to automatic analysis.
