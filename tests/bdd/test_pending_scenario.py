"""Unit tests for scripts/pending_scenario.py (Gherkin issue -> pending, traced test)."""

import importlib.util
import io
import json
import sys
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "pending_scenario.py"
spec = importlib.util.spec_from_file_location("pending_scenario", SCRIPT)
ps = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ps)

REQ = "lifecycle-graph/accept-refuses-accepted"
TWO = "Scenario: one\n  Given a\n\nScenario: two\n  Given b"


def issue(scenario: str, title: str = "New thing") -> dict:
    body = f"### Scenario\n\n```gherkin\n{scenario}\n```\n\n### Feature file\n\n_No response_\n"
    return {"title": title, "body": body}


@pytest.fixture
def repo(tmp_path, monkeypatch):
    features = tmp_path / "features"
    features.mkdir()
    (features / "existing.feature").write_text(
        "Feature: Existing\n\n  Scenario: old\n    Given a\n", encoding="utf-8"
    )
    main = tmp_path / "openspec/specs/lifecycle-graph"
    main.mkdir(parents=True)
    (main / "spec.md").write_text("### Requirement: Supersede links\n", encoding="utf-8")
    delta = tmp_path / "openspec/changes/issue-7-x/specs/lifecycle-graph"
    delta.mkdir(parents=True)
    (delta / "spec.md").write_text(
        "## ADDED Requirements\n\n### Requirement: Accept refuses accepted\n", encoding="utf-8"
    )
    archived = tmp_path / "openspec/changes/archive/old/specs/lifecycle-graph"
    archived.mkdir(parents=True)
    (archived / "spec.md").write_text("### Requirement: Gone\n", encoding="utf-8")
    monkeypatch.setattr(ps, "FEATURES", features)
    monkeypatch.setattr(ps, "OPENSPEC", tmp_path / "openspec")
    return features


def test_requirements_come_from_specs_and_open_changes(repo):
    assert ps.known_requirements() == {
        "lifecycle-graph/supersede-links",
        "lifecycle-graph/accept-refuses-accepted",
    }


def test_new_file_tags_every_scenario(repo):
    target, text, added = ps.build(issue(TWO), 7, REQ, None)
    assert target == repo / "issue_7.feature"
    assert added == 2
    assert text.startswith("Feature: New thing\n  From issue #7.\n")
    assert text.count(f"  @pending @issue-7 @req:{REQ}\n  Scenario:") == 2


def test_appends_to_existing_file(repo):
    target, text, added = ps.build(issue("Scenario: new\n  Given b"), 8, REQ, "existing.feature")
    assert target == repo / "existing.feature"
    assert added == 1
    assert text.startswith("Feature: Existing\n\n  Scenario: old\n")
    assert text.endswith(f"  @pending @issue-8 @req:{REQ}\n  Scenario: new\n    Given b\n")


def test_tags_scenario_indented_past_a_comment(repo):
    _, text, _ = ps.build(issue("# Requested\n  Scenario: deep\n    Given a"), 13, REQ, None)
    assert f"  # Requested\n    @pending @issue-13 @req:{REQ}\n    Scenario: deep\n" in text


@pytest.mark.parametrize(
    ("scenario", "req", "feature", "message"),
    [
        ("Feature: x\nScenario: a\n  Given a", REQ, None, "Feature:"),
        ("Rule: r\nScenario: a\n  Given a", REQ, None, "Rule:"),
        ("Scenario: a\n  Given a\n  Nonsense here", REQ, None, "not valid Gherkin"),
        ("Given a", REQ, None, "no Scenario found"),
        ("Scenario: a\n  Given a\nScenario: a\n  Given b", REQ, None, "duplicate"),
        ("Scenario: old\n  Given b", REQ, "existing.feature", "duplicate"),
        ("Scenario: a\n  Given a", REQ, "../features/existing.feature", "not an existing file"),
        ("Scenario: a\n  Given a", REQ, "missing.feature", "not an existing file"),
        ("Scenario: a\n  Given a", "lifecycle-graph/gone", None, "no such requirement"),
        ("Scenario: a\n  Given a", "lifecycle-graph/x y", None, "no such requirement"),
    ],
)
def test_rejects_bad_input(repo, scenario, req, feature, message):
    with pytest.raises(SystemExit, match=message):
        ps.build(issue(scenario), 9, req, feature)


def test_rejects_repeat_conversion(repo):
    target, text, _ = ps.build(issue("Scenario: new\n  Given b"), 10, REQ, "existing.feature")
    target.write_text(text, encoding="utf-8")
    with pytest.raises(SystemExit, match="already in"):
        ps.build(issue("Scenario: other\n  Given c"), 10, REQ, "existing.feature")
    target, text, _ = ps.build(issue(TWO), 11, REQ, None)
    target.write_text(text, encoding="utf-8")
    with pytest.raises(SystemExit, match="already exists"):
        ps.build(issue(TWO), 11, REQ, None)


def test_empty_scenario_rejected(repo):
    with pytest.raises(SystemExit, match="no scenario"):
        ps.build({"title": "t", "body": "### Scenario\n\n_No response_\n"}, 12, REQ, None)


def test_main_reads_stdin_and_checks_number(repo, monkeypatch, capsys):
    payload = dict(issue(TWO), number=14)
    monkeypatch.setattr(sys, "stdin", io.StringIO(json.dumps(payload)))
    monkeypatch.setattr(sys, "argv", ["pending_scenario.py", "14", "--req", REQ])
    assert ps.main() == 0
    assert (repo / "issue_14.feature").read_text(encoding="utf-8").count("@pending") == 2
    assert "added 2 pending scenario(s)" in capsys.readouterr().out

    monkeypatch.setattr(sys, "stdin", io.StringIO(json.dumps(payload)))
    monkeypatch.setattr(sys, "argv", ["pending_scenario.py", "15", "--req", REQ])
    with pytest.raises(SystemExit, match="not #15"):
        ps.main()
