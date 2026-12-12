## Why

A bot-review sweep of merged PRs, re-checked against `main`, reproduced three v0.1-core bugs:
targeted `sync` deletes an unselected ADR (#51), `accept` on a v1 record rewrites body bullets
under a Setext heading (#52), and `accept XXXX` cannot find the lone draft that pyadr users
accept that way (#53).

## What Changes

- `sync` / `helper sync-filename` refuse to overwrite a file that is not itself being renamed away.
- The v1 header region ends at the first section heading the Markdown reader sees (ATX or Setext, never inside a fence).
- `accept XXXX` / `reject XXXX` resolve the lone `XXXX-*` draft, or fail `AMBIGUOUS_PROPOSED_ADR`.

## Impact

- Affected specs: `lifecycle-graph`, `dual-parser`.
- No schema or CLI surface change.
