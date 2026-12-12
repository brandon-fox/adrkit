@m4
Feature: Agent-native discovery, scoped negative guardrails, and stdio MCP
  In order to prevent AI coding agents from violating active or superseded decisions
  As an autonomous coding agent
  I want deterministic scoped JSON context, non-interactive drafting, and MCP tools

  Scenario: Scoped context returns accepted ADRs and warns against superseded ones
    Given an initialized v2 repository
    And an accepted ADR "0042" affecting "src/payments/**"
    And a superseded ADR "0012" affecting "src/payments/**" superseded by "0042"
    And a rejected ADR "0019" affecting "src/payments/**"
    When I run "adrkeep context src/payments/retry.py --json"
    Then the command exits with code 0
    And JSON "data.active_decisions" contains only ID "0042"
    And JSON "data.do_not_follow" contains IDs "0012" and "0019"

  Scenario: Built-in stdio MCP server handles initialize and adr_context_for_paths
    Given an initialized v2 repository with ADR "0042" affecting "src/payments/**"
    When I stream JSON-RPC "initialize" and "tools/call" for "adr_context_for_paths" to "adrkeep mcp"
    Then "adrkeep mcp" responds with valid JSON-RPC 2.0 results containing ADR "0042"
    And "adrkeep mcp" makes zero network requests
