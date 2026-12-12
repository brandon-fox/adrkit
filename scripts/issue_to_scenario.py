#!/usr/bin/env python3
"""Turn a "Behavior scenario (Gherkin)" issue into a pending feature test.

Usage:
  python scripts/issue_to_scenario.py ISSUE_NUMBER [--repo OWNER/NAME]
  python scripts/issue_to_scenario.py ISSUE_NUMBER --issue-json FILE   # offline

Reads the issue (via `gh api`, or a saved JSON file), checks the scenario with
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
import shutil
import subprocess
import sys
from pathlib import Path

from gherkin.errors import CompositeParserException
from gherkin.parser import Parser

FEATURES = Path("tests/features")
FILE_NAME = re.compile(r"^[a-z0-9_]+\.feature$")
NO_RESPONSE = "_No response_"


def fetch_issue(number: int, repo: str) -> dict:
    gh = shutil.which("gh")
    if gh is None:
        raise SystemExit("gh not found; pass --issue-json instead")
    out = subprocess.run(
        [gh, "api", f"repos/{repo}/issues/{number}"],
        capture_output=True, text=True, check=True,
    )
    return json.loads(out.stdout)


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
    return text


def tagged(text: str, number: int) -> str:
    """Re-indent to two spaces under a Feature and tag each scenario."""
    lines = text.splitlines()
    indent = min(len(line) - len(line.lstrip()) for line in lines if line.strip())
    out = []
    for line in lines:
        body = line[indent:] if line.strip() else ""
        if re.match(r"(Scenario|Scenario Outline|Example):", body):
            out.append(f"  @pending @issue-{number}")
        out.append(f"  {body}".rstrip())
    return "\n".join(out) + "\n"


def check(feature_text: str) -> int:
    try:
        doc = Parser().parse(feature_text)
    except CompositeParserException as err:
        raise SystemExit(f"not valid Gherkin:\n{err}") from None
    scenarios = [c for c in doc["feature"]["children"] if "scenario" in c]
    if not scenarios:
        raise SystemExit("no Scenario found")
    return len(scenarios)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("number", type=int)
    ap.add_argument("--repo", default="brandon-fox/adrkeep")
    ap.add_argument("--issue-json", type=Path)
    args = ap.parse_args()

    if args.issue_json:
        root = Path.cwd().resolve()
        saved = (root / args.issue_json).resolve()
        if not saved.is_relative_to(root) or not saved.is_file():
            raise SystemExit(f"not a file inside the workspace: {args.issue_json}")
        issue = json.loads(saved.read_text(encoding="utf-8"))
    else:
        issue = fetch_issue(args.number, args.repo)
    sections = form_sections(issue.get("body") or "")
    block = tagged(scenario_text(sections.get("Scenario", "")), args.number)

    name = sections.get("Feature file", "").strip().strip("`")
    if name and name != NO_RESPONSE:
        name = Path(name).name
        if not FILE_NAME.match(name) or not (FEATURES / name).is_file():
            raise SystemExit(f"not an existing file in {FEATURES}/: {name}")
        target = FEATURES / name
        existing = target.read_text(encoding="utf-8")
        new_text = existing.rstrip("\n") + "\n\n" + block
    else:
        target = FEATURES / f"issue_{args.number}.feature"
        if target.exists():
            raise SystemExit(f"{target} already exists")
        title = " ".join(str(issue.get("title", "")).split()) or f"Issue {args.number}"
        new_text = f"Feature: {title}\n  From issue #{args.number}.\n\n{block}"

    check(new_text)
    added = check("Feature: probe\n\n" + block)
    target.write_text(new_text, encoding="utf-8")
    print(f"added {added} pending scenario(s) to {target}")
    print("Next: see what each pending scenario still needs (first missing step or failing check):")
    print("  python -m pytest tests/bdd --runxfail --tb=line -q")
    return 0


if __name__ == "__main__":
    sys.exit(main())
