#!/usr/bin/env python3
"""Fail when the PyPI long description (README.md) holds a link PyPI cannot resolve.

PyPI renders README.md with no repository base, so a relative link such as
`./docs/getting-started/index.md` resolves to https://pypi.org/project/adrkeep/docs/...
and 404s. Every link and image in the README MUST be absolute (or an in-page `#anchor`).

Usage: check_pypi_readme.py <README.md | built.whl>
A wheel is checked through the description in its METADATA, which is what PyPI renders.
"""

from __future__ import annotations

import re
import sys
import zipfile
from email.parser import Parser
from pathlib import Path

# Inline links/images `](target)`, reference definitions `[x]: target`, and HTML href/src.
_TARGETS = re.compile(
    r"\]\(\s*<?([^)\s>]+)"
    r"|^\s{0,3}\[[^\]]+\]:\s*<?(\S+?)>?(?:\s|$)"
    r"|\b(?:href|src)\s*=\s*[\"']([^\"']+)[\"']",
    re.MULTILINE,
)
_ABSOLUTE = re.compile(r"^(?:[a-zA-Z][a-zA-Z0-9+.-]*:|#)")
_FENCE = re.compile(r"^\s{0,3}(```|~~~)")


def _strip_code(text: str) -> str:
    """Drop fenced code blocks and inline code spans; links in code are not rendered."""
    out, in_fence = [], False
    for line in text.splitlines():
        if _FENCE.match(line):
            in_fence = not in_fence
            continue
        if not in_fence:
            out.append(re.sub(r"`[^`]*`", "", line))
    return "\n".join(out)


def relative_links(markdown: str) -> list[str]:
    found = []
    for match in _TARGETS.finditer(_strip_code(markdown)):
        target = next(g for g in match.groups() if g is not None)
        if not _ABSOLUTE.match(target):
            found.append(target)
    return found


def description_of(path: Path) -> str:
    if path.suffix == ".whl":
        with zipfile.ZipFile(path) as zf:
            (name,) = [n for n in zf.namelist() if n.endswith(".dist-info/METADATA")]
            message = Parser().parsestr(zf.read(name).decode("utf-8"))
        return message.get_payload() or message.get("Description", "")
    return path.read_text(encoding="utf-8")


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    path = Path(sys.argv[1])
    bad = relative_links(description_of(path))
    if bad:
        print(f"{path.name}: {len(bad)} relative link(s) will 404 on PyPI:", file=sys.stderr)
        for target in bad:
            print(f"  {target}", file=sys.stderr)
        print("Use absolute https://github.com/brandon-fox/adrkeep/blob/main/... URLs.", file=sys.stderr)
        return 1
    print(f"{path.name}: all README links are absolute")
    return 0


if __name__ == "__main__":
    sys.exit(main())
