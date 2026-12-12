#!/usr/bin/env python3
"""Add a Gherkin issue's scenarios to tests/features/ as pending, traced tests.

Deterministic helper for the scenario-from-issue skill
(.agents/skills/scenario-from-issue/SKILL.md). The skill chooses the
capability, writes the OpenSpec change, and picks the feature file; this
script only validates and writes:

  gh api repos/brandon-fox/adrkeep/issues/N \
    | python scripts/pending_scenario.py N --req CAPABILITY/REQUIREMENT-SLUG \
        [--feature EXISTING.feature]

It reads the issue JSON on stdin, checks the scenario with the official
Gherkin parser, tags every scenario `@pending @issue-N @req:CAP/SLUG`, and
appends to the named file in tests/features/ (or creates issue_N.feature).
--req must name a `### Requirement:` in openspec/specs/ or in an open change
under openspec/changes/. `@pending` runs as strict xfail
(tests/bdd/conftest.py) until the steps and behavior exist (ADR-0009).
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

from gherkin.errors import CompositeParserException
from gherkin.parser import Parser

FEATURES = Path("tests/features")
OPENSPEC = Path("openspec")
REQ = re.compile(r"^[a-z0-9-]+/[a-z0-9-]+$")
NO_RESPONSE = "_No response_"


def form_sections(body: str) -> dict[str, str]:
    """Split an issue-form body into {heading: value}."""
    sections: dict[str, str] = {}
    for chunk in re.split(r"^### ", body.replace("\r\n", "\n"), flags=re.MULTILINE)[1:]:
        heading, _, value = chunk.partition("\n")
        sections[heading.strip()] = value.strip()
    return sections


def scenario_text(raw: str) -> str:
    fenced = re.search(r"```(?:gherkin)?\n(.*?)\n```", raw, flags=re.DOTALL)
    text = (fenced.group(1) if fenced else raw).strip("\n")
    if not text or text == NO_RESPONSE:
        raise SystemExit("issue has no scenario")
    if re.search(r"^\s*Feature:", text, flags=re.MULTILINE):
        raise SystemExit("scenario must not contain a Feature: line")
    if re.search(r"^\s*Rule:", text, flags=re.MULTILINE):
        raise SystemExit("scenario must not contain a Rule: line")
    return text


def slug(heading: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", heading.lower()).strip("-")


def known_requirements() -> set[str]:
    """CAP/SLUG for every requirement in the main specs and open changes."""
    specs = list(OPENSPEC.glob("specs/*/spec.md"))
    # One level under changes/, so archived changes (changes/archive/<name>/...) never match.
    specs += OPENSPEC.glob("changes/*/specs/*/spec.md")
    found = set()
    for spec in specs:
        for line in spec.read_text(encoding="utf-8").splitlines():
            if line.startswith("### Requirement:"):
                found.add(f"{spec.parent.name}/{slug(line.removeprefix('### Requirement:'))}")
    return found


def tagged(text: str, number: int, req: str) -> str:
    """Re-indent to two spaces under a Feature and tag each scenario."""
    lines = text.splitlines()
    indent = min(len(line) - len(line.lstrip()) for line in lines if line.strip())
    out = []
    for line in lines:
        body = line[indent:] if line.strip() else ""
        header = re.match(r"(\s*)(Scenario|Scenario Outline|Example):", body)
        if header:
            out.append(f"  {header.group(1)}@pending @issue-{number} @req:{req}")
        out.append(f"  {body}".rstrip())
    return "\n".join(out) + "\n"


def check(feature_text: str, *, all_pending: bool = False) -> int:
    try:
        doc = Parser().parse(feature_text)
    except CompositeParserException as err:
        raise SystemExit(f"not valid Gherkin:\n{err}") from None
    scenarios = [c["scenario"] for c in doc["feature"]["children"] if "scenario" in c]
    if not scenarios:
        raise SystemExit("no Scenario found")
    if all_pending and any(
        "@pending" not in {t["name"] for t in s["tags"]} for s in scenarios
    ):
        raise SystemExit("a scenario was not tagged @pending")
    names = [s["name"] for s in scenarios]
    dupes = sorted({n for n in names if names.count(n) > 1})
    if dupes:
        raise SystemExit(f"duplicate scenario name(s): {', '.join(dupes)}")
    return len(scenarios)


def build(issue: dict, number: int, req: str, feature: str | None) -> tuple[Path, str, int]:
    """Return (target file, its new text, scenarios added); writes nothing."""
    if not REQ.match(req) or req not in known_requirements():
        raise SystemExit(f"--req {req}: no such requirement in openspec/specs or an open change")
    sections = form_sections(issue.get("body") or "")
    block = tagged(scenario_text(sections.get("Scenario", "")), number, req)

    if feature:
        # Pick from the files on disk so no argument becomes a path.
        known = {p.name: p for p in FEATURES.glob("*.feature")}
        if feature not in known:
            raise SystemExit(f"not an existing file in {FEATURES}/: {feature}")
        target = known[feature]
        existing = target.read_text(encoding="utf-8")
        if f"@issue-{number}" in existing:
            raise SystemExit(f"issue #{number} is already in {target}")
        new_text = existing.rstrip("\n") + "\n\n" + block
    else:
        target = FEATURES / f"issue_{number}.feature"
        if target.exists():
            raise SystemExit(f"{target} already exists")
        title = " ".join(str(issue.get("title", "")).split()) or f"Issue {number}"
        new_text = f"Feature: {title}\n  From issue #{number}.\n\n{block}"

    added = check("Feature: probe\n\n" + block, all_pending=True)
    check(new_text)
    return target, new_text, added


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("number", type=int, help="issue number; the issue JSON comes on stdin")
    ap.add_argument("--req", required=True, help="CAPABILITY/REQUIREMENT-SLUG the scenario verifies")
    ap.add_argument("--feature", help="existing file name in tests/features/; default issue_N.feature")
    args = ap.parse_args()
    issue = json.load(sys.stdin)
    if issue.get("number") != args.number:
        raise SystemExit(f"stdin holds issue #{issue.get('number')}, not #{args.number}")

    target, new_text, added = build(issue, args.number, args.req, args.feature)
    target.write_text(new_text, encoding="utf-8")
    print(f"added {added} pending scenario(s) to {target}")
    print("Next: see what each pending scenario still needs (first missing step or failing check):")
    print("  python -m pytest tests/bdd --runxfail --tb=line -q")
    return 0


if __name__ == "__main__":
    sys.exit(main())
