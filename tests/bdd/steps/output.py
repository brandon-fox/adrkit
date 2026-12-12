"""Then steps on the last command's exit code, text output and JSON envelope."""

from pytest_bdd import parsers, then

from support import TYPES, json_at


def P(text: str):
    return parsers.parse(text, extra_types=TYPES)


def as_bool(word: str) -> bool:
    assert word in ("true", "false"), f"expected true/false, got {word}"
    return word == "true"


# --- exit codes and text -----------------------------------------------------

@then(P("the command exits with code {code:d}"))
@then(P("the command succeeds with exit code {code:d}"))
def _(world, code):
    assert world.last.exit_code == code, f"unexpected exit code\n{world.last}"


@then("the command exits with non-zero code")
def _(world):
    assert world.last.exit_code != 0, f"expected non-zero exit code\n{world.last}"


@then(P("stderr or stdout reports rule {rule:q}"))
def _(world, rule):
    assert rule in world.last.stdout + world.last.stderr, f"expected '{rule}'\n{world.last}"


@then(P("stdout equals line {expected:q}"))
def _(world, expected):
    assert world.last.stdout.strip() == expected, world.last


@then(P("stdout contains {needle:q}"))
def _(world, needle):
    assert needle in world.last.stdout, world.last


# --- JSON values by dotted path ----------------------------------------------

@then(P("JSON path {path:q} equals string {expected:q}"))
@then(P("the JSON path {path:q} equals {expected:q}"))
def _(world, path, expected):
    actual = json_at(world.last.json(), path)
    assert actual == expected, f"{path}: {actual!r} != {expected!r}"


@then(P("JSON path {path:q} equals boolean {expected:w}"))
@then(P("JSON field {path:q} is {expected:w}"))
def _(world, path, expected):
    actual = json_at(world.last.json(), path)
    assert actual is as_bool(expected), f"{path}: {actual!r} != {expected}"


@then(P("JSON path {path:q} equals integer {expected:d}"))
@then(P("the JSON path {path:q} is integer {expected:d}"))
def _(world, path, expected):
    actual = json_at(world.last.json(), path)
    assert actual == expected and not isinstance(actual, bool), f"{path}: {actual!r} != {expected}"


@then(P("the JSON path {path:q} is at most {limit:d}"))
def _(world, path, limit):
    actual = json_at(world.last.json(), path)
    assert isinstance(actual, int) and actual <= limit, f"{path}: {actual!r} > {limit}"


@then(P("JSON path {path:q} has length {length:d}"))
def _(world, path, length):
    actual = json_at(world.last.json(), path)
    assert isinstance(actual, list) and len(actual) == length, f"{path}: {actual!r}"


@then(P("JSON path {path:q} contains string {needle:q}"))
def _(world, path, needle):
    actual = json_at(world.last.json(), path)
    assert isinstance(actual, str) and needle in actual, f"{path}: {actual!r} lacks {needle!r}"


@then(P("the JSON array {path:q} contains {expected:q}"))
def _(world, path, expected):
    actual = json_at(world.last.json(), path)
    assert expected in actual, f"{path}: {actual!r} lacks {expected!r}"


def ids_at(world, path: str) -> list[str]:
    return [item["id"] for item in json_at(world.last.json(), path) if "id" in item]


@then(P("JSON {path:q} contains only ID {expected:q}"))
def _(world, path, expected):
    assert ids_at(world, path) == [expected], ids_at(world, path)


@then(P("JSON {path:q} contains IDs {first:q} and {second:q}"))
def _(world, path, first, second):
    ids = ids_at(world, path)
    assert first in ids and second in ids, ids


# --- envelope, gates, diagnostics --------------------------------------------

@then(P("the JSON envelope command is {command:q} and ok is {ok:w}"))
def _(world, command, ok):
    env = world.last.json()
    assert env["command"] == command and env["ok"] is as_bool(ok), env


@then(P("the JSON gate {gate:q} has passed {expected:w}"))
def _(world, gate, expected):
    gates = world.last.json()["data"]["gates"]
    match = [g for g in gates if g["gate_id"] == gate]
    assert match, f"missing gate {gate} in {gates}"
    assert match[0]["passed"] is as_bool(expected), match[0]


@then(P("the JSON diagnostics contain code {code:q}"))
def _(world, code):
    diags = world.last.json()["diagnostics"]
    assert any(d["code"] == code for d in diags), diags


# --- audit findings -----------------------------------------------------------

def active_findings(world):
    return [f for f in world.last.json()["data"]["findings"] if f["is_grandfathered"] is False]


@then(P("findings include rule {rule:q} with exact line_start and rule {other:q}"))
def _(world, rule, other):
    doc = world.last.json()
    if "runs" in doc:  # SARIF
        results = doc["runs"][0]["results"]
        first = [r for r in results if r["ruleId"] == rule]
        assert first, f"missing SARIF rule {rule} in {results}"
        line = first[0]["locations"][0]["physicalLocation"]["region"]["startLine"]
        assert any(r["ruleId"] == other for r in results), f"missing SARIF rule {other}"
    else:
        findings = active_findings(world)
        first = [f for f in findings if f["rule_id"] == rule]
        assert first, f"missing finding {rule} in {findings}"
        line = first[0]["line_start"]
        assert any(f["rule_id"] == other for f in findings), f"missing finding {other}"
    assert line > 1, f"expected an exact (non-1) line_start for {rule}: {first[0]}"


@then(P("findings contain {rule:q} for ADR {adr:q}"))
def _(world, rule, adr):
    findings = active_findings(world)
    assert any(f["rule_id"] == rule and f["adr_id"] == adr for f in findings), findings


@then(P("no active error findings are emitted for ADR {adr:q}"))
def _(world, adr):
    errors = [f for f in active_findings(world) if f["adr_id"] == adr and f["severity"] == "error"]
    assert not errors, errors


@then("the output validates against SARIF v2.1.0")
def _(world):
    doc = world.last.json()
    assert doc["version"] == "2.1.0" and "sarif-2.1.0" in doc.get("$schema", "")
    assert len(doc["runs"]) == 1
    driver = doc["runs"][0]["tool"]["driver"]
    assert driver["name"] == "adrkeep" and len(driver["rules"]) == 11
    for res in doc["runs"][0]["results"]:
        assert isinstance(res["ruleId"], str)
        assert res["level"] in ("error", "warning", "note")
        assert isinstance(res["message"]["text"], str)
        assert res["locations"][0]["physicalLocation"]["region"]["startLine"] >= 1, res


# --- context guardrails ---------------------------------------------------------

@then(P("active_decisions contains {keep:q} and omits {omit:q}"))
def _(world, keep, omit):
    ids = [d["id"] for d in world.last.json()["data"]["active_decisions"]]
    assert keep in ids and omit not in ids, ids


@then(P("do_not_follow contains {adr_id:q} with status {status:q}"))
def _(world, adr_id, status):
    items = world.last.json()["data"]["do_not_follow"]
    assert any(i["id"] == adr_id and i["status"] == status for i in items), items
