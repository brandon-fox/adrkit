@m2
Feature: Drop-in pyadr and git-adr compatibility on legacy repos
  In order to migrate company repositories off pyadr without rewriting history
  As a platform engineer running Python 3.12+
  I want legacy pyadr and git-adr commands to honor existing .adr configs and MADR 2.1.2 files

  Scenario: Accepting a proposed legacy MADR 2.1.2 ADR via the pyadr shim
    Given an initialized git repository with branch "main"
    And a legacy ".adr" INI file configuring "records-dir = doc/decisions"
    And an accepted ADR "doc/decisions/0001-use-python.md" in MADR 2.1.2 format
    And a proposed ADR "doc/decisions/XXXX-replace-pyadr.md" in MADR 2.1.2 format
    When I invoke the binary as "pyadr" with args "accept"
    Then the command exits with code 0
    And file "doc/decisions/0002-replace-pyadr.md" exists
    And file "doc/decisions/XXXX-replace-pyadr.md" does not exist
    And file "doc/decisions/0002-replace-pyadr.md" preserves MADR 2.1.2 bullet metadata with status "accepted"

  Scenario: pyadr check-adr-repo allows XXXX drafts while git-adr pre-merge-checks blocks them
    Given a repository with a proposed ADR "docs/adr/XXXX-draft-decision.md"
    When I invoke the binary as "pyadr" with args "check-adr-repo"
    Then the command exits with code 0
    When I invoke the binary as "git-adr" with args "pre-merge-checks"
    Then the command exits with code 1
    And stderr or stdout reports rule "ADR006"

  Scenario: pyadr audit honors explicit --pre-merge flag for ADR006 blocking
    Given a repository with a proposed ADR "docs/adr/XXXX-draft-decision.md"
    When I invoke the binary as "pyadr" with args "audit --pre-merge"
    Then the command exits with code 1
    And stderr or stdout reports rule "ADR006"

  # Issue #53
  Scenario: accept XXXX promotes the lone draft like pyadr
    Given an isolated repository directory with file "docs/adr/XXXX-use-d.md" containing:
      """
      # Use D

      * Status: proposed
      * Date: 2026-01-01

      ## Context

      body-of-d
      """
    When I invoke the binary as "pyadr" with args "accept XXXX"
    Then the command exits with code 0
    And file "docs/adr/0001-use-d.md" exists
    And file "docs/adr/XXXX-use-d.md" does not exist

  # Issue #52
  Scenario: Accepting a v1 record leaves body bullets under a Setext heading untouched
    Given an isolated repository directory with file "docs/adr/0001-use-c.md" containing:
      """
      # Use C

      * Status: proposed
      * Date: 2026-01-01

      Context
      -------

      * Status: example in body
      """
    When I invoke the binary as "pyadr" with args "accept 0001"
    Then the command exits with code 0
    And the file "docs/adr/0001-use-c.md" contains "* Status: example in body"

  # Issue #51
  Scenario: Targeted sync-filename refuses to overwrite another ADR
    Given an isolated repository directory with file "docs/adr/XXXX-a.md" containing:
      """
      # B

      * Status: proposed
      * Date: 2026-01-01

      ## Context

      body-of-a
      """
    And file "docs/adr/XXXX-b.md" containing:
      """
      # A

      * Status: proposed
      * Date: 2026-01-01

      ## Context

      body-of-b
      """
    When I invoke the binary as "pyadr" with args "helper sync-filename docs/adr/XXXX-a.md"
    Then the command exits with non-zero code
    And the file "docs/adr/XXXX-b.md" contains "body-of-b"
    And the file "docs/adr/XXXX-a.md" contains "body-of-a"

  Scenario: pyadr and git-adr accept cleo global options before or after the command
    Given an initialized git repository with branch "main"
    When I invoke the binary as "pyadr" with args "init -n"
    Then the command exits with code 0
    And file "docs/adr/0000-record-architecture-decisions.md" exists
    When I invoke the binary as "pyadr" with args "-q -vvv new 'Use Postgres'"
    Then the command exits with code 0
    And file "docs/adr/XXXX-use-postgres.md" exists
    When I invoke the binary as "git-adr" with args "--no-ansi --ansi -v toc"
    Then the command exits with code 0
    When I invoke the binary as "pyadr" with args "check-adr-repo --no-interaction --quiet --verbose"
    Then the command exits with code 0

  Scenario: Global options after helper title text are not treated as title words
    Given an initialized git repository with branch "main"
    When I invoke the binary as "pyadr" with args "helper title-lowercase 'Use Postgres' --quiet -v"
    Then the command exits with code 0
    And stdout equals line "use postgres"
    When I invoke the binary as "pyadr" with args "helper title-slug Use Postgres -n --no-ansi"
    Then the command exits with code 0
    And stdout equals line "use-postgres"
