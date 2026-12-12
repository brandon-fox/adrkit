"""Git fixtures and checks. Each repo gets a local identity and unsigned commits."""

from pytest_bdd import given, parsers, then, when

from support import TYPES


def P(text: str):
    return parsers.parse(text, extra_types=TYPES)


def git_init(world, branch: str, name: str, email: str) -> None:
    world.git("init")
    world.git("symbolic-ref", "HEAD", f"refs/heads/{branch}")
    world.git("config", "user.name", name)
    world.git("config", "user.email", email)
    world.git("config", "commit.gpgsign", "false")


@given(P("an initialized git repository with branch {branch:q}"))
def _(world, branch):
    world.fresh_repo()
    git_init(world, branch, "ADR Tester", "adr@example.com")
    world.git("commit", "--allow-empty", "-m", "chore: initial commit")


@given("an empty git repository")
def _(world):
    git_init(world, "main", "Test User", "test@example.com")


@given(P("committed git repository state on {branch:q}"))
def _(world, branch):
    world.git("add", "-A")
    world.git("commit", "-m", "chore: baseline")
    assert world.git("rev-parse", "--abbrev-ref", "HEAD") == branch


@when(P("I commit all files on branch {branch:q}"))
def _(world, branch):
    world.git("checkout", "-B", branch)
    world.git("add", "-A")
    world.git("commit", "--allow-empty", "-m", "fixture commit")


@when(P("I commit all files with message {message:q}"))
def _(world, message):
    world.git("add", "-A")
    world.git("commit", "--allow-empty", "-m", message)


@when(P("I create and checkout git branch {branch:q}"))
def _(world, branch):
    world.git("checkout", "-b", branch)


@given(P("I create git tag {tag:q}"))
@when(P("I create git tag {tag:q}"))
def _(world, tag):
    world.git("tag", "-a", tag, "-m", f"Release {tag}")


@then(P("git branch is {branch:q}"))
def _(world, branch):
    assert world.git("rev-parse", "--abbrev-ref", "HEAD") == branch


@then(P("git latest commit subject contains {needle:q}"))
def _(world, needle):
    subject = world.git("log", "-1", "--pretty=%s")
    assert needle in subject, subject


@then(P("git tag {tag:q} exists"))
def _(world, tag):
    assert world.git("rev-parse", "--verify", f"refs/tags/{tag}")
