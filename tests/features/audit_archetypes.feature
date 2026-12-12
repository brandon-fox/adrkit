@m3
Feature: Archetype schema enforcement, waiver expiry, and legacy grandfathering
  In order to enforce architectural governance progressively across old and new repos
  As a security and platform lead
  I want new archetypes strictly validated while historical ADRs are grandfathered

  Scenario: Security waiver fails ADR004 when TTL exceeds 180 days and ADR008 when expired
    Given an initialized v2 repository
    And a security-waiver ADR "0050" dated "2025-01-01" with "review_after: 2025-03-01" and no "Security Risk & Mitigations" heading
    When I run "adrkeep audit --format sarif"
    Then the command exits with code 1
    And the output validates against SARIF v2.1.0
    And findings include rule "ADR004" with exact line_start and rule "ADR008"

  Scenario: Grandfathering suppresses ADR004/ADR005 on historical records below watermark
    Given an initialized repository with "enforce_strict_after_id = 45" in ".adr.toml"
    And a legacy MADR 2.1.2 ADR "0010" lacking YAML frontmatter and modern headings
    And a new Format v2 ADR "0046" containing "TBD" in Decision
    When I run "adrkeep audit --format json"
    Then the command exits with code 1
    And findings contain "ADR005" for ADR "0046"
    And no active error findings are emitted for ADR "0010"
