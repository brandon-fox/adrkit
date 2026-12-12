# Agent-Native CLI & Built-In MCP Server

Coding agents are a first-class persona in `adrkeep` (`ADR-0003`). Every command supports machine-readable output, automatic non-interactive safeguards, and zero-network stdio MCP tooling.

!!! warning "Experimental"
    The `--json` envelope (section 1) and non-interactive mode (section 2) are part of the v0.1 contract. Everything else on this page (`capabilities`, `schema`, `context`, `init --agents` / `--mcp`, and `mcp`) is experimental: shipped, but outside semver and may change between releases ([ADR-0008](../adr/0008-scope-v0-1-to-the-pyadr-replacement-core.md)).

## 1. Universal `--json` Envelope

Passing `--json` wraps every response—including errors—in [`cli-envelope.schema.json`](https://github.com/brandon-fox/adrkeep/blob/main/schemas/cli-envelope.schema.json):

```json
{
  "schema_version": "1.0",
  "ok": true,
  "command": "capabilities",
  "exit_code": 0,
  "data": { "...": "..." },
  "diagnostics": []
}
```

When a command fails, `ok` is `false`, `exit_code` is non-zero (`1` or `2`), and `diagnostics` includes structured `code`, `severity`, `file_path`, `line_start`, `line_end`, and an actionable `remediation_hint` so agents can self-correct on the next step.

## 2. Automatic Non-Interactive Execution

Non-interactive mode activates automatically when **any** of these is true:

* `--non-interactive` is passed
* `stdin` is not a terminal
* `CI` is `1`, `true`, or `yes`
* `ADR_AGENT` is `1`, `true`, or `yes`

`adrkeep` never spawns `$EDITOR` or stalls waiting on interactive prompts.

## 3. Self-Discovery (`adrkeep capabilities` & `adrkeep schema`)

Agents should never guess flags, archetype fields, or JSON structures:

```bash
# Discover active commands, ADR001-ADR011 catalog, and resolved config
adrkeep capabilities --json

# Print embedded Draft 2020-12 JSON Schemas offline
adrkeep schema cli-envelope
adrkeep schema adr-frontmatter
adrkeep schema adr-record
adrkeep schema lifecycle-result
adrkeep schema audit-report
adrkeep schema capabilities
adrkeep schema context-bundle
```

## 4. Non-Interactive Proposal Creation (`--from-json`)

Write a JSON draft file and propose without an interactive editor:

```json
{
  "title": "Use ChaCha20-Poly1305 for Token Encryption",
  "archetype": "default",
  "owners": ["@security-team"],
  "affects": ["crates/auth/**"],
  "context": "Need fast authenticated encryption without AES-NI hardware.",
  "decision": "Adopt ChaCha20-Poly1305 via pure-Rust primitives.",
  "consequences": "Consistent constant-time throughput across ARM and x86."
}
```

```bash
adrkeep propose --from-json draft.json --json
```

---

## 5. Scoped Context & Negative Guardrails (`adrkeep context`)

Instead of stuffing every file in `docs/adr/` into an agent's context window, query only the decisions affecting touched paths or a git diff:

```bash
# Scope by repository-relative paths
adrkeep context crates/auth/token.rs --token-budget 1200 --json

# Scope by branch diff + uncommitted/untracked working-tree changes
adrkeep context --diff origin/main --json
```

* **`active_decisions`:** Only `accepted` ADRs matching `affects:` globs or explicit `ADR-NNNN` source citations (plus active successors reached by walking `superseded_by`).
* **`do_not_follow` (Invariant `I6`):** Matched `superseded`, `rejected`, or `deprecated` ADRs are strictly quarantined out of `active_decisions` into `do_not_follow` with explicit guardrail notices.
* **Token budgeting:** Deterministic serialization-based token budget enforcement (`--token-budget`, minimum `100`, default `2000`) compacts fields and sets `"truncated": true` when trimmed.

---

## 6. Agent & MCP Workspace Bootstrap (`adrkeep init --agents`)

Bootstrap repository agent instructions idempotently with a single command:

```bash
# Writes .agents/skills/adr/SKILL.md, updates AGENTS.md safely, and merges .mcp.json
adrkeep init --agents

# Or only merge `adrkeep` into `.mcp.json` while preserving other servers
adrkeep init --mcp
```

`AGENTS.md` updates replace only the bounded `<!-- adrkeep:agents:start -->` … `<!-- adrkeep:agents:end -->` block, leaving custom repository rules intact.

---

## 7. Built-In Stdio MCP Server (`adrkeep mcp`)

`adrkeep mcp` runs a newline-delimited JSON-RPC 2.0 Model Context Protocol server over `stdin`/`stdout` with zero HTTP/async dependencies (`crates/adrkeep-mcp`).

### Client Configuration (`.mcp.json`)

```json
{
  "mcpServers": {
    "adrkeep": {
      "command": "adrkeep",
      "args": ["mcp"]
    }
  }
}
```

Or target a specific repository root: `"args": ["--repo-root", "/path/to/repo", "mcp"]`.

### Exposed MCP Tools (12 Ready)

| Tool Name | Status | Purpose |
| :--- | :--- | :--- |
| `adr_capabilities` | **Ready** | Return active commands, `ADR001`–`ADR011` catalog, and resolved config |
| `adr_get` | **Ready** | Parse and return a single `AdrRecord` by ID, stem, slug, or path |
| `adr_list` | **Ready** | List parsed ADR records (optional `status` filter) |
| `adr_list_templates` | **Ready** | List resolved 3-tier archetypes and `schema.yaml` requirements |
| `adr_propose` | **Ready** | Create a new `proposed` ADR draft (`XXXX-slug.md` or sequential) |
| `adr_accept` | **Ready** | Promote a proposed ADR to `accepted` with a sequential ID |
| `adr_reject` | **Ready** | Promote a proposed ADR to `rejected` with a sequential ID |
| `adr_deprecate` | **Ready** | Deprecate an `accepted` ADR with optional reason |
| `adr_supersede` | **Ready** | Atomically supersede an ADR with DAG validation (`accept` flag optional) |
| `adr_audit` | **Ready** | Run `ADR001`–`ADR011` audit (`pre_merge`, `compat_pyadr`, `fix`) |
| `adr_context_for_paths` | **Ready** | Token-budgeted active ADRs and `do_not_follow` guardrails (`adrkeep context`) |
| `adr_search` | **Ready** | Offline ranked search across ADR IDs, titles, tags, `affects:` globs, and Markdown bodies |

### MCP Resources & URI Templates

* **Static Resource:** `adr://index` (`text/markdown`) — Generated index preview across all status buckets.
* **URI Template:** `adr://record/{id}` (`text/markdown`) — Raw Markdown record resolved by numeric ID, slug, or path.
* **URI Template:** `adr://schema/{archetype}` (`application/json`) — Resolved 3-tier `schema.yaml` contract.

### MCP Prompts

* **`check_architectural_compliance`** (`paths`, `diff_base` optional): Embeds active decisions and `do_not_follow` guardrails into a compliance review prompt.
* **`draft_adr_for_diff`** (`diff_base`, `title` optional): Collects changed paths and available archetypes to guide drafting via `adr_propose`.

### Sample JSON-RPC Session

```bash
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"adr_context_for_paths","arguments":{"paths":["crates/adrkeep-core/src/lib.rs"]}}}' \
  | adrkeep mcp
```

Note that `notifications/initialized` has no `id`, so `adrkeep mcp` correctly emits no response line per JSON-RPC 2.0. Domain errors inside `tools/call` return `isError: true` with text guidance rather than crashing the transport session.
