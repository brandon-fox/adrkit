import pytest

from support import World, adrkeep_bin

pytest_plugins = [
    "steps.fixtures",
    "steps.invoke",
    "steps.output",
    "steps.files",
    "steps.git",
    "steps.mcp",
]


def pytest_sessionstart(session):
    if not adrkeep_bin().is_file():
        raise pytest.UsageError(
            f"adrkeep binary not found at {adrkeep_bin()}; run `cargo build` or set ADRKEEP_BIN"
        )


@pytest.fixture
def world():
    w = World()
    yield w
    w.cleanup()
