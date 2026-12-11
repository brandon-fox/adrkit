@m0
Feature: Milestone M0 agent-native discovery, config resolution, and multi-call dispatch
  In order to verify SDD contracts and portable CLI routing before building M1-M4
  As an autonomous coding agent and platform engineer
  I want capabilities discovery, legacy .adr INI config parsing, embedded schemas, and multi-call dispatch to work offline

  Scenario: Capabilities discovery resolves .adr.toml in non-interactive JSON mode
    Given an isolated repository directory with file ".adr.toml" containing:
      """
      records_dir = "docs/adr"
      default_archetype = "default"
      id_strategy = "draft-xxxx"
      """
    When I invoke the "adr" entrypoint with args "capabilities --json"
    Then the command exits with code 0
    And JSON path "schema_version" equals string "1.0"
    And JSON path "ok" equals boolean true
    And JSON path "data.binary_name" equals string "adrkit"
    And JSON path "data.invoked_as" equals string "adr"
    And JSON path "data.resolved_config.records_dir" equals string "docs/adr"
    And JSON path "data.resolved_config.config_source" equals string "toml"

  Scenario: Legacy pyadr .adr INI configuration resolves cleanly via adr config
    Given an isolated repository directory with file ".adr" containing:
      """
      [adr]
      records-dir = doc/decisions
      """
    When I invoke the "adr" entrypoint with args "config --json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
    And JSON path "data.records_dir" equals string "doc/decisions"
    And JSON path "data.config_source" equals string "legacy_ini"

  Scenario: Multi-call symlink dispatch identifies pyadr and git-adr personas
    Given an isolated repository directory
    When I invoke a symlink named "pyadr" with args "capabilities --json"
    Then the command exits with code 0
    And JSON path "data.invoked_as" equals string "pyadr"
    When I invoke a symlink named "git-adr" with args "capabilities --json"
    Then the command exits with code 0
    And JSON path "data.invoked_as" equals string "git-adr"

  Scenario: Embedded Draft 2020-12 schemas are served offline via adr schema
    Given an isolated repository directory
    When I invoke the "adr" entrypoint with args "schema envelope --json"
    Then the command exits with code 0
    And JSON path "ok" equals boolean true
    And JSON path "data.title" equals string "AdrCliJsonEnvelope"
    When I invoke the "adr" entrypoint with args "schema frontmatter --json"
    Then the command exits with code 0
    And JSON path "data.title" equals string "ADRFormatV2Frontmatter"
