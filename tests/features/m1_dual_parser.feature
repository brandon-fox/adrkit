@m1
Feature: Milestone M1 dual Format v1/v2 ADR parser, inspection, listing, and ADR003 diagnostics
  In order to read both legacy MADR 2.1.2 ADRs and modern YAML-frontmatter ADRs accurately
  As a platform engineer and autonomous coding agent
  I want adrkeep inspect and adrkeep list to extract structured metadata, sections, links, and line-accurate ADR003 errors

  Scenario: Inspecting a Format v2 YAML-frontmatter ADR returns structured sections and links
    Given an isolated repository directory with file "docs/adr/0042-use-async-retries.md" containing:
      """
      ---
      status: accepted
      date: 2026-12-11
      archetype: default
      owners:
        - "@payments-team"
      affects:
        - "src/payments/**"
      supersedes:
        - "0012"
      ---

      # Use Idempotency Keys With Async Retries

      ## Context

      Payment webhooks require safe retries across transient gateway errors.

      ## Decision

      All retry workers enforce idempotency keys with exponential backoff.
      """
    When I invoke the "adrkeep" entrypoint with args "inspect 0042 --json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
    And JSON path "data.format_version" equals string "v2_frontmatter"
    And JSON path "data.numeric_id" equals string "0042"
    And JSON path "data.is_draft_xxxx" equals boolean false
    And JSON path "data.frontmatter.status" equals string "accepted"
    And JSON path "data.sections" has length 2
    And JSON path "data.links" has length 1
    And JSON path "data.links.0.target_numeric_id" equals string "0012"

  Scenario: Legacy Format v1 MADR 2.1.2 files under .adr INI config parse via list and inspect
    Given an isolated repository directory with file ".adr" containing:
      """
      [adr]
      records-dir = doc/decisions
      """
    And file "doc/decisions/0001-record-architecture-decisions.md" containing:
      """
      # Record Architecture Decisions

      * Status: accepted
      * Date: 2026-01-10

      ## Context and Problem Statement

      We need to record architectural decisions in git.
      """
    And file "doc/decisions/XXXX-adopt-adrkeep.md" containing:
      """
      # Adopt adrkeep For Decision Management

      * Status: proposed
      * Deciders: Alice, Bob
      * Date: 2026-12-11

      ## Context and Problem Statement

      Replace pyadr across company repositories.
      """
    When I invoke the "adrkeep" entrypoint with args "list --json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
    And JSON path "data" has length 2
    When I invoke the "adrkeep" entrypoint with args "inspect XXXX-adopt-adrkeep --json"
    Then the command exits with code 0
    And JSON path "data.format_version" equals string "v1_madr2"
    And JSON path "data.is_draft_xxxx" equals boolean true
    And JSON path "data.frontmatter.status" equals string "proposed"
    And JSON path "data.frontmatter.deciders" has length 2

  Scenario: Invalid calendar date in Format v2 frontmatter emits ADR003 diagnostic
    Given an isolated repository directory with file "docs/adr/0009-invalid-date.md" containing:
      """
      ---
      status: accepted
      date: 2026-02-30
      ---

      # Invalid Calendar Date Record

      ## Context

      February 30 does not exist.
      """
    When I invoke the "adrkeep" entrypoint with args "inspect 0009 --json"
    Then the command exits with code 1
    And JSON path "ok" equals boolean false
    And JSON path "diagnostics" has length 1
    And JSON path "diagnostics.0.code" equals string "ADR003"
    And JSON path "diagnostics.0.line_start" equals integer 3
    And JSON path "diagnostics.0.message" contains string "date"

  Scenario: Missing Status bullet in Format v1 record emits ADR003 diagnostic
    Given an isolated repository directory with file "docs/adr/0010-missing-status.md" containing:
      """
      # Missing Status Bullet

      * Date: 2026-12-11

      ## Context

      Forgot to include Status metadata bullet.
      """
    When I invoke the "adrkeep" entrypoint with args "inspect 0010 --json"
    Then the command exits with code 1
    And JSON path "ok" equals boolean false
    And JSON path "diagnostics" has length 1
    And JSON path "diagnostics.0.code" equals string "ADR003"
    And JSON path "diagnostics.0.line_start" equals integer 1
    And JSON path "diagnostics.0.message" contains string "Status"

  Scenario: Inspect rejects path traversal targets outside records_dir with PATH_TRAVERSAL
    Given an isolated repository directory with file "Cargo.toml" containing:
      """
      [package]
      name = "dummy"
      """
    And file "docs/adr/0001-keep-records.md" containing:
      """
      ---
      status: accepted
      date: 2026-12-11
      ---

      # Keep Records
      """
    When I invoke the "adrkeep" entrypoint with args "inspect /etc/hostname --json"
    Then the command exits with code 2
    And JSON path "ok" equals boolean false
    And JSON path "diagnostics.0.code" equals string "PATH_TRAVERSAL"
    When I invoke the "adrkeep" entrypoint with args "inspect ../../Cargo.toml --json"
    Then the command exits with code 2
    And JSON path "ok" equals boolean false
    And JSON path "diagnostics.0.code" equals string "PATH_TRAVERSAL"

  Scenario: records_dir configured outside the repository is refused before any write
    Given an isolated repository directory with file ".adr.toml" containing:
      """
      records_dir = "../victim"
      """
    When I invoke the "adrkeep" entrypoint with args "index --json"
    Then the command exits with code 2
    And JSON path "ok" equals boolean false
    And JSON path "diagnostics.0.code" equals string "CONFIG_ERROR"
    And file "../victim/index.md" does not exist

  Scenario: --records-dir still overrides an unsafe records_dir stored in config
    Given an isolated repository directory with file ".adr.toml" containing:
      """
      records_dir = "../victim"
      """
    And file "docs/adr/0001-keep-records.md" containing:
      """
      ---
      status: accepted
      date: 2026-12-11
      ---

      # Keep Records
      """
    When I invoke the "adrkeep" entrypoint with args "--records-dir docs/adr list --json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
