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


def pytest_bdd_apply_tag(tag, function):
    """`@pending` runs as strict xfail; `@issue-N` and `@req:` are traceability only."""
    if tag == "pending":
        marker = pytest.mark.xfail(
            strict=True,
            reason="@pending: steps or behavior not built yet; remove the tag once it passes",
        )
        marker(function)
        return True
    if tag.startswith(("issue-", "req:")):
        return True
    return None


@pytest.fixture
def world():
    w = World()
    yield w
    w.cleanup()
