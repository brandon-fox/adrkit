"""Unit tests for scripts/issue_to_scenario.py (Gherkin issue -> pending test)."""

import importlib.util
from pathlib import Path

import pytest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts" / "issue_to_scenario.py"
spec = importlib.util.spec_from_file_location("issue_to_scenario", SCRIPT)
its = importlib.util.module_from_spec(spec)
spec.loader.exec_module(its)


def issue(scenario: str, feature_file: str = "_No response_", title: str = "New thing") -> dict:
    body = (
        f"### Scenario\n\n```gherkin\n{scenario}\n```\n\n"
        f"### Feature file\n\n{feature_file}\n\n### Why\n\n_No response_\n"
    )
    return {"title": title, "body": body}


TWO = "Scenario: one\n  Given a\n\nScenario: two\n  Given b"


@pytest.fixture
def features(tmp_path, monkeypatch):
    monkeypatch.setattr(its, "FEATURES", tmp_path)
    (tmp_path / "existing.feature").write_text(
        "Feature: Existing\n\n  Scenario: old\n    Given a\n", encoding="utf-8"
    )
    return tmp_path


def test_new_file_tags_every_scenario(features):
    target, text, added = its.build(issue(TWO), 7)
    assert target == features / "issue_7.feature"
    assert added == 2
    assert text.startswith("Feature: New thing\n  From issue #7.\n")
    assert text.count("  @pending @issue-7\n  Scenario:") == 2


def test_appends_to_existing_file(features):
    target, text, added = its.build(issue("Scenario: new\n  Given b", "existing.feature"), 8)
    assert target == features / "existing.feature"
    assert added == 1
    assert text.startswith("Feature: Existing\n\n  Scenario: old\n")
    assert text.endswith("  @pending @issue-8\n  Scenario: new\n    Given b\n")


@pytest.mark.parametrize(
    ("scenario", "feature_file", "message"),
    [
        ("Feature: x\nScenario: a\n  Given a", "_No response_", "Feature:"),
        ("Rule: r\nScenario: a\n  Given a", "_No response_", "Rule:"),
        ("Scenario: a\n  Given a\n  Nonsense here", "_No response_", "not valid Gherkin"),
        ("Given a", "_No response_", "no Scenario found"),
        ("Scenario: a\n  Given a\nScenario: a\n  Given b", "_No response_", "duplicate"),
        ("Scenario: old\n  Given b", "existing.feature", "duplicate"),
        ("Scenario: a\n  Given a", "../existing.feature", "not an existing file"),
        ("Scenario: a\n  Given a", "missing.feature", "not an existing file"),
    ],
)
def test_rejects_bad_input(features, scenario, feature_file, message):
    with pytest.raises(SystemExit, match=message):
        its.build(issue(scenario, feature_file), 9)


def test_rejects_repeat_conversion(features):
    target, text, _ = its.build(issue("Scenario: new\n  Given b", "existing.feature"), 10)
    target.write_text(text, encoding="utf-8")
    with pytest.raises(SystemExit, match="already in"):
        its.build(issue("Scenario: other\n  Given c", "existing.feature"), 10)
    target, text, _ = its.build(issue(TWO), 11)
    target.write_text(text, encoding="utf-8")
    with pytest.raises(SystemExit, match="already exists"):
        its.build(issue(TWO), 11)


def test_empty_scenario_rejected(features):
    with pytest.raises(SystemExit, match="no scenario"):
        its.build({"title": "t", "body": "### Scenario\n\n_No response_\n"}, 12)
