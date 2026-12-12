@m2
Feature: Milestone M2 full ADR lifecycle, git-adr commits, and legacy migration
  In order to manage the complete ADR lifecycle from draft to deprecation and migration
  As an architect, coding agent, and platform engineer
  I want adrkeep, pyadr, and git-adr commands to automate numbering, indexing, git workflows, and Format v1 migration

  Scenario: End-to-end Format v2 init, propose, accept, deprecate, and index workflow
    Given an isolated repository directory
    When I invoke the "adrkeep" entrypoint with args "init --format v2 --json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
    And file "docs/adr/0000-record-architecture-decisions.md" exists
    When I invoke the "adrkeep" entrypoint with args "propose 'Adopt Event Sourcing' --json"
    Then the command exits with code 0
    And file "docs/adr/XXXX-adopt-event-sourcing.md" exists
    When I invoke the "adrkeep" entrypoint with args "accept --json"
    Then the command exits with code 0
    And file "docs/adr/0001-adopt-event-sourcing.md" exists
    And file "docs/adr/XXXX-adopt-event-sourcing.md" does not exist
    When I invoke the "adrkeep" entrypoint with args "deprecate 0001 --reason 'Replaced by CDC' --json"
    Then the command exits with code 0
    And ADR "0001" has status "deprecated" and frontmatter "deprecation_reason" equal to "Replaced by CDC"
    When I invoke the "adrkeep" entrypoint with args "index --mermaid --json"
    Then the command exits with code 0
    And "docs/adr/index.md" lists "0001" under "Deprecated Records"

  Scenario: git-adr new creates feature branch and git-adr accept commits promotion
    Given an initialized git repository with branch "main"
    And file "docs/adr/0000-record-architecture-decisions.md" containing:
      """
      ---
      status: accepted
      date: 2026-01-01
      ---

      # Record Architecture Decisions

      ## Context

      Keep architecture records in git.
      """
    When I invoke the binary as "git-adr" with args "new 'Use ChaCha20'"
    Then the command exits with code 0
    And file "docs/adr/XXXX-use-chacha20.md" exists
    And git branch is "adr/propose-use-chacha20"
    When I invoke the binary as "git-adr" with args "accept --commit"
    Then the command exits with code 0
    And file "docs/adr/0001-use-chacha20.md" exists
    And git latest commit subject contains "accept 0001"

  Scenario: pyadr helper title-slug and adrkeep migrate convert legacy MADR 2.1.2 records
    Given an isolated repository directory with file "docs/adr/0001-cafe-api.md" containing:
      """
      # Café API v2

      * Status: accepted
      * Deciders: Alice, Bob
      * Date: 2026-02-15

      ## Decision

      Serve structured JSON responses.
      """
    When I invoke the binary as "pyadr" with args "helper title-slug 'Café API v2'"
    Then the command exits with code 0
    And stdout equals line "cafe-api-v2"
    When I invoke the "adrkeep" entrypoint with args "migrate --all --json"
    Then the command exits with code 0
    And ADR "0001" has status "accepted" and format_version "v2_frontmatter"

  Scenario: Audit validates explicit --format values honestly without silent fallback
    Given an isolated repository directory
    When I invoke the "adrkeep" entrypoint with args "audit --format sarif --json"
    Then the command exits with code 2
    And JSON path "ok" equals boolean false
    And JSON path "diagnostics.0.code" equals string "NOT_IMPLEMENTED_YET"
    When I invoke the "adrkeep" entrypoint with args "audit --format bogus --json"
    Then the command exits with code 2
    And JSON path "ok" equals boolean false
    And JSON path "diagnostics.0.code" equals string "INVALID_FORMAT"

  Scenario: pyadr helper title-lowercase preserves Unicode case folding
    Given an isolated repository directory
    When I invoke the binary as "pyadr" with args "helper title-lowercase 'Café API'"
    Then the command exits with code 0
    And stdout equals line "café api"

  Scenario: Explicit git workflow flag outside git repository fails without writing files
    Given an isolated repository directory
    When I invoke the "adrkeep" entrypoint with args "propose 'No Git Repo' --branch --json"
    Then the command exits with code 2
    And JSON path "ok" equals boolean false
    And JSON path "diagnostics.0.code" equals string "GIT_ERROR"
    And file "docs/adr/XXXX-no-git-repo.md" does not exist

  Scenario: git-adr new checks out branch before writing files and stays clean on failure
    Given an initialized git repository with branch "main"
    And file "docs/adr/0000-record-architecture-decisions.md" containing:
      """
      ---
      status: accepted
      date: 2026-01-01
      ---

      # Record Architecture Decisions
      """
    And committed git repository state on "main"
    When I invoke the binary as "git-adr" with args "new 'Use ChaCha20'"
    Then the command exits with code 0
    And git branch is "adr/propose-use-chacha20"
    And file "docs/adr/XXXX-use-chacha20.md" exists
    When I invoke the binary as "git-adr" with args "new 'Use ChaCha20'"
    Then the command exits with code 2
    And git branch is "adr/propose-use-chacha20"
    And file "docs/adr/XXXX-use-chacha20.md" exists
