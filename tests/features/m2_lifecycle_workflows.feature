@m2
Feature: Milestone M2 full ADR lifecycle, git-adr commits, and legacy migration
  In order to manage the complete ADR lifecycle from draft to deprecation and migration
  As an architect, coding agent, and platform engineer
  I want adr, pyadr, and git-adr commands to automate numbering, indexing, git workflows, and Format v1 migration

  Scenario: End-to-end Format v2 init, propose, accept, deprecate, and index workflow
    Given an isolated repository directory
    When I invoke the "adr" entrypoint with args "init --format v2 --json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
    And file "docs/adr/0000-record-architecture-decisions.md" exists
    When I invoke the "adr" entrypoint with args "propose 'Adopt Event Sourcing' --json"
    Then the command exits with code 0
    And file "docs/adr/XXXX-adopt-event-sourcing.md" exists
    When I invoke the "adr" entrypoint with args "accept --json"
    Then the command exits with code 0
    And file "docs/adr/0001-adopt-event-sourcing.md" exists
    And file "docs/adr/XXXX-adopt-event-sourcing.md" does not exist
    When I invoke the "adr" entrypoint with args "deprecate 0001 --reason 'Replaced by CDC' --json"
    Then the command exits with code 0
    And ADR "0001" has status "deprecated" and frontmatter "deprecation_reason" equal to "Replaced by CDC"
    When I invoke the "adr" entrypoint with args "index --mermaid --json"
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

  Scenario: pyadr helper title-slug and adr migrate convert legacy MADR 2.1.2 records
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
    When I invoke the "adr" entrypoint with args "migrate --all --json"
    Then the command exits with code 0
    And ADR "0001" has status "accepted" and format_version "v2_frontmatter"
