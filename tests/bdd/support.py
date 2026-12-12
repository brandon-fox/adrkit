"""Shared state and helpers for the feature steps.

Everything here talks to adrkeep through its command line, never through
its Rust internals, so the scenarios test what users actually run.
"""

from __future__ import annotations

import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

import parse

REPO_ROOT = Path(__file__).resolve().parents[2]
EXE_SUFFIX = ".exe" if sys.platform == "win32" else ""
GIT = shutil.which("git") or "git"


def adrkeep_bin() -> Path:
    """The binary under test: $ADRKEEP_BIN, else <cargo target>/debug/adrkeep."""
    if os.environ.get("ADRKEEP_BIN"):
        return Path(os.environ["ADRKEEP_BIN"]).resolve()
    target = Path(os.environ.get("CARGO_TARGET_DIR", REPO_ROOT / "target"))
    return (target / "debug" / f"adrkeep{EXE_SUFFIX}").resolve()


@parse.with_pattern(r'"[^"]*"')
def _quoted(text: str) -> str:
    return text[1:-1]


# `{name:q}` in a step pattern matches one "double-quoted" value.
TYPES = {"q": _quoted}


@dataclass
class Result:
    exit_code: int
    stdout: str
    stderr: str

    def json(self):
        try:
            return json.loads(self.stdout)
        except json.JSONDecodeError as err:
            raise AssertionError(
                f"expected JSON on stdout ({err})\nstdout:\n{self.stdout}\nstderr:\n{self.stderr}"
            ) from None

    def __str__(self) -> str:
        return f"exit={self.exit_code}\nstdout:\n{self.stdout}\nstderr:\n{self.stderr}"


@dataclass
class World:
    """Per-scenario state: one scratch repository and the last command's result."""

    _repo: Path | None = None
    last: Result | None = None
    _scratch: list[Path] = field(default_factory=list)

    def new_dir(self) -> Path:
        path = Path(tempfile.mkdtemp(prefix="adrkeep-bdd-"))
        self._scratch.append(path)
        return path

    def fresh_repo(self) -> Path:
        self._repo = self.new_dir()
        return self._repo

    @property
    def repo(self) -> Path:
        if self._repo is None:
            self.fresh_repo()
        return self._repo

    def cleanup(self) -> None:
        for path in self._scratch:
            shutil.rmtree(path, ignore_errors=True)

    def write(self, rel: str, content: str) -> None:
        target = self.repo / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        if content.startswith("\n"):
            content = content[1:]
        target.write_bytes(content.encode("utf-8"))

    def read(self, rel: str) -> str:
        return (self.repo / rel).read_text(encoding="utf-8")

    def run(
        self,
        args: list[str],
        *,
        persona: str | None = "adrkeep",
        exe: Path | None = None,
        stdin: str | None = None,
        env: dict[str, str] | None = None,
    ) -> Result:
        """Run adrkeep in the scratch repo and remember the result."""
        full_env = dict(os.environ)
        full_env.pop("ADRKEEP_INVOKED_AS", None)
        if persona is not None:
            full_env["ADRKEEP_INVOKED_AS"] = persona
        full_env.update(env or {})
        proc = subprocess.run(
            [str(exe or adrkeep_bin()), *args],
            cwd=self.repo,
            env=full_env,
            input=stdin,
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=False,
        )
        self.last = Result(proc.returncode, proc.stdout, proc.stderr)
        return self.last

    def run_as(self, name: str, args: list[str]) -> Result:
        """Run through a link named `name`, the way pyadr and git-adr users invoke it."""
        link = self.new_dir() / f"{name}{EXE_SUFFIX}"
        try:
            link.symlink_to(adrkeep_bin())
        except OSError:  # Windows without symlink rights
            shutil.copy2(adrkeep_bin(), link)
        return self.run(args, persona=None, exe=link)

    def inspect(self, target: str) -> dict:
        """Parsed ADR record from `adrkeep inspect --json`."""
        res = self.run(["inspect", target, "--json"])
        assert res.exit_code == 0, f"inspect {target} failed\n{res}"
        return res.json()["data"]

    def slug(self, title: str) -> str:
        proc = subprocess.run(
            [str(adrkeep_bin()), "helper", "title-slug", title],
            capture_output=True, text=True, encoding="utf-8", check=True,
        )
        return proc.stdout.strip()

    def git(self, *args: str) -> str:
        proc = subprocess.run(
            [GIT, *args], cwd=self.repo, capture_output=True, text=True, check=False
        )
        assert proc.returncode == 0, f"git {args} failed:\n{proc.stdout}\n{proc.stderr}"
        return proc.stdout.strip()


def split_args(raw: str) -> list[str]:
    return shlex.split(raw)


def json_at(value, path: str):
    """Follow a dotted path such as `data.items.0.id` into parsed JSON."""
    cur = value
    for part in path.split("."):
        if isinstance(cur, list) and part.isdigit():
            assert int(part) < len(cur), f"index {part} out of bounds along '{path}' in {cur}"
            cur = cur[int(part)]
        else:
            assert isinstance(cur, dict) and part in cur, f"missing key '{part}' along '{path}' in {cur}"
            cur = cur[part]
    return cur
