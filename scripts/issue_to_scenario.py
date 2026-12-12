#!/usr/bin/env python3
"""Turn a "Behavior scenario (Gherkin)" issue into a pending feature test.

Usage (from the repo root):
  gh api repos/brandon-fox/adrkeep/issues/N | python scripts/issue_to_scenario.py N

Reads the issue JSON on stdin, checks the scenario with
the official Gherkin parser, tags every scenario `@pending @issue-N`, and
appends it to the chosen file in tests/features/ (or creates
tests/features/issue_N.feature). `@pending` scenarios run as strict xfail
(tests/bdd/conftest.py): CI stays green while steps or behavior are missing,
and fails once the scenario passes so the tag gets removed. Run it from the
repo root with the tests/bdd requirements installed (ADR-0009).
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
NO_RESPONSE = "_No response_"


def form_sections(body: str) -> dict[str, str]:
    """Split an issue-form body into {heading: value}."""
    sections: dict[str, str] = {}
    for chunk in re.split(r"^### ", body.replace("\r\n", "\n"), flags=re.M)[1:]:
        heading, _, value = chunk.partition("\n")
        sections[heading.strip()] = value.strip()
    return sections


def scenario_text(raw: str) -> str:
    fenced = re.search(r"```(?:gherkin)?\n(.*?)\n```", raw, flags=re.S)
    text = (fenced.group(1) if fenced else raw).strip("\n")
    if not text or text == NO_RESPONSE:
        raise SystemExit("issue has no scenario")
    if re.search(r"^\s*Feature:", text, flags=re.M):
        raise SystemExit("scenario must not contain a Feature: line")
    if re.search(r"^\s*Rule:", text, flags=re.M):
        raise SystemExit("scenario must not contain a Rule: line")
    return text


def tagged(text: str, number: int) -> str:
    """Re-indent to two spaces under a Feature and tag each scenario."""
    lines = text.splitlines()
    indent = min(len(line) - len(line.lstrip()) for line in lines if line.strip())
    out = []
    for line in lines:
        body = line[indent:] if line.strip() else ""
        header = re.match(r"(\s*)(Scenario|Scenario Outline|Example):", body)
        if header:
            out.append(f"  {header.group(1)}@pending @issue-{number}")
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


def build(issue: dict, number: int) -> tuple[Path, str, int]:
    """Return (target file, its new text, scenarios added); writes nothing."""
    sections = form_sections(issue.get("body") or "")
    block = tagged(scenario_text(sections.get("Scenario", "")), number)

    name = sections.get("Feature file", "").strip().strip("`")
    if name and name != NO_RESPONSE:
        # Pick from the files on disk so issue text never becomes a path.
        known = {p.name: p for p in FEATURES.glob("*.feature")}
        if name not in known:
            raise SystemExit(f"not an existing file in {FEATURES}/: {name}")
        target = known[name]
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
    args = ap.parse_args()
    issue = json.load(sys.stdin)
    if issue.get("number") != args.number:
        raise SystemExit(f"stdin holds issue #{issue.get('number')}, not #{args.number}")

    target, new_text, added = build(issue, args.number)
    target.write_text(new_text, encoding="utf-8")
    print(f"added {added} pending scenario(s) to {target}")
    print("Next: see what each pending scenario still needs (first missing step or failing check):")
    print("  python -m pytest tests/bdd --runxfail --tb=line -q")
    return 0


if __name__ == "__main__":
    sys.exit(main())
