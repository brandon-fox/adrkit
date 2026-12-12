@m5
Feature: Read-only release readiness gates alongside release-please
  As a maintainer of adrkeep
  I want rigorous, read-only Go/No-Go gates REL001-REL010 around the release-please release PR
  So that releases are only cut from a consistent, governed, SemVer-correct repository

  Background:
    Given an empty git repository
    And a file "Cargo.toml" with contents:
      """
      [workspace]
      members = ["crates/adrkeep-core"]
      resolver = "2"

      [workspace.package]
      version = "0.1.0"
      repository = "https://github.com/brandon-fox/adrkeep"

      [workspace.lints.rust]
      unsafe_code = "forbid"
      """
    And a file "Cargo.lock" with contents:
      """
      version = 3

      [[package]]
      name = "adrkeep-core"
      version = "0.1.0"
      """
    And a file "pyproject.toml" with contents:
      """
      [project]
      name = "adrkeep"
      version = "0.1.0"
      dependencies = []

      [tool.maturin]
      bindings = "bin"
      """
    And a file "release-please-config.json" with contents:
      """
      {"packages":{".":{"package-name":"adrkeep","extra-files":[{"type":"toml","path":"Cargo.toml","jsonpath":"$.workspace.package.version"},{"type":"toml","path":"pyproject.toml","jsonpath":"$.project.version"},{"type":"toml","path":"Cargo.lock","jsonpath":"$.package[0].version"}]}}}
      """
    And a file ".release-please-manifest.json" with contents:
      """
      {".": "0.1.0"}
      """

  Scenario: A consistent repository passes every gate, verifies its release tag, and recommends the next bump from Conventional Commits
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And I run "adrkeep release gates --mode verify-cut --json"
    Then the command succeeds with exit code 0
    And the JSON envelope command is "release" and ok is true
    And the JSON gate "REL001" has passed true
    And the JSON gate "REL002" has passed true
    And the JSON gate "REL005" has passed true
    And the JSON gate "REL007" has passed true
    When I create git tag "v0.1.0"
    And I run "adrkeep release gates --mode tag --verify-tag v0.1.0 --json"
    Then the command succeeds with exit code 0
    And the JSON gate "REL010" has passed true
    When a file "crates/adrkeep-core/src/lib.rs" with contents:
      """
      pub fn answer() -> u32 { 42 }
      """
    And I commit all files with message "feat(core): add answer"
    And I run "adrkeep release status --json"
    Then the command succeeds with exit code 0
    And JSON path "data.recommended_bump" equals string "patch"
    And JSON path "data.latest_tag" equals string "v0.1.0"

  Scenario: Pre-cut gates block empty and under-bumped releases and never touch the working tree
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And I create git tag "v0.1.0"
    And I commit all files with message "chore: tidy"
    And I run "adrkeep release gates --mode pre-cut --target patch --json"
    Then the command succeeds with exit code 1
    And the JSON envelope command is "release" and ok is false
    And the JSON gate "REL003" has passed false
    And the JSON diagnostics contain code "REL003"
    When a file "crates/adrkeep-core/src/lib.rs" with contents:
      """
      pub fn answer() -> u32 { 42 }
      """
    And I commit all files with message "feat(core)!: add answer"
    And I run "adrkeep release gates --mode pre-cut --target patch --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL004" has passed false
    When I run "adrkeep release gates --mode pre-cut --target minor --json"
    Then the command succeeds with exit code 0
    And the JSON gate "REL004" has passed true
    And the file "Cargo.toml" does not contain "0.2.0"

  Scenario: Manifest drift, python dependencies, release-please drift, and mismatched tags fail the gates
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When a file "pyproject.toml" with contents:
      """
      [project]
      name = "adrkeep"
      version = "0.2.0"
      dependencies = ["requests>=2.31"]

      [tool.maturin]
      bindings = "bin"
      """
    And a file ".release-please-manifest.json" with contents:
      """
      {".": "0.0.9"}
      """
    And I commit all files on branch "main"
    And I run "adrkeep release gates --mode ci --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL001" has passed false
    And the JSON gate "REL002" has passed false
    And the JSON gate "REL007" has passed false
    When a file "pyproject.toml" with contents:
      """
      [project]
      name = "adrkeep"
      version = "0.1.0"
      dependencies = []

      [tool.maturin]
      bindings = "bin"
      """
    And a file ".release-please-manifest.json" with contents:
      """
      {".": "0.1.0"}
      """
    And I commit all files with message "fix(pkg): realign manifests"
    And I run "adrkeep release gates --mode tag --verify-tag v0.9.0 --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL010" has passed false

  Scenario: Unmerged ADR drafts and non-conventional commits are rejected
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And a file "docs/adr/XXXX-pending-decision.md" with contents:
      """
      ---
      status: proposed
      date: 2026-12-11
      archetype: default
      ---

      # Pending Decision

      ## Context

      Evaluating release pipeline options.

      ## Decision

      Keep this in proposed state for testing.

      ## Consequences

      Blocks release until accepted or rejected.
      """
    And I commit all files with message "Fixed some stuff"
    And I run "adrkeep release gates --mode ci --require-conventional --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL005" has passed false
    And the JSON gate "REL006" has passed false
    And the JSON gate "REL008" has passed false

  Scenario: Tag verification requires git, base-branch reachability, and the bump its commits require
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And I create git tag "v0.1.0"
    And I run "adrkeep release gates --mode tag --verify-tag v0.1.0 --no-git --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL010" has passed false
    When I create and checkout git branch "topic"
    And I commit all files with message "feat!: drop legacy flag"
    And a file "Cargo.toml" with contents:
      """
      [workspace]
      members = ["crates/adrkeep-core"]
      resolver = "2"

      [workspace.package]
      version = "0.1.1"
      repository = "https://github.com/brandon-fox/adrkeep"

      [workspace.lints.rust]
      unsafe_code = "forbid"
      """
    And a file "Cargo.lock" with contents:
      """
      version = 3

      [[package]]
      name = "adrkeep-core"
      version = "0.1.1"
      """
    And a file "pyproject.toml" with contents:
      """
      [project]
      name = "adrkeep"
      version = "0.1.1"
      dependencies = []

      [tool.maturin]
      bindings = "bin"
      """
    And a file ".release-please-manifest.json" with contents:
      """
      {".": "0.1.1"}
      """
    And I commit all files with message "chore(main): release 0.1.1"
    And I create git tag "v0.1.1"
    And I run "adrkeep release gates --mode tag --verify-tag v0.1.1 --allow-branch --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL004" has passed false
    And the JSON gate "REL010" has passed false

  Scenario: A tagged release on the base branch that covers its required bump passes tag verification
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And I create git tag "v0.1.0"
    And I commit all files with message "feat!: drop legacy flag"
    And a file "Cargo.toml" with contents:
      """
      [workspace]
      members = ["crates/adrkeep-core"]
      resolver = "2"

      [workspace.package]
      version = "0.2.0"
      repository = "https://github.com/brandon-fox/adrkeep"

      [workspace.lints.rust]
      unsafe_code = "forbid"
      """
    And a file "Cargo.lock" with contents:
      """
      version = 3

      [[package]]
      name = "adrkeep-core"
      version = "0.2.0"
      """
    And a file "pyproject.toml" with contents:
      """
      [project]
      name = "adrkeep"
      version = "0.2.0"
      dependencies = []

      [tool.maturin]
      bindings = "bin"
      """
    And a file ".release-please-manifest.json" with contents:
      """
      {".": "0.2.0"}
      """
    And I commit all files with message "chore(main): release 0.2.0"
    And I create git tag "v0.2.0"
    And I run "adrkeep release gates --mode tag --verify-tag v0.2.0 --json"
    Then the command succeeds with exit code 0
    And the JSON gate "REL004" has passed true
    And the JSON gate "REL010" has passed true

  Scenario: Release status evaluates commit hygiene over the requested --since-tag range and fails on unreadable history
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And I create git tag "v0.1.0"
    And I commit all files with message "Fixed stuff"
    And I create git tag "v0.1.1"
    And I commit all files with message "feat: add answer"
    And I run "adrkeep release status --require-conventional --json"
    Then the command succeeds with exit code 0
    And JSON path "data.latest_tag" equals string "v0.1.1"
    When I run "adrkeep release status --since-tag v0.1.0 --require-conventional --json"
    Then the command succeeds with exit code 1
    And JSON path "data.latest_tag" equals string "v0.1.0"
    And the JSON gate "REL008" has passed false
    When I run "adrkeep release status --since-tag v9.9.9 --require-conventional --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL008" has passed false
