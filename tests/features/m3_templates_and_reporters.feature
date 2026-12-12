@m3
Feature: Milestone M3 3-tier sandboxed templates, code audits, and reporters
  In order to standardize architecture templates and catch dead globs, stale citations, and filename drift
  As a platform engineer and CI pipeline maintainer
  I want adrkeep propose --type, adrkeep templates, adrkeep audit --fix, and GitHub reporters to enforce team standards

  Scenario: 3-tier repo-local template override renders via propose and security-waiver enforces 180-day TTL
    Given an isolated repository directory
    When I invoke the "adrkeep" entrypoint with args "init --format v2 --json"
    Then the command exits with code 0
    When I invoke the "adrkeep" entrypoint with args "templates list --json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
    Given file "docs/adr/.templates/custom-rfc/schema.yaml" containing:
      """
      required_sections:
        - heading: Context
        - heading: Decision
        - heading: Consequences
        - heading: Rollback Plan
      """
    And file "docs/adr/.templates/custom-rfc/template.md.j2" containing:
      """
      ---
      status: {{ status }}
      date: {{ date }}
      archetype: custom-rfc
      ---

      # {{ title }}

      ## Context

      {{ context }}

      ## Decision

      {{ decision }}

      ## Consequences

      {{ consequences }}

      ## Rollback Plan

      Immediate revert via feature flag.
      """
    When I invoke the "adrkeep" entrypoint with args "propose 'Adopt QUIC' --type custom-rfc --json"
    Then the command exits with code 0
    And file "docs/adr/XXXX-adopt-quic.md" exists
    Given file "docs/adr/0002-tls-waiver.md" containing:
      """
      ---
      status: accepted
      date: 2026-01-01
      archetype: security-waiver
      review_after: 2026-12-01
      owners:
        - "@security-team"
      ---

      # TLS Waiver

      ## Context

      Temporary TLS exception.

      ## Decision

      Allow legacy cipher for 30 days.

      ## Consequences

      Must remove before expiry.

      ## Security Risk & Mitigations

      Isolated behind edge proxy.
      """
    When I run "adrkeep audit --format json"
    Then the command exits with code 1
    And findings include rule "ADR004" with exact line_start and rule "ADR004"

  Scenario: Repo scan detects ADR010 dead globs and ADR011 stale code references under GitHub reporter
    Given an initialized v2 repository
    And file "docs/adr/0001-legacy-auth.md" containing:
      """
      ---
      status: superseded
      date: 2025-10-01
      superseded_by: "0002"
      ---

      # Legacy Auth

      ## Context

      Old session auth.

      ## Decision

      Use static tokens.

      ## Consequences

      Replaced by OAuth2.
      """
    And file "docs/adr/0002-oauth2-auth.md" containing:
      """
      ---
      status: accepted
      date: 2026-01-10
      supersedes:
        - "0001"
      affects:
        - "does/not/exist/**"
      ---

      # OAuth2 Auth

      ## Context

      Modern API auth.

      ## Decision

      Require short-lived OAuth2 JWTs.

      ## Consequences

      Eliminates shared secrets.
      """
    And file "src/payments.rs" containing:
      """
      // Uses fallback described in ADR-0001
      pub fn charge() {}
      """
    When I run "adrkeep audit --format github"
    Then the command exits with code 0
    And stdout contains "::warning"
    And stdout contains "ADR010"
    And stdout contains "ADR011"
    When I run "adrkeep audit --deny-warnings --format github"
    Then the command exits with code 1

  Scenario: adrkeep audit --fix repairs ADR002 filename-slug drift cleanly
    Given an initialized v2 repository
    And file "docs/adr/0001-wrong-slug.md" containing:
      """
      ---
      status: accepted
      date: 2026-02-01
      ---

      # Use PostgreSQL Storage

      ## Context

      Need relational durability.

      ## Decision

      Adopt PostgreSQL 16.

      ## Consequences

      Standardized SQL operations.
      """
    When I run "adrkeep audit --format json"
    Then the command exits with code 1
    And findings contain "ADR002" for ADR "0001"
    When I run "adrkeep audit --fix --format json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
    And file "docs/adr/0001-use-postgresql-storage.md" exists
    And file "docs/adr/0001-wrong-slug.md" does not exist

  Scenario: Repo scan excludes openspec living specs and deltas from ADR011 stale citation warnings
    Given an initialized v2 repository
    And file "openspec/specs/lifecycle-graph/spec.md" containing:
      """
      # Lifecycle Graph Specification

      ## Purpose

      Tracks decision state transitions.

      ## Requirements

      ### Requirement: Citation safety

      Scenarios SHALL describe transitions without polluting source scans.

      #### Scenario: Hypothetical citation stays ignored
      - **WHEN** an archived scenario references ADR-9999
      - **THEN** audit ignores living spec documentation
      """
    When I run "adrkeep audit --deny-warnings --format json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
