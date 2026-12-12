"""MCP server steps: stream JSON-RPC over stdio with proxies pointed at a dead port."""

import json

from pytest_bdd import parsers, then, when

from support import TYPES

NO_NETWORK = {k: "http://127.0.0.1:9" for k in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY")}


def P(text: str):
    return parsers.parse(text, extra_types=TYPES)


def stream(world, payload: str) -> None:
    if not payload.endswith("\n"):
        payload += "\n"
    world.run(["--repo-root", str(world.repo), "mcp"], stdin=payload, env=NO_NETWORK, persona=None)


def responses(world) -> list[dict]:
    return [json.loads(line) for line in world.last.stdout.splitlines() if line.strip()]


@when(P("I stream JSON-RPC {first:q} and {second:q} for {tool:q} to \"adrkeep mcp\""))
def _(world, first, second, tool):
    init = {"jsonrpc": "2.0", "id": 1, "method": first, "params": {"protocolVersion": "2024-11-05"}}
    call = {"jsonrpc": "2.0", "id": 2, "method": second,
            "params": {"name": tool, "arguments": {"paths": ["src/payments/retry.py"]}}}
    stream(world, f"{json.dumps(init)}\n{json.dumps(call)}\n")


@when('I stream JSON-RPC requests to "adrkeep mcp" without network:')
def _(world, docstring):
    stream(world, docstring.lstrip("\n"))


@then(P('"adrkeep mcp" responds with valid JSON-RPC 2.0 results containing ADR {adr_id:q}'))
def _(world, adr_id):
    assert world.last.exit_code == 0, world.last
    resps = responses(world)
    assert len(resps) == 2, resps
    assert adr_id in resps[1]["result"]["content"][0]["text"], resps[1]


@then('"adrkeep mcp" makes zero network requests')
def _(world):
    # Proxies point at a closed port, so any outbound request would fail the run.
    assert world.last.exit_code == 0, world.last


@then(P("the MCP stream produces {count:d} valid JSON-RPC responses"))
def _(world, count):
    assert world.last.exit_code == 0, world.last
    resps = responses(world)
    assert len(resps) == count, resps
    for r in resps:
        assert r["jsonrpc"] == "2.0" and isinstance(r.get("result"), dict), r


@then(P("MCP response {n:d} advertises resources and prompts capabilities"))
def _(world, n):
    caps = responses(world)[n - 1]["result"]["capabilities"]
    assert isinstance(caps["resources"], dict) and isinstance(caps["prompts"], dict), caps


@then(P("MCP response {n:d} lists resource {uri:q}"))
def _(world, n, uri):
    assert any(r["uri"] == uri for r in responses(world)[n - 1]["result"]["resources"])


@then(P("MCP response {n:d} lists templates {first:q} and {second:q}"))
def _(world, n, first, second):
    templates = {t["uriTemplate"] for t in responses(world)[n - 1]["result"]["resourceTemplates"]}
    assert {first, second} <= templates, templates


@then(P("MCP response {n:d} lists prompt {first:q} and {second:q}"))
def _(world, n, first, second):
    prompts = {p["name"] for p in responses(world)[n - 1]["result"]["prompts"]}
    assert {first, second} <= prompts, prompts


@then(P("MCP response {n:d} contains text {needle:q}"))
def _(world, n, needle):
    rendered = json.dumps(responses(world)[n - 1])
    assert needle in rendered, rendered
