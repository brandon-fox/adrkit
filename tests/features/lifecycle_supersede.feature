@m2
Feature: Atomic bidirectional supersession and DAG integrity
  In order to maintain a truthful decision history
  As an architect
  I want supersede to update both records atomically and reject invalid graphs

  Scenario: Superseding an accepted ADR updates both files and index.md
    Given an initialized v2 repository
    And an accepted ADR "0001" titled "Use synchronous payment retries"
    And an accepted ADR "0002" titled "Use idempotency keys with async backoff"
    When I run "adrkeep supersede 0001 0002 --json"
    Then the command exits with code 0
    And JSON field "ok" is true
    And ADR "0001" has status "superseded" and frontmatter "superseded_by" equal to "0002"
    And ADR "0002" has status "accepted" and frontmatter "supersedes" containing "0001"
    And "docs/adr/index.md" lists "0001" under "Superseded Records"

  Scenario: Rejecting cyclic supersession graphs without mutating disk
    Given an initialized v2 repository
    And an accepted ADR "0001" superseding "0002"
    When I run "adrkeep supersede 0001 0002"
    Then the command exits with non-zero code
    And ADR "0001" remains "accepted" on disk
