"""The dev profile stays slim: it is what every test build compiles with.

Line tables keep backtraces readable; dropping dependency debuginfo cut a cold
test build from 25s to 20s and halved the target dir (and so the CI cache).
Run: python3 -m unittest discover tests/ci
"""

import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


class DevProfileTest(unittest.TestCase):
    def setUp(self):
        self.profile = tomllib.loads((ROOT / "Cargo.toml").read_text())["profile"]["dev"]

    def test_workspace_crates_keep_line_tables_only(self):
        self.assertEqual(self.profile["debug"], "line-tables-only")

    def test_dependencies_carry_no_debuginfo(self):
        self.assertIs(self.profile["package"]["*"]["debug"], False)


if __name__ == "__main__":
    unittest.main()
