#!/usr/bin/env python3
"""Report feature-test line coverage next to all-tests coverage, and enforce a floor.

Usage: coverage_summary.py FEATURES_JSON ALL_JSON FLOOR_FILE

The JSON files come from `cargo llvm-cov report --json --summary-only`. Markdown
goes to stdout (CI appends it to the job summary). Exits 1 when feature
coverage falls below the percentage in FLOOR_FILE (ADR-0009). Raise the floor
by hand when coverage rises; never lower it to make CI pass.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path


def workspace_file(arg: str) -> Path:
    """Resolve a report path and refuse anything outside the current workspace."""
    root = Path.cwd().resolve()
    path = (root / arg).resolve()
    if not path.is_relative_to(root) or not path.is_file():
        raise SystemExit(f"not a file inside the workspace: {arg}")
    return path


def load(path: Path) -> tuple[float, dict[str, tuple[int, int]]]:
    data = json.loads(path.read_text(encoding="utf-8"))["data"][0]
    files = {}
    for entry in data["files"]:
        name = entry["filename"].replace("\\", "/").split("/crates/", 1)[-1]
        lines = entry["summary"]["lines"]
        files[name] = (lines["covered"], lines["count"])
    return data["totals"]["lines"]["percent"], files


def pct(covered: int, count: int) -> str:
    return f"{100 * covered / count:.1f}%" if count else "-"


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__, file=sys.stderr)
        return 2
    feat_total, feat = load(workspace_file(sys.argv[1]))
    all_total, every = load(workspace_file(sys.argv[2]))
    floor = float(workspace_file(sys.argv[3]).read_text(encoding="utf-8").split()[0])

    ok = feat_total >= floor
    print("## Line coverage\n")
    print("| Suite | Lines |\n|---|---|")
    print(f"| Feature tests (`tests/bdd`, black box) | {feat_total:.2f}% |")
    print(f"| All tests (uploaded to Codacy) | {all_total:.2f}% |")
    verdict = "ok" if ok else "**below floor: failing**"
    print(f"\nFeature floor: {floor:.2f}% ({verdict}).\n")
    print("<details><summary>Per file, least feature-covered first</summary>\n")
    print("| File | Features | All tests |\n|---|---|---|")
    for name in sorted(every, key=lambda n: (feat.get(n, (0, 1))[0] / max(feat.get(n, (0, 1))[1], 1), n)):
        print(f"| `{name}` | {pct(*feat.get(name, (0, every[name][1])))} | {pct(*every[name])} |")
    print("\n</details>")
    if not ok:
        print(f"feature coverage {feat_total:.2f}% is below the floor {floor:.2f}%", file=sys.stderr)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
