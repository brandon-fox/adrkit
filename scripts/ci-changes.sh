#!/usr/bin/env bash
# Classify the files changed by a PR into the CI job groups that must run.
#
# Reads changed paths on stdin (one per line) and prints `key=true|false` lines
# for $GITHUB_OUTPUT. Safe by default: a path this script does not know runs
# everything, so a new top-level file can never silently skip a check.
#
#   code   Rust suite: lint, tests on all three OSes, coverage
#   docs   Linux tests (they hold the docs drift checks), specs, governance audit, links
#   wheel  maturin wheel build and smoke test on all three OSes
#   deny   cargo-deny
#
# Usage: git diff --name-only HEAD^1 HEAD | scripts/ci-changes.sh
set -euo pipefail

code=false docs=false wheel=false deny=false

all() { code=true docs=true wheel=true deny=true; }

while IFS= read -r f; do
  [[ -n "$f" ]] || continue
  case "$f" in
    # The CI definition itself: prove every job still works.
    .github/workflows/ci.yml | .github/workflows/rust.yml | .github/workflows/wheel.yml \
      | .github/workflows/supply-chain.yml | .github/workflows/links.yml \
      | .github/workflows/docs.yml | scripts/ci-changes.sh) all ;;
    # Workflows that no PR job exercises; zizmor (always on) covers them.
    .github/workflows/* | .github/dependabot.yml | .github/actions/*) ;;
    # Rust sources and everything the Rust tests read.
    crates/* | Cargo.toml | Cargo.lock | .cargo/* | rust-toolchain* | rustfmt.toml | clippy.toml)
      code=true docs=true wheel=true deny=true ;;
    deny.toml) deny=true ;;
    schemas/* | tests/fixtures/*) code=true docs=true wheel=true ;;
    tests/features/* | tests/bdd/* | tests/*.rs) code=true docs=true ;;
    # Wheel inputs.
    pyproject.toml | tests/wheel_smoke.py | .github/requirements-ci.txt | LICENSE) wheel=true ;;
    scripts/check_pypi_readme.py) wheel=true docs=true ;;
    README.md) docs=true wheel=true ;;
    # Docs, specs and agent context files (read by drift tests and the audit).
    docs/* | openspec/* | mkdocs.yml | .pre-commit-hooks.yaml | CONTRIBUTING.md | CHANGELOG.md \
      | AGENTS.md | CLAUDE.md | GEMINI.md | .agents/* | release-please-config.json \
      | .release-please-manifest.json)
      docs=true ;;
    # Repo metadata no job reads.
    .gitignore | .gitattributes | .editorconfig | .pre-commit-config.yaml \
      | .github/CODEOWNERS | .github/SETTINGS.md | .github/SECURITY.md | .github/labels.yml \
      | .github/labeler.yml | .github/release.yml | .github/pull_request_template.md \
      | .github/copilot-instructions.md | .github/rulesets/* | .github/ISSUE_TEMPLATE/* ) ;;
    *) all ;;
  esac
done

printf 'code=%s\ndocs=%s\nwheel=%s\ndeny=%s\n' "$code" "$docs" "$wheel" "$deny"
