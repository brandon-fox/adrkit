"""Given steps: build the scratch repository a scenario starts from."""

from pathlib import Path

from pytest_bdd import given, parsers, when

from support import TYPES, World


def P(text: str):
    return parsers.parse(text, extra_types=TYPES)


def title_from_path(path: str) -> str:
    stem = Path(path).stem
    words = stem.split("-", 1)[1] if "-" in stem else stem
    words = words.replace("-", " ")
    return words[:1].upper() + words[1:] if words else "Architecture Decision"


def v2_adr(status: str, date: str, title: str, context: str, decision: str,
           consequences: str, extra_frontmatter: str = "", extra_body: str = "") -> str:
    return (
        f"---\nstatus: {status}\ndate: {date}\n{extra_frontmatter}---\n\n# {title}\n\n"
        f"## Context\n\n{context}\n\n## Decision\n\n{decision}\n\n"
        f"## Consequences\n\n{consequences}\n{extra_body}"
    )


def write_fixture_adr(world: World, adr_id: str, status: str, title: str, affects: str,
                      superseded_by: str | None = None) -> None:
    extra = f'superseded_by: "{superseded_by}"\n' if superseded_by else ""
    world.write(
        f"docs/adr/{adr_id}-{world.slug(title)}.md",
        v2_adr(
            status, "2026-12-01", title,
            f"Architectural scope covering `{affects}`.",
            f"Follow {title} across `{affects}`.",
            "- Enforced via adrkeep guardrails.",
            extra_frontmatter=f'archetype: m2\n{extra}affects:\n  - "{affects}"\n',
        ),
    )


# --- empty and file-seeded repositories -------------------------------------

@given("an isolated repository directory")
def _(world):
    world.fresh_repo()


@given(P("an isolated repository directory with file {name:q} containing:"))
def _(world, name, docstring):
    world.fresh_repo()
    world.write(name, docstring)


@given(P("file {name:q} containing:"))
def _(world, name, docstring):
    world.write(name, docstring)


@given(P("a file {name:q} with contents:"))
@when(P("a file {name:q} with contents:"))
def _(world, name, docstring):
    world.write(name, docstring)


@given(P('a legacy ".adr" INI file configuring {setting:q}'))
def _(world, setting):
    world.write(".adr", f"[adr]\n{setting}\n")


@given("an initialized v2 repository")
def initialized_v2_repo(world):
    world.fresh_repo()
    res = world.run(["init", "--format", "v2", "--json"])
    assert res.exit_code == 0, f"init failed\n{res}"


@given(P("an initialized repository with {setting:q} in {toml_file:q}"))
def _(world, setting, toml_file):
    initialized_v2_repo(world)
    target = world.repo / toml_file
    existing = target.read_text(encoding="utf-8") if target.exists() else ""
    target.write_text(f"{existing}\n[audit]\n{setting}\n", encoding="utf-8")


@given(P("an initialized v2 repository with ADR {adr_id:q} affecting {affects:q}"))
def _(world, adr_id, affects):
    initialized_v2_repo(world)
    write_fixture_adr(world, adr_id, "accepted", f"Decision {adr_id}", affects)


# --- MADR 2.1.2 (Format v1) records -----------------------------------------

@given(P("an accepted ADR {path:q} in MADR 2.1.2 format"))
def _(world, path):
    world.write(path, f"# {title_from_path(path)}\n\n* Status: accepted\n* Date: 2026-01-15\n\n"
                      "## Context\n\nEstablished baseline.\n")


@given(P("a proposed ADR {path:q} in MADR 2.1.2 format"))
def _(world, path):
    world.write(path, f"# {title_from_path(path)}\n\n* Status: proposed\n* Date: 2026-02-01\n\n"
                      "## Context\n\nProposed migration.\n")


@given(P("a legacy MADR 2.1.2 ADR {adr_id:q} lacking YAML frontmatter and modern headings"))
def _(world, adr_id):
    world.write(f"docs/adr/{adr_id}-legacy-decision-{adr_id}.md",
                f"# Legacy Decision {adr_id}\n\n* Status: accepted\n* Date: 2023-05-10\n\n"
                "## Historical Notes\n\nLegacy note with TBD.\n")


# --- Format v2 records -------------------------------------------------------

@given(P("a repository with a proposed ADR {path:q}"))
def _(world, path):
    world.write(path, v2_adr("proposed", "2026-02-10", title_from_path(path),
                             "Draft ADR.", "Pending acceptance.", "Tracked in review."))


@given(P("an accepted ADR {adr_id:q} titled {title:q}"))
def _(world, adr_id, title):
    world.write(f"docs/adr/{adr_id}-{world.slug(title)}.md",
                v2_adr("accepted", "2026-02-01", title, "Architecture context.",
                       "Architecture decision.", "Operational impact documented."))


@given(P("an accepted ADR {adr_id:q} superseding {target:q}"))
def _(world, adr_id, target):
    if not list((world.repo / "docs/adr").glob(f"{target}-*.md")):
        world.write(f"docs/adr/{target}-prior-decision-{target}.md",
                    v2_adr("accepted", "2026-01-15", f"Prior Decision {target}",
                           "Prior context.", "Prior decision.", "Replaced later."))
    world.write(f"docs/adr/{adr_id}-decision-{adr_id}.md",
                v2_adr("accepted", "2026-02-15", f"Decision {adr_id}", "Superseding context.",
                       f"Supersedes {target}.", "Legacy choice retired.",
                       extra_frontmatter=f'supersedes:\n  - "{target}"\n'))


@given(P("a security-waiver ADR {adr_id:q} dated {date:q} with {review_line:q} and no {omitted:q} heading"))
def _(world, adr_id, date, review_line, omitted):
    extra = ""
    if omitted != "Security Risk & Mitigations":
        extra = "\n## Security Risk & Mitigations\n\nCompensating control active.\n"
    world.write(f"docs/adr/{adr_id}-security-waiver-{adr_id}.md",
                v2_adr("accepted", date, f"Security Waiver {adr_id}", "Temporary exception needed.",
                       "Grant time-bounded exception.", "Review before expiry.",
                       extra_frontmatter=f'archetype: security-waiver\n{review_line}\n'
                                         'owners:\n  - "@security-team"\n',
                       extra_body=extra))


@given(P("a new Format v2 ADR {adr_id:q} containing {token:q} in Decision"))
def _(world, adr_id, token):
    world.write(f"docs/adr/{adr_id}-decision-{adr_id}.md",
                v2_adr("accepted", "2026-12-11", f"Decision {adr_id}", "Evaluating modern stack.",
                       f"Rollout detail is {token}.", "Requires follow-up."))


@given(P("an accepted ADR {adr_id:q} affecting {affects:q}"))
def _(world, adr_id, affects):
    write_fixture_adr(world, adr_id, "accepted", f"Decision {adr_id}", affects)


@given(P("a superseded ADR {adr_id:q} affecting {affects:q} superseded by {successor:q}"))
def _(world, adr_id, affects, successor):
    write_fixture_adr(world, adr_id, "superseded", f"Superseded {adr_id}", affects, successor)


@given(P("a rejected ADR {adr_id:q} affecting {affects:q}"))
def _(world, adr_id, affects):
    write_fixture_adr(world, adr_id, "rejected", f"Rejected {adr_id}", affects)


@given(P("an accepted ADR {adr_id:q} titled {title:q} affecting {affects:q}"))
def _(world, adr_id, title, affects):
    write_fixture_adr(world, adr_id, "accepted", title, affects)


@given(P("a rejected ADR {adr_id:q} titled {title:q} affecting {affects:q}"))
def _(world, adr_id, title, affects):
    write_fixture_adr(world, adr_id, "rejected", title, affects)
