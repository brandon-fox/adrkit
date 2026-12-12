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
  - "tests/ci/**"
supersedes:
  - "0017"
---

# Authenticate SonarCloud analysis with OIDC instead of a stored token

## Context

[ADR-0017](./0017-send-coverage-to-both-codacy-and-sonarcloud-from-one-ci-run.md) sends one LCOV to both Codacy and SonarCloud and says the SonarCloud scan uses a `SONAR_TOKEN` secret. SonarCloud now offers secretless analysis for GitHub Actions: a job exchanges its GitHub OIDC token for a 30 minute token scoped to the bound project, and Brandon turned it on for the organization. A stored token is a long-lived credential to rotate, and Codacy flagged the `SONAR_TOKEN` reference as a leaked key.

## Decision

**Authenticate the SonarCloud scan with OIDC; store no token.** Supersedes ADR-0017 on the authentication mechanism; everything else in ADR-0017 stands (one LCOV to both trackers, scan inside the existing coverage job, not a required check, off the slim docs path and drafts).

* The coverage job requests `id-token: write` (at the call in `ci.yml` and in `coverage.yml`). `SonarSource/sonarqube-auth-action` obtains the token, then `sonarqube-scan-action` scans. Both are pinned to full commit SHAs and allowlisted.
* The Sonar steps run only when repository variable `SONAR_ENABLED` is `true`, so merging is safe before SonarCloud's automatic analysis is switched off, and they skip fork PRs and Dependabot runs, which get no OIDC token.
* No `SONAR_TOKEN` secret exists. `tests/ci` asserts the permissions, the gating and the absence of the secret.

## Consequences

* Good: nothing to store, rotate or leak; the Codacy secret finding disappears.
* Trade-off: any workflow in the repository can obtain a token for the bound project, on any branch; SonarCloud offers no per-branch or per-workflow restriction. The token only grants analysis on this one project and lasts 30 minutes. Write access to the repository is already the trust boundary.
* Trade-off: the job holding `id-token: write` also builds and tests. Splitting it into a second job would not narrow what a compromised dependency can reach, so it is not done.
* Trade-off: a second pinned action (`sonarqube-auth-action`) to keep current.
* Kill criteria: if SonarCloud ends secretless analysis for GitHub Actions or the OIDC step fails on more than two main runs in a month, return to a `SONAR_TOKEN` secret.
