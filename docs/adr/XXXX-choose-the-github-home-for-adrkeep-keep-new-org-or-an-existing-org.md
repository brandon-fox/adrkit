---
status: proposed
date: 2026-12-12
archetype: default
owners:
  - "@brandon-fox"
tags:
  - "hosting"
  - "governance"
affects:
  - "pyproject.toml"
  - "mkdocs.yml"
  - "README.md"
review_after: 2027-03-31
---

# Choose the GitHub home for adrkeep: keep, new org, or an existing org

## Context

Brandon asked where adrkeep should live: keep it under `brandon-fox`, create a new org just for it, or move it to an existing org that accepts it. The target he floated is "First ADE org"; that name is unconfirmed (VERIFY: is it an existing GitHub org, and who owns it?). Anything that says `<org>` below is that placeholder or any other target.

Today the repo has one maintainer, one star, and an adoption kill criterion of 2027-03-31 (no external team installs, then freeze as a personal tool). Nothing is published beyond PyPI and GitHub Release archives. Homebrew (#100), winget (#101), crates.io (#102) and the OpenSSF badge (#82) are filed but not built, so the cheapest moment to move is before they ship.

### What a transfer touches

| Item | Effect of moving to `<org>` | Cost |
| --- | --- | --- |
| PyPI trusted publisher | The claim names owner and repo; the next publish fails until the publisher is edited on PyPI. The `pypi` environment reviewer must exist in the new owner (VERIFY: environments and secrets survive a transfer). | Medium, blocks release until done |
| `pypi` environment, `CODACY_PROJECT_TOKEN` | Re-check both after the move; re-create if dropped. | Low |
| Branch ruleset | Re-import `.github/rulesets/main.json` and re-check required checks and the integration id 57789 (VERIFY: rulesets move with the repo). | Low |
| Actions allowlist and "create and approve PRs" | These are owner-level settings; re-apply the list in `.github/SETTINGS.md` on the new owner. | Low |
| GitHub Apps (pre-commit.ci, autofix.ci, Codacy, SonarCloud, CodeRabbit, Greptile, Socket, Claude) | Installed per account; re-install on `<org>`. | Medium, many small steps |
| SonarCloud and Codacy project keys | Sonar key is already stale (`brandon-fox_adrkit`); an org move changes the key prefix again. | Low |
| GitHub Pages docs | `brandon-fox.github.io/adrkeep` stops resolving (VERIFY: Pages has no redirect). Update `mkdocs.yml` `site_url`, README, docs links, `links.yml` remap. | Medium, public links break |
| README badges, `pyproject.toml` URLs, `.pre-commit-hooks.yaml` users | Repo URLs redirect, so users' `repo:` URLs keep working. PyPI project URLs are static metadata and need a patch release. | Low |
| "Roadmap" Project board | Projects v2 are user-owned and do not move; rebuild under `<org>`. Sessions cannot edit boards via API. | Medium |
| Install channels #100 #101 #102 #118 | Not built yet. Tap name, winget identifier and crates.io owner are chosen once; mise `github:` shorthand redirects (VERIFY). | None now, high later |
| OpenSSF badge #82 | Badge project is keyed to the repo URL; update it on bestpractices.dev (VERIFY). | Low |
| Issues, PRs, stars, releases, SHA256SUMS URLs | Move with the repo; old URLs redirect until someone creates a repo at the old name. | None |

### Options

**A. Keep under `brandon-fox`.** Zero migration. Cost: personal-account ownership, a single point of failure for admin, and no way to give a second maintainer scoped rights except per-repo collaborator. Perception for corporate adopters is weaker than an org name, but the tool is mainly consumed through PyPI, where the owner is invisible.

**B. New org just for adrkeep.** Brandon stays owner, cost is one transfer (table above) plus org setup. Gives a neutral name, team permissions, and a home for a future tap or action. It is the cleanest path if the project grows beyond one person, and the org name is claimable only while free (VERIFY).

**C. An existing org that accepts it** (candidates, no one contacted: "First ADE org" if it exists; the ADR community org that hosts MADR, VERIFY whether it takes tool repos; OpenSSF, VERIFY its sandbox process, which expects a security track record and multiple maintainers). Gives reach and shared maintenance, but costs control: org owners can change settings, bypass the ruleset, or reclaim the repo, and Brandon's "no paid tiers" rule applies to any org plan (VERIFY free tier covers it). Needs a sponsor to agree first, so it cannot be scheduled.

## Decision

**Keep adrkeep under `brandon-fox` for now (Option A), and make the future move cheap.** Status: proposed, not accepted. Brandon decides.

Why: one maintainer and one star do not justify an org yet (YAGNI), the adoption kill criterion is 2027-03-31, and a move today costs medium-effort work in PyPI, Pages and eight app installs for no user-visible gain. The risk of waiting is that #100, #101 and #102 bake `brandon-fox` into names that are permanent. So until this is revisited:

* Choose org-neutral names for those channels (a tap, winget identifier and crates.io package named for the product, not the owner; VERIFY each channel's rule).
* Do not add new hardcoded `brandon-fox` URLs outside the existing pattern in `pyproject.toml`, `mkdocs.yml` and README.

Revisit and move to Option B or C when any one trigger happens: a second maintainer joins, an external team asks for org-owned releases, or "First ADE org" confirms it will host and co-maintain the repo.

Kill criterion (Brandon judges): if by 2027-03-31 none of those triggers has fired, close this question as "stay"; if a trigger fires and a transfer is not started within 30 days, the neutral naming above has failed and the delay is the problem, so pick B.

Given the project is in its first release window, When a trigger fires, Then run the transfer in this order: PyPI trusted publisher edit, transfer, re-import ruleset, re-apply Actions allowlist, re-install apps, fix Pages URLs, publish a patch release with new PyPI URLs.

## Consequences

* Good: no work now; no broken docs links, publisher claim or CI during the first release window.
* Good: the cost of a later move is written down once, here.
* Trade-off: ownership stays personal, so bus factor is one and corporate perception is slightly weaker.
* Trade-off: a later transfer is still a medium-effort day, and gets larger with each channel published under `brandon-fox`.
* Unverified items above are marked VERIFY; check them with a throwaway repo transfer before the real one, not by asking.
