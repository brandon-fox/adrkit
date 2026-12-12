---
name: file-issue
description: File a GitHub issue for adrkeep work that is deferred, paused or out of scope, in the repo's standard shape with kill criteria. Use when work should be captured instead of built, or when asked to file, propose or open an issue.
---

# File an issue (`adrkeep`)

Capture deferred work as an issue instead of building it. Propose the issue first; file it only after the maintainer agrees.

1. **Search first.** Look for an open or closed issue covering the same work (`gh api -X GET search/issues -f q='repo:brandon-fox/adrkeep <terms>'`). Extend an open match instead of filing a duplicate. If the match is closed but the work is still wanted, reopen it or file a new issue that links the closed one, so the work stays visible in open-work tracking.
2. **Verify before claiming.** Reproduce a bug or check a doc claim before writing it down. Mark anything unchecked with an inline `VERIFY:` line and say how to check it.
3. **Write the body in this order**, short and concrete:
   - `## Goal`: the outcome in one or two sentences. State "Filing only, nothing built" when that is true, and any gate (for example "do not start before ...").
   - Related issues and PRs as `#n` links.
   - `## What it takes`: a checklist of concrete steps naming files and commands. For behavior changes, list the OpenSpec delta and `.feature` scenario first (SDD -> BDD -> TDD, see `AGENTS.md`).
   - `## Effort`: XS / S / M / L / XL plus a one-line reason.
   - `## Acceptance`: checkboxes a reviewer can test.
   - `## Kill criteria (maintainer judges)`: a dated condition that closes or drops the work.
   - Sources: link the docs or runs behind any external fact.
4. **Label it** with one `type:*`, one `priority:*` and the matching `area:*` labels. Labels are defined in `.github/labels.yml`; never invent new ones. Add `blocked` when the issue is gated.
5. **After filing**, report the issue number and link, and cross-link related issues by editing their bodies or the new one.
