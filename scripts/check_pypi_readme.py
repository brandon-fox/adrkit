#!/usr/bin/env python3
"""Fail when the PyPI long description (README.md) holds a link PyPI cannot resolve.

PyPI renders README.md with no repository base, so a relative link such as
`./docs/getting-started/index.md` resolves to https://pypi.org/project/adrkeep/docs/...
and 404s. Every link and image in the README MUST be absolute (or an in-page `#anchor`).

Usage: check_pypi_readme.py  (checks the repository README.md)
tests/wheel_smoke.py imports this module to check a built wheel's METADATA description,
which is what PyPI renders.
"""

from __future__ import annotations

import re
import sys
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
_FENCE = re.compile(r"^\s{0,3}(`{3,}|~{3,})")


def _strip_code(text: str) -> str:
    """Drop fenced code blocks and inline code spans; links in code are not rendered.

    A fence closes only on the same character repeated at least as many times (CommonMark),
    so a ```` block that shows a nested ``` example stays code until its own closer.
    """
    out: list[str] = []
    fence = ""
    for line in text.splitlines():
        match = _FENCE.match(line)
        if fence:
            closes = match and match.group(1)[0] == fence[0] and len(match.group(1)) >= len(fence)
            if closes and not line.strip().lstrip(fence[0]):
                fence = ""
            continue
        if match:
            fence = match.group(1)
            continue
        out.append(re.sub(r"`[^`]*`", "", line))
    return "\n".join(out)


def relative_links(markdown: str) -> list[str]:
    found = []
    for match in _TARGETS.finditer(_strip_code(markdown)):
        target = next(g for g in match.groups() if g is not None)
        if not _ABSOLUTE.match(target):
            found.append(target)
    return found


README = Path(__file__).resolve().parent.parent / "README.md"


def description_from_metadata(metadata_text: str) -> str:
    """Return the long description from a wheel METADATA file (what PyPI renders)."""
    message = Parser().parsestr(metadata_text)
    return message.get_payload() or message.get("Description", "")


def report(label: str, markdown: str) -> int:
    bad = relative_links(markdown)
    if bad:
        print(f"{label}: {len(bad)} relative link(s) will 404 on PyPI:", file=sys.stderr)
        for target in bad:
            print(f"  {target}", file=sys.stderr)
        print("Use absolute https://github.com/brandon-fox/adrkeep/blob/main/... URLs.", file=sys.stderr)
        return 1
    print(f"{label}: all README links are absolute")
    return 0


def main() -> int:
    return report("README.md", README.read_text(encoding="utf-8"))


if __name__ == "__main__":
    sys.exit(main())
