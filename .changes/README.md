# Change Fragments (`.changes/`)

To avoid `CHANGELOG.md` merge conflicts across concurrent pull requests, store pending release notes in `.changes/<slug>.md` instead of editing `CHANGELOG.md` directly on feature branches.

## Adding a Change Fragment

Run the built-in CLI helper (or create the file manually):

```bash
adrkeep changelog add \
  --category added \
  --bump minor \
  --adr 0007 \
  --summary "Add release readiness gates and changelog tooling."
```

## Fragment Format

```markdown
---
category: added # added | changed | deprecated | removed | fixed | security
bump: minor     # patch | minor | major
adrs:
  - "0004"      # optional 4-digit ADR IDs
---

One concise, user-facing bullet summarizing the change.
```

## PR Governance Gate (`REL008`)

Pull requests that modify `crates/`, `schemas/`, `Cargo.toml`, `pyproject.toml`, or `.pre-commit-hooks.yaml` must include at least one `.changes/<slug>.md` fragment (or update `CHANGELOG.md`), verified in CI by `adrkeep changelog status --require-entry --diff origin/main`.

When cutting a release via `adrkeep release cut <bump>`, all `.changes/*.md` fragments are validated, promoted into `CHANGELOG.md` under the new version heading, and removed atomically.
