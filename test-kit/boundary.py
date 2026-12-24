#!/usr/bin/env python3
"""Asks Hermes who may come in at the web address of the gateway, for the test of `crates/web-objects/src/boundary`.

    test-kit/venv/bin/python test-kit/boundary.py

It writes `hermes.json` beside the test. A case has the places of its values in the lists, and the place of its result.
"""

import json
import os
import pathlib
import random
import sys
from types import SimpleNamespace

ROOT = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT / "hermes"))

from hermes_cli import web_server_boundary as rules  # noqa: E402

HOSTS = [
    "", "localhost", "localhost:9119", "LOCALHOST:9119", " localhost ", "127.0.0.1", "127.0.0.1:9119", "127.0.0.1:80",
    "127.0.0.1:x", "127.0.0.1:", ":9119", "[::1]", "[::1]:9119", "[::1]x", "[::1", "[localhost]", "::1", "::1:9119",
    "evil.example", "evil.example:9119", "hermes.example", "Hermes.Example:443", "hermes.example.", "192.168.1.5:9119",
    "192.168.1.5", "http://localhost", "a@localhost", "localhost/x", "local host", "localhost:٣", "localhost?x",
]  # fmt: skip
ORIGINS = [
    "", "null", "file://", "app://x", "http://localhost:9119", "http://localhost", "http://LOCALHOST:9119",
    "https://localhost:8443", "http://127.0.0.1:9119", "http://127.0.0.1:5174", "http://[::1]:9119", "http://[::1",
    "http://[::1]:5174", "http://evil.example", "http://evil.example:9119", "https://hermes.example",
    "https://hermes.example:444", "http://192.168.1.5:9119", "http://", "http:///x", "//localhost:9119", "localhost:9119",
    "http://a@localhost:9119", "http://localhost:99999", "http://localhost:x", "http://localhost:0", "HTTP://localhost:9119",
    "http://localhost:9119/page", "http://localhost\\@evil.example", "https://127.0.0.1", "http://127.0.0.1:80",
]  # fmt: skip
STATE = {
    "auth_required": [False, True, None],
    "bound_host": ["127.0.0.1", "localhost", "::1", "LocalHost", "0.0.0.0", "::", "192.168.1.5", "Hermes.Example", "", None],
    "trusted_public_hosts": [[], ["hermes.example"], ["localhost"]],
    "loopback_companion": [None, True],
    "bound_port": [9119, 80, None],
    "trusted_public_origins": [None, [["https", "localhost", 8443]]],
}
LISTS = STATE | {
    "host": HOSTS,
    "origin": ORIGINS,
    "client": ["127.0.0.1", "::1", "testclient", "192.168.1.5", "::ffff:127.0.0.1", "", None],
    "developer": [None, "http://127.0.0.1:5174", "http://[::1]:5174/", "http://[::1", "http://evil.example"],
}
LISTS = dict(sorted(LISTS.items()))
PROTOCOLS = [
    "", "hermes-gateway-v1", "hermes-gateway-v1, hermes-gateway-ticket.abc", "hermes-gateway-ticket.abc,hermes-gateway-v1",
    "hermes-gateway-ticket.abc", "hermes-gateway-v1, hermes-gateway-ticket.", "hermes-gateway-v1,,hermes-gateway-ticket. x ,",
    "hermes-gateway-v1, hermes-gateway-ticket.a, hermes-gateway-ticket.b", "Hermes-Gateway-V1, hermes-gateway-ticket.a",
    "hermes-gateway-v1, hermes-gateway-ticket., hermes-gateway-ticket.a", "x, hermes-gateway-v1 , hermes-gateway-ticket.a.b",
]  # fmt: skip
URLS = [None, "", "https://Hermes.Example:8443/x", "http://localhost", "http://[::1", "hermes.example", "http://", "http://127.0.0.1/"]


def ask(values):
    state = SimpleNamespace(**{name: values[name] for name in STATE})
    state.trusted_public_hosts = frozenset(state.trusted_public_hosts)
    if state.trusted_public_origins:
        state.trusted_public_origins = frozenset(map(tuple, state.trusted_public_origins))
    os.environ.pop("HERMES_DESKTOP_DEV_SERVER", None)
    if values["developer"] is not None:
        os.environ["HERMES_DESKTOP_DEV_SERVER"] = values["developer"]
    client = None if values["client"] is None else SimpleNamespace(host=values["client"])
    ws = SimpleNamespace(headers={"host": values["host"], "origin": values["origin"]}, client=client)
    return [rules.ws_client_reason(ws, state), rules.ws_host_origin_reason(ws, state)]


def main():
    chance = random.Random(7)
    choices = [
        # Each name with each page, on the usual listener.
        {name: 0 for name in LISTS} | {"host": host, "origin": origin}
        for host in range(len(HOSTS))
        for origin in range(len(ORIGINS))
    ]
    choices += [{name: chance.randrange(len(values)) for name, values in LISTS.items()} for _ in range(4000)]
    # Most random names stop at the first check, so half of the cases have a right one.
    for choice in choices[-2000:]:
        choice["host"] = chance.choice([2, 5, 6, 12, 20, 21, 23])
    results, cases = {}, []
    for choice in choices:
        result = json.dumps(ask({name: LISTS[name][place] for name, place in choice.items()}))
        cases.append([*choice.values(), results.setdefault(result, len(results))])
    os.environ.update(HERMES_DESKTOP="1", HERMES_DASHBOARD_SESSION_TOKEN="x")
    of_desktop = [rules.listener_auth_required("127.0.0.1", frozenset({"hermes.example"}))]
    os.environ["HERMES_DASHBOARD_SESSION_TOKEN"] = ""
    of_desktop.append(rules.listener_auth_required("127.0.0.1", frozenset({"hermes.example"})))
    del os.environ["HERMES_DESKTOP"], os.environ["HERMES_DASHBOARD_SESSION_TOKEN"]
    listeners = [
        [host, public, rules.should_require_auth(host), rules.public_hosts_engage_gate(frozenset(public)),
         rules.listener_auth_required(host, frozenset(public))]
        for host in ["127.0.0.1", "localhost", "::1", "LOCALHOST", "0.0.0.0", "192.168.1.5", ""]
        for public in ([], ["localhost"], ["hermes.example"], ["localhost", "hermes.example"])
    ]  # fmt: skip
    tickets = [
        [text, rules._gateway_ws_ticket_from_subprotocol(SimpleNamespace(headers={"sec-websocket-protocol": text}))]
        for text in PROTOCOLS
    ]
    urls = [[url, sorted(rules.public_url_hosts(url))] for url in URLS]
    parts = {
        "lists": LISTS, "results": [json.loads(result) for result in results], "cases": cases, "listeners": listeners,
        "of_desktop": of_desktop, "tickets": tickets, "urls": urls,
    }  # fmt: skip
    lines = ",\n".join(f"{json.dumps(name)}: {json.dumps(part, separators=(',', ':'))}" for name, part in parts.items())
    target = ROOT.parent / "crates/web-objects/src/boundary/hermes.json"
    target.write_text("{\n" + lines + "\n}\n")
    print(f"{len(cases)} cases with {len(results)} results")


if __name__ == "__main__":
    main()
