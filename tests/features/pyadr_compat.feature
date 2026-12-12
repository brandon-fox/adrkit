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
