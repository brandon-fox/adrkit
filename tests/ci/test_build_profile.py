"""The dev profile stays slim: it is what every test build compiles with.

Line tables keep backtraces readable; dropping dependency debuginfo cut a cold
test build from 25s to 20s and halved the target dir (and so the CI cache).
Run: python3 -m unittest discover tests/ci
"""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


class DevProfileTest(unittest.TestCase):
    def setUp(self):
        self.manifest = (ROOT / "Cargo.toml").read_text()

    def section(self, header):
        """Body of one `[header]` table (python 3.10 has no tomllib, so no full parse)."""
        match = re.search(rf"^\[{re.escape(header)}\]\n((?:(?!\[).*\n?)*)", self.manifest, re.MULTILINE)
        self.assertIsNotNone(match, f"Cargo.toml has no [{header}]")
        return match.group(1)

    def test_workspace_crates_keep_line_tables_only(self):
        self.assertRegex(self.section("profile.dev"), r'(?m)^debug = "line-tables-only"$')

    def test_dependencies_carry_no_debuginfo(self):
        self.assertRegex(self.section('profile.dev.package."*"'), r"(?m)^debug = false$")


if __name__ == "__main__":
    unittest.main()
