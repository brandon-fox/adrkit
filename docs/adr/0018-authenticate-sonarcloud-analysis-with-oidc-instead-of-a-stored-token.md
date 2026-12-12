---
status: accepted
date: 2026-12-12
archetype: default
owners:
- '@brandon-fox'
tags:
- ci
- coverage
affects:
- tests/ci/**
supersedes:
- '0017'
---

# Authenticate SonarCloud analysis with OIDC instead of a stored token

## Context

[ADR-0017](./0017-send-coverage-to-both-codacy-and-sonarcloud-from-one-ci-run.md) sends one LCOV to both Codacy and SonarCloud and says the SonarCloud scan uses a `SONAR_TOKEN` secret. SonarCloud now offers secretless analysis for GitHub Actions: a job exchanges its GitHub OIDC token for a 30 minute token scoped to the bound project, and Brandon turned it on for the organization. A stored token is a long-lived credential to rotate, and Codacy flagged the `SONAR_TOKEN` reference as a leaked key.

## Decision

**Authenticate the SonarCloud scan with OIDC and store no token. This record replaces ADR-0017 and restates everything from it that still applies, so it is the one place to read.** Accepted by Brandon, 2026-12-12.

* One LCOV from the `cargo-llvm-cov` job goes to both Codacy and SonarCloud. The scan runs inside the existing coverage job in `coverage.yml`, so there is no second build or test run.
* The scan runs only where coverage runs: code changes on ready PRs and pushes to main. Docs-only and ADR-only PRs and draft PRs get no Sonar analysis. It is not a required check.
* Codacy stays the number quoted in the README and the 90% line-coverage target. Sonar's figure is informational. Python harness coverage is not uploaded: the Python is test and release tooling, and the Rust LCOV already covers what the black-box suite exercises.
* The coverage job requests `id-token: write` (at the call in `ci.yml` and in `coverage.yml`). `SonarSource/sonarqube-auth-action` obtains the token, then `sonarqube-scan-action` scans. Both are pinned to full commit SHAs and allowlisted. Project settings are in `sonar-project.properties`.
* The Sonar steps run only when repository variable `SONAR_ENABLED` is `true`, so merging is safe before SonarCloud's automatic analysis is switched off. They skip fork PRs and Dependabot runs, which get no OIDC token.
* No `SONAR_TOKEN` secret exists. `tests/ci` asserts the permissions, the gating and the absence of the secret.

## Consequences

* Good: coverage appears in both dashboards from one test run, Sonar's new-code coverage condition becomes real, and there is nothing to store, rotate or leak.
* Trade-off: two trackers can disagree (different line and region accounting).
* Trade-off: any workflow in the repository can obtain a token for the bound project, on any branch; SonarCloud offers no per-branch or per-workflow restriction. The token only grants analysis on this one project and lasts 30 minutes. Write access to the repository is already the trust boundary.
* Trade-off: the job holding `id-token: write` also builds and tests. Splitting it into a second job would not narrow what a compromised dependency can reach, so it is not done.
* Trade-off: a second pinned action (`sonarqube-auth-action`) to keep current.
* Operational: switching on has a manual order. Turn automatic analysis off in SonarCloud, allowlist both actions, then set `SONAR_ENABLED=true`.
* Kill criteria: if the two trackers differ by more than 5 points for a month with no one acting on the difference, drop Sonar coverage and return to automatic analysis. If SonarCloud ends secretless analysis for GitHub Actions or the OIDC step fails on more than two main runs in a month, return to a `SONAR_TOKEN` secret.
