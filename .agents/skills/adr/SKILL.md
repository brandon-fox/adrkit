---
name: adr
description: Architecture Decision Record workflow using `adrkeep` offline CLI and stdio MCP.
---

# `adrkeep` Repository ADR Skill

1. Run `adrkeep capabilities --json` before modifying architectural components so available commands, audit rules, and JSON contracts are known.
2. Inspect scoped architectural constraints via `adrkeep context <paths...> --json` or `adrkeep context --diff <base> --json` (or MCP tool `adr_context_for_paths`) and **never** apply decisions marked `rejected`, `deprecated`, or `superseded` in `do_not_follow`.
3. Never run interactive commands without `--non-interactive` or `--json` when operating headlessly.
4. Before finalizing architectural changes, verify governance and schema contracts pass `adrkeep audit --pre-merge --deny-warnings --format json` and `cargo test --workspace`.
5. **Boundary with OpenSpec (`.agents/skills/openspec-*/SKILL.md`):** Use `adrkeep propose` (`docs/adr/`) for cross-cutting architectural decisions, trade-offs, and reversals; use `/openspec-propose` -> `/openspec-apply-change` -> `/openspec-archive-change` (`openspec/`) for subsystem behavioral specs and change deltas. Customize OpenSpec guidance only in `openspec/config.yaml`, never by editing generated `openspec-*` skill files.
6. **Lifecycle commands only.** Create and change ADRs with `adrkeep propose`, `accept`, `reject`, `deprecate`, `supersede`, `index` and `sync`. Never hand-edit `docs/adr/index.md` (run `index`), never hand-number a record, and never edit an accepted ADR in place: replace it with `supersede`. A `proposed` draft's body and frontmatter may be revised by hand until it is accepted; do not hand-edit `status` or the filename.
7. **Acceptance is the maintainer's call.** Run `accept`, `reject`, `deprecate` or `supersede` only when the user explicitly asks. A failing `ADR006` (proposed ADR on a protected branch) is not a reason to accept: leave the ADR `proposed`, report it, and let the user decide. When an ADR has dated kill criteria, set `review_after` to the earliest date.
