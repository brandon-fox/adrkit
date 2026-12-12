@m5
Feature: Keep a Changelog fragments, SemVer release-cut gates, and PR change checks
  As a maintainer of adrkeep
  I want conflict-free change fragments, strict Go/No-Go release gates, and synchronized manifest updates
  So that every version cut is intentional, auditable, and safe to deploy across Rust and Python channels

  Scenario: Authoring a .changes fragment, cutting a synchronized minor release, and verifying the tag
    Given an empty git repository
    And a file "Cargo.toml" with contents:
      """
      [workspace]
      members = ["crates/adrkeep-core", "crates/adrkeep-mcp", "crates/adrkeep-cli"]
      resolver = "2"

      [workspace.package]
      version = "0.1.0"
      edition = "2021"
      license = "MIT"
      repository = "https://github.com/brandon-fox/adrkeep"

      [workspace.lints.rust]
      unsafe_code = "forbid"

      [workspace.dependencies]
      adrkeep-core = { path = "crates/adrkeep-core", version = "0.1.0" }
      adrkeep-mcp = { path = "crates/adrkeep-mcp", version = "0.1.0" }
      """
    And a file "Cargo.lock" with contents:
      """
      version = 3

      [[package]]
      name = "adrkeep-core"
      version = "0.1.0"

      [[package]]
      name = "adrkeep-mcp"
      version = "0.1.0"

      [[package]]
      name = "adrkeep-cli"
      version = "0.1.0"
      """
    And a file "pyproject.toml" with contents:
      """
      [build-system]
      requires = ["maturin>=1.7,<2.0"]
      build-backend = "maturin"

      [project]
      name = "adrkeep"
      version = "0.1.0"
      dependencies = []

      [tool.maturin]
      bindings = "bin"
      manifest-path = "crates/adrkeep-cli/Cargo.toml"
      """
    And a file "CHANGELOG.md" with contents:
      """
      # Changelog

      All notable changes to `adrkeep` are documented in this file.

      ## [Unreleased]

      ## [0.1.0] - 2026-12-10

      ### Added

      - Initial v0.1.0 release.

      [Unreleased]: https://github.com/brandon-fox/adrkeep/compare/v0.1.0...HEAD
      [0.1.0]: https://github.com/brandon-fox/adrkeep/releases/tag/v0.1.0
      """
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And I create git tag "v0.1.0"
    And I run "adrkeep changelog add --category added --bump minor --adr 0000 --summary 'Add conflict-free release cut engine.' --json"
    Then the command succeeds with exit code 0
    And the JSON envelope command is "changelog" and ok is true
    And the file ".changes/add-conflict-free-release-cut-engine.md" exists
    When I run "adrkeep changelog status --json"
    Then the command succeeds with exit code 0
    And the JSON path "data.recommended_bump" equals "minor"
    And JSON path "data.pending_fragments" has length 1
    When I commit all files with message "docs(changelog): add release cut engine fragment"
    And I run "adrkeep release cut minor --date 2026-12-12 --commit --tag --json"
    Then the command succeeds with exit code 0
    And the JSON envelope command is "release" and ok is true
    And the JSON path "data.current_version" equals "0.1.0"
    And the JSON path "data.target_version" equals "0.2.0"
    And the JSON path "data.git_tag" equals "v0.2.0"
    And the file "Cargo.toml" contains "0.2.0"
    And the file "Cargo.lock" contains "0.2.0"
    And the file "pyproject.toml" contains "0.2.0"
    And the file "CHANGELOG.md" contains "## [0.2.0] - 2026-12-12"
    And the file "CHANGELOG.md" contains "[0.2.0]: https://github.com/brandon-fox/adrkeep/compare/v0.1.0...v0.2.0"
    And file ".changes/add-conflict-free-release-cut-engine.md" does not exist
    And git tag "v0.2.0" exists
    And git latest commit subject contains "chore(release): cut v0.2.0"
    When I run "adrkeep changelog notes --version 0.2.0 --json"
    Then the command succeeds with exit code 0
    And JSON path "data.release_notes" contains string "Add conflict-free release cut engine. (ADR-0000)"
    When I run "adrkeep release gates --mode tag --verify-tag v0.2.0 --json"
    Then the command succeeds with exit code 0
    And JSON field "data.ready" is true

  Scenario: Rigorous Go/No-Go gates block empty cuts, under-bumped cuts, and unmerged ADR drafts without mutating disk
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
      name = "adrkeep-cli"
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
    And a file "CHANGELOG.md" with contents:
      """
      # Changelog

      ## [Unreleased]

      ## [0.1.0] - 2026-12-10

      ### Added

      - Initial release.
      """
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And I create git tag "v0.1.0"
    And a file "README.md" with contents:
      """
      # adrkeep
      """
    And I commit all files with message "chore: add README"
    And I run "adrkeep release gates --mode pre-cut --from-commits --json"
    Then the command succeeds with exit code 1
    And the JSON envelope command is "release" and ok is false
    And the JSON gate "REL003" has passed false
    When I run "adrkeep changelog add --category added --bump minor --summary 'Expose new audit flag.' --json"
    Then the command succeeds with exit code 0
    When I commit all files with message "docs(changelog): expose audit flag"
    And I run "adrkeep release cut 0.1.1 --date 2026-12-12 --json"
    Then the command succeeds with exit code 1
    And the JSON envelope command is "release" and ok is false
    And the JSON gate "REL004" has passed false
    And the file "Cargo.toml" contains "0.1.0"
    And the file "Cargo.toml" does not contain "0.1.1"
    When a file "docs/adr/XXXX-pending-decision.md" with contents:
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

      Blocks release cut until accepted or rejected.
      """
    And I commit all files with message "docs(adr): add proposed draft"
    And I run "adrkeep release cut minor --date 2026-12-12 --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL005" has passed false
    And the JSON gate "REL006" has passed false

  Scenario: Manifest version drift, non-empty Python deps, and mismatched verification tag fail release gates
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
      name = "adrkeep-cli"
      version = "0.1.0"
      """
    And a file "pyproject.toml" with contents:
      """
      [project]
      name = "adrkeep"
      version = "0.2.0"
      dependencies = ["requests>=2.31"]

      [tool.maturin]
      bindings = "bin"
      """
    And a file "CHANGELOG.md" with contents:
      """
      # Changelog

      ## [Unreleased]

      ## [0.1.0] - 2026-12-10

      ### Added

      - Initial release.
      """
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And I run "adrkeep release gates --mode ci --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL001" has passed false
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
    And I commit all files with message "fix(pkg): align pyproject version and clear deps"
    And I run "adrkeep release gates --mode tag --verify-tag v0.9.0 --json"
    Then the command succeeds with exit code 1
    And the JSON gate "REL010" has passed false

  Scenario: PR change-entry gate blocks code changes lacking a .changes fragment until one is added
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
    And a file "CHANGELOG.md" with contents:
      """
      # Changelog

      ## [Unreleased]

      ## [0.1.0] - 2026-12-10

      ### Added

      - Initial release.
      """
    And a file "crates/adrkeep-core/src/lib.rs" with contents:
      """
      #![forbid(unsafe_code)]
      pub fn baseline() -> u32 { 1 }
      """
    When I run "adrkeep init --format v2 --json"
    Then the command succeeds with exit code 0
    When I commit all files on branch "main"
    And I create and checkout git branch "feat/fix-baseline"
    And a file "crates/adrkeep-core/src/lib.rs" with contents:
      """
      #![forbid(unsafe_code)]
      pub fn baseline() -> u32 { 2 }
      """
    And I commit all files with message "fix(core): update baseline return value"
    And I run "adrkeep changelog status --require-entry --diff main --json"
    Then the command succeeds with exit code 1
    And the JSON envelope command is "changelog" and ok is false
    And the JSON gate "REL008" has passed false
    And the JSON diagnostics contain code "REL008"
    When I run "adrkeep changelog add --category fixed --bump patch --summary 'Update baseline return value.' --json"
    Then the command succeeds with exit code 0
    When I run "adrkeep changelog status --require-entry --diff main --json"
    Then the command succeeds with exit code 0
    And the JSON envelope command is "changelog" and ok is true
    And JSON field "data.ready" is true
    And the JSON gate "REL008" has passed true
