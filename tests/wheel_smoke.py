#!/usr/bin/env python3
"""Zero-dependency Python 3.12+ wheel verification smoke test for adrkeep."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import time
import venv
import zipfile
from pathlib import Path


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: wheel_smoke.py <path-to-wheel.whl>", file=sys.stderr)
        return 2

    wheel_path = Path(sys.argv[1]).resolve()
    if not wheel_path.is_file():
        print(f"wheel not found: {wheel_path}", file=sys.stderr)
        return 2

    if "py3-none-" not in wheel_path.name:
        print(
            f"expected universal Python wheel tag 'py3-none-', got: {wheel_path.name}",
            file=sys.stderr,
        )
        return 1

    # 1. Inspect wheel METADATA for zero Requires-Dist transitive dependencies
    with zipfile.ZipFile(wheel_path) as zf:
        metadata_names = [n for n in zf.namelist() if n.endswith(".dist-info/METADATA")]
        if len(metadata_names) != 1:
            print(f"expected 1 METADATA file, found {metadata_names}", file=sys.stderr)
            return 1
        metadata_text = zf.read(metadata_names[0]).decode("utf-8")
        requires_lines = [
            line
            for line in metadata_text.splitlines()
            if line.lower().startswith("requires-dist:")
        ]
        if requires_lines:
            print(
                f"expected zero Python dependencies, found: {requires_lines}",
                file=sys.stderr,
            )
            return 1

    # 2. Install into an isolated clean venv and verify all 3 CLI entrypoints
    with tempfile.TemporaryDirectory() as tmp:
        venv_dir = Path(tmp) / "venv"
        venv.create(venv_dir, with_pip=True)
        bin_dir = venv_dir / ("Scripts" if sys.platform == "win32" else "bin")
        pip_bin = bin_dir / "pip"

        subprocess.run(
            [str(pip_bin), "install", "--quiet", "--no-index", "--no-deps", str(wheel_path)],
            check=True,
        )

        bare_adr = bin_dir / ("adr.exe" if sys.platform == "win32" else "adr")
        if bare_adr.exists():
            print(f"unexpected bare adr executable installed: {bare_adr}", file=sys.stderr)
            return 1

        adr_bin = bin_dir / ("adrkeep.exe" if sys.platform == "win32" else "adrkeep")
        size_bytes = adr_bin.stat().st_size
        size_mb = size_bytes / (1024 * 1024)
        print(f"Installed native binary size: {size_bytes} bytes ({size_mb:.2f} MiB)")
        if size_mb >= 5.0:
            print(f"binary exceeds 5 MiB limit: {size_mb:.2f} MiB", file=sys.stderr)
            return 1

        repo_dir = Path(tmp) / "sample-repo"
        repo_dir.mkdir()
        (repo_dir / ".adr.toml").write_text('records_dir = "docs/decisions"\n', encoding="utf-8")

        for persona in ("adrkeep", "pyadr", "git-adr"):
            exe = bin_dir / (f"{persona}.exe" if sys.platform == "win32" else persona)
            start = time.perf_counter()
            proc = subprocess.run(
                [str(exe), "--repo-root", str(repo_dir), "capabilities", "--json"],
                capture_output=True,
                text=True,
                check=True,
            )
            elapsed_ms = (time.perf_counter() - start) * 1000.0
            payload = json.loads(proc.stdout)
            assert payload["ok"] is True, payload
            assert payload["data"]["binary_name"] == "adrkeep", payload
            assert payload["data"]["invoked_as"] == persona, payload
            assert payload["data"]["resolved_config"]["records_dir"] == "docs/decisions", payload
            print(f"  {persona}: ok=True, invoked_as={persona}, elapsed={elapsed_ms:.1f} ms")

    print("Wheel smoke test passed with 0 Python dependencies.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
