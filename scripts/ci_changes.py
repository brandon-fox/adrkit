#!/usr/bin/env python3
"""Classify the files changed by a PR into the CI job groups that must run.

Reads changed paths on stdin (one per line) and prints `key=true|false` lines for
$GITHUB_OUTPUT. Safe by default: a path no rule knows runs everything, so a new
top-level file can never silently skip a check. First matching rule wins.

  code      Rust suite: lint, tests on all three OSes, coverage
  linux     Full Linux cargo test, pytest-bdd and the governance audit
  docs      Slim docs path: links, docs build and the governance audit (an ADR-only PR stops here)
  doctests  The tests that read docs/ (docs_examples, cli_reference, sdd_contracts)
  specs     OpenSpec validation
  wheel     maturin wheel build and smoke test on all three OSes
  deny      cargo-deny

Usage: git diff --no-renames --name-only HEAD^1 HEAD | python3 scripts/ci_changes.py
"""

import sys
from fnmatch import fnmatchcase

GROUPS = ("code", "linux", "docs", "doctests", "specs", "wheel", "deny")
ALL = GROUPS
NONE = ()

# (patterns, groups to run). `*` matches across `/`.
RULES = (
    # The CI definition itself: prove every job still works.
    (
        (
            ".github/workflows/ci.yml",
            ".github/workflows/rust.yml",
            ".github/workflows/coverage.yml",
            ".github/workflows/wheel.yml",
            ".github/workflows/supply-chain.yml",
            ".github/workflows/links.yml",
            ".github/workflows/docs.yml",
            "scripts/ci_changes.py",
            "tests/ci/*",
        ),
        ALL,
    ),
    # Workflows no PR job exercises; zizmor (always on) covers them.
    ((".github/workflows/*", ".github/dependabot.yml", ".github/actions/*"), NONE),
    # Rust sources and everything the Rust tests read.
    (
        ("crates/*", "Cargo.toml", "Cargo.lock", ".cargo/*", "rust-toolchain*", "rustfmt.toml", "clippy.toml"),
        ALL,
    ),
    (("deny.toml",), ("deny",)),
    (("schemas/*", "tests/fixtures/*"), ("code", "linux", "docs", "doctests", "specs", "wheel")),
    # Wheel inputs.
    (("pyproject.toml", "tests/wheel_smoke.py", ".github/requirements-ci.txt", "LICENSE"), ("wheel",)),
    (("scripts/check_pypi_readme.py", "README.md"), ("docs", "doctests", "wheel")),
    (("tests/features/*", "tests/bdd/*", "tests/*.rs"), ("code", "linux", "docs", "doctests")),
    # ADRs and their generated index: the audit, the docs build and links are the whole story.
    (("docs/adr/*",), ("docs",)),
    # Specs: validated by OpenSpec and read by the SDD contract tests.
    (("openspec/*",), ("docs", "doctests", "specs")),
    # Docs pages (console blocks and the CLI reference run against the binary) and agent context files.
    (
        (
            "docs/*",
            "mkdocs.yml",
            ".pre-commit-hooks.yaml",
            "CONTRIBUTING.md",
            "CHANGELOG.md",
            "release-please-config.json",
            ".release-please-manifest.json",
        ),
        ("docs", "doctests"),
    ),
    (("AGENTS.md", "CLAUDE.md", "GEMINI.md", ".agents/*"), ("docs",)),
    # Repo metadata no job reads.
    (
        (
            ".gitignore",
            ".gitattributes",
            ".editorconfig",
            ".pre-commit-config.yaml",
            ".github/CODEOWNERS",
            ".github/SETTINGS.md",
            ".github/SECURITY.md",
            ".github/labels.yml",
            ".github/labeler.yml",
            ".github/release.yml",
            ".github/pull_request_template.md",
            ".github/copilot-instructions.md",
            ".github/rulesets/*",
            ".github/ISSUE_TEMPLATE/*",
        ),
        NONE,
    ),
)


def classify(paths):
    """Return {group: bool} for the changed paths."""
    enabled = set()
    for path in paths:
        path = path.strip()
        if not path:
            continue
        for patterns, groups in RULES:
            if any(fnmatchcase(path, pattern) for pattern in patterns):
                enabled.update(groups)
                break
        else:
            enabled.update(ALL)
    return {group: group in enabled for group in GROUPS}


def main():
    result = classify(sys.stdin)
    for group in GROUPS:
        print(f"{group}={str(result[group]).lower()}")


if __name__ == "__main__":
    main()
