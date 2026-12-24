#!/usr/bin/env python3
"""Records what `slack_bolt` does with a live connection, for the tests of `crates/slack`.

Each case has the listeners of a bot, the answers of a server to its calls, and the steps of the server. The result
has what the server and the listeners saw. Run it with the Python of `test-kit/make_env.sh`:

    test-kit/venv/bin/python test-kit/slack/live.py

The steps of a server:

- `connect`: wait for a new connection. The next steps are for this one.
- `send`: send a text. An object goes as JSON.
- `frames`, `heard`: wait until the connection has so many answers, or the listeners so many messages.
- `close`, `drop`, `mute`: say goodbye, cut the connection, or read nothing more.
- `rest`: wait so many seconds.
- `connected`: write down what the bot thinks of its connection.
- `stop`: close the bot.
"""

import asyncio
import json
import logging
import os
import re
from pathlib import Path

import aiohttp
from aiohttp import web

HERE = Path(__file__).parent
INTERVAL = 1
BOT = {"ok": True, "user_id": "U_BOT", "bot_id": "B_BOT", "team_id": "T1", "user": "hermes"}


def envelope(number, kind, payload, **more):
    return {"type": kind, "envelope_id": f"e{number}", "payload": payload, "accepts_response_payload": True, **more}


def event(number, event, **more):
    body = {"type": "event_callback", "team_id": "T1", "event_id": f"Ev{number}", "event": event, **more}
    return envelope(number, "events_api", body)


def command(number, name, **more):
    body = {"command": name, "text": "x y", "user_id": "U1", "team_id": "T1", "channel_id": "C1", **more}
    return envelope(number, "slash_commands", body)


def click(number, name, **more):
    action = {"type": "button", "action_id": name, "block_id": "b", "value": "v"}
    body = {"type": "block_actions", "team": {"id": "T1"}, "user": {"id": "U1"}, "actions": [action], **more}
    return envelope(number, "interactive", body)


def form(number, name, kind="view_submission"):
    view = {"type": "modal", "callback_id": name, "state": {"values": {}}}
    return envelope(number, "interactive", {"type": kind, "team": {"id": "T1"}, "user": {"id": "U1"}, "view": view})


def listen(name, wants, does="ack", **which):
    return {"name": name, "wants": wants, "does": does, **which}


ALL = [
    listen("message", "event", **{"is": "message"}),
    listen("mention", "event", **{"is": "app_mention"}),
    listen("rest", "event", **{"has": ".*"}),
    listen("command", "command", "ack", **{"has": "^/(?:hermes|new|model)$"}),
    listen("button", "action", "ack", **{"is": "hermes_approve_once"}),
    listen("choice", "action", "ack", **{"has": r"^hermes_clarify_choice_\d+$"}),
    listen("form", "view", "errors", **{"is": "hermes_vault_code_submit"}),
]
HELLO = {"type": "hello", "num_connections": 1, "debug_info": {"host": "x"}}


def one(*sent, frames=None, listeners=None, heard=None, rest=0.4, **more):
    """A connection that brings some messages."""
    steps = [["connect"], ["send", HELLO], *(["send", message] for message in sent)]
    steps += [["frames", len(sent) if frames is None else frames], ["heard", len(sent) if heard is None else heard]]
    return {"listeners": ALL if listeners is None else listeners, "steps": [*steps, ["rest", rest]], **more}


def person(text="hi", **more):
    return {"type": "message", "user": "U1", "channel": "C1", "ts": "1.1", "text": text, **more}


CASES = {
    "message": one(event(1, person())),
    "mention": one(event(1, {"type": "app_mention", "user": "U1", "text": "<@U_BOT> hi"})),
    "other_event": one(event(1, {"type": "reaction_added", "user": "U1", "item": {"channel": "C1"}})),
    "many_in_order": one(*(event(number, person(f"text {number}")) for number in range(8))),
    "from_itself": one(event(1, person(user="U_BOT")), event(2, person("yes")), heard=1),
    "from_its_bot": one(event(1, {"type": "message", "bot_id": "B_BOT", "text": "x"}), heard=0),
    "from_other_bot": one(event(1, {"type": "message", "bot_id": "B2", "text": "x"})),
    "itself_joined": one(event(1, {"type": "member_joined_channel", "user": "U_BOT"})),
    "itself_changed_message": one(event(1, {"type": "message", "subtype": "message_changed", "message": {"user": "U_BOT"}}), heard=0),
    "itself_deleted_message": one(event(1, {"type": "message", "subtype": "message_deleted", "previous_message": {"user": "U_BOT"}}), heard=0),
    "itself_with_user_token": one(event(1, person(user="U_BOT")), token="xoxp-1"),
    "command": one(command(1, "/hermes"), command(2, "/model")),
    "unknown_command": one(command(1, "/other"), frames=0, heard=0),
    "click": one(click(1, "hermes_approve_once"), click(2, "hermes_clarify_choice_12")),
    "unknown_click": one(click(1, "something"), frames=0, heard=0),
    "click_without_button": one(click(1, "x", actions=[]), frames=0, heard=0),
    "old_click": one(envelope(1, "interactive", {"type": "interactive_message", "callback_id": "hermes_approve_once", "actions": [{"name": "a", "value": "b"}], "user": {"id": "U1"}, "team": {"id": "T1"}})),
    "dialog": one(envelope(1, "interactive", {"type": "dialog_submission", "callback_id": "hermes_approve_once", "submission": {"a": "b"}, "user": {"id": "U1"}, "team": {"id": "T1"}})),
    "form": one(form(1, "hermes_vault_code_submit")),
    "closed_form": one(form(1, "hermes_vault_code_submit", "view_closed"), frames=0, heard=0),
    "shortcut": one(envelope(1, "interactive", {"type": "shortcut", "callback_id": "hermes_approve_once", "user": {"id": "U1"}}), frames=0, heard=0),
    "no_listener": one(event(1, person()), listeners=[], frames=0, heard=0),
    "event_without_type": one(event(1, {"user": "U1"}), frames=0, heard=0),
    "challenge": one(envelope(1, "events_api", {"type": "url_verification", "challenge": "abc"}), heard=0),
    "ssl_check": one(envelope(1, "events_api", {"ssl_check": "1", "token": "x"}), heard=0),
    "app_is_gone": one(event(1, {"type": "app_uninstalled"})),
    "text_payload": one(envelope(1, "events_api", "some text"), frames=0, heard=0),
    "number_payload": one(envelope(1, "events_api", 5), event(2, person()), frames=1, heard=1),
    "no_envelope": one({"type": "events_api", "payload": {}}, {"envelope_id": "e1"}, event(2, person()), frames=1, heard=1),
    "no_json": one("pong", "", "{broken", "[1]", event(2, person()), frames=1, heard=1),
    "half_letters": one('{"type": "events_api", "envelope_id": "e1", "payload": {"type": "event_callback", "event": {"type": "message", "text": "a\\ud83d"}}}'),
    "number_as_id": one({**event(1, person()), "envelope_id": 7}),
    # What a listener does
    "answer_text": one(command(1, "/a"), listeners=[listen("a", "command", "text", **{"is": "/a"})]),
    "answer_two_times": one(command(1, "/a"), listeners=[listen("a", "command", "text_text", **{"is": "/a"})]),
    "answer_late": one(command(1, "/a"), event(2, person()), listeners=[listen("a", "command", "late", **{"is": "/a"}), *ALL]),
    "answer_never": one(command(1, "/a"), frames=0, rest=3.6, listeners=[listen("a", "command", "nothing", **{"is": "/a"})]),
    "answer_never_then_next": one(command(1, "/a"), heard=2, listeners=[listen("a", "command", "nothing", **{"is": "/a"}), listen("b", "command", **{"has": "/"})]),
    "answer_too_late": one(command(1, "/a"), frames=0, rest=4.6, listeners=[listen("a", "command", "too_late", **{"is": "/a"})]),
    "fails": one(command(1, "/a"), event(2, person()), frames=1, listeners=[listen("a", "command", "fail", **{"is": "/a"}), *ALL]),
    "fails_later": one(command(1, "/a"), event(2, person()), listeners=[listen("a", "command", "late_fail", **{"is": "/a"}), *ALL]),
    "event_fails": one(event(1, person()), event(2, person()), listeners=[listen("a", "event", "fail", **{"is": "message"})]),
    "event_without_answer": one(event(1, person()), listeners=[listen("a", "event", "nothing", **{"is": "message"})]),
    "first_one_wins": one(event(1, person()), listeners=[listen("a", "event", **{"has": "mess"}), listen("b", "event", **{"is": "message"})]),
    # Who the bot is
    "no_login": one(event(1, person()), command(2, "/new"), heard=0, auth=[{"ok": False, "error": "account_inactive"}] * 2),
    "login_works_later": one(event(1, person()), frames=1, heard=0, auth=[{"ok": False, "error": "x"}], after=[["send", event(2, person())], ["frames", 2], ["heard", 1]]),
    "login_breaks": one(event(1, person()), frames=0, heard=0, auth=["drop", "drop"], rest=2),
    # The connection
    "slack_wants_a_new_one": {"steps": [["connect"], ["send", HELLO], ["send", event(1, person())], ["frames", 1], ["send", {"type": "disconnect", "reason": "refresh_requested"}], ["connect"], ["send", HELLO], ["send", event(2, person())], ["frames", 1], ["connected"]]},
    "slack_closes": {"steps": [["connect"], ["send", event(1, person())], ["frames", 1], ["close"], ["connect"], ["send", event(2, person())], ["frames", 1], ["connected"]]},
    "connection_breaks": {"steps": [["connect"], ["send", event(1, person())], ["frames", 1], ["drop"], ["connect"], ["send", event(2, person())], ["frames", 1], ["connected"]]},
    "connection_is_silent": {"steps": [["connect"], ["send", event(1, person())], ["frames", 1], ["mute"], ["connect"], ["send", event(2, person())], ["frames", 1], ["connected"]]},
    "late_answer_on_the_new_one": {"listeners": [listen("a", "command", "slow", **{"is": "/a"})], "steps": [["connect"], ["send", command(1, "/a")], ["heard", 1], ["send", {"type": "disconnect", "reason": "warning"}], ["connect"], ["frames", 1]]},
    "no_address_at_first": {"open": [{"ok": False, "error": "internal_error"}], "steps": [["connect"], ["send", event(1, person())], ["frames", 1], ["connected"]]},
    "too_many_at_first": {"open": ["ratelimited"], "steps": [["connect"], ["send", event(1, person())], ["frames", 1], ["connected"]]},
    "answers_pings": {"steps": [["connect"], ["rest", 3.5], ["send", event(1, person())], ["frames", 1], ["connected"]]},
    "stops": {"steps": [["connect"], ["send", event(1, person())], ["frames", 1], ["connected"], ["stop"], ["connected"], ["rest", 1.5]]},
}


class Server:
    def __init__(self, case):
        self.open, self.auth = list(case.get("open", [])), list(case.get("auth", []))
        self.calls, self.connections, self.muted = [], [], []
        self.changed = asyncio.Event()

    async def start(self):
        app = web.Application()
        app.router.add_post("/api/{method}", self.call)
        app.router.add_get("/link", self.link)
        self.runner = web.AppRunner(app, shutdown_timeout=0.1)
        await self.runner.setup()
        site = web.TCPSite(self.runner, "127.0.0.1", 0)
        await site.start()
        self.host = f"127.0.0.1:{site._server.sockets[0].getsockname()[1]}"

    async def call(self, request):
        method = request.match_info["method"]
        await request.read()
        self.calls.append([method, request.headers.get("Authorization"), dict(request.query)])
        script = self.open if method == "apps.connections.open" else self.auth
        if script:
            answer = script.pop(0)
        elif method == "apps.connections.open":
            answer = {"ok": True, "url": f"ws://{self.host}/link?ticket={len(self.connections) + 1}"}
        else:
            answer = BOT
        if answer == "drop":
            request.transport.abort()
        if answer == "ratelimited":
            return web.json_response({"ok": False, "error": answer}, status=429, headers={"Retry-After": "1"})
        return web.json_response(answer)

    async def link(self, request):
        socket = web.WebSocketResponse(autoping=False)
        await socket.prepare(request)
        seen = {"ticket": request.query["ticket"], "frames": [], "pings": 0, "socket": socket, "request": request}
        self.connections.append(seen)
        self.changed.set()
        async for message in socket:
            if message.type == aiohttp.WSMsgType.PING:
                if len(self.connections) in self.muted:
                    continue
                seen["pings"] += 1
                await socket.pong(message.data)
            elif message.type == aiohttp.WSMsgType.TEXT:
                seen["frames"].append(json.loads(message.data))
                self.changed.set()
        return socket

    async def until(self, ready):
        async with asyncio.timeout(20):
            while not ready():
                self.changed.clear()
                await self.changed.wait()


def make_app(case, server, heard):
    from slack_bolt.adapter.socket_mode.async_handler import AsyncSocketModeHandler
    from slack_bolt.async_app import AsyncApp
    from slack_sdk.web.async_client import AsyncWebClient

    token = case.get("token", "xoxb-1")
    app = AsyncApp(client=AsyncWebClient(token=token, base_url=f"http://{server.host}/api/"))

    def make(listener):
        async def handler(ack, payload):
            heard.append([listener["name"], payload])
            server.changed.set()
            match listener["does"]:
                case "ack":
                    await ack()
                case "text":
                    await ack(text="only you", response_type="ephemeral")
                case "text_text":
                    await ack(text="one")
                    await asyncio.sleep(0.2)
                    await ack(text="two")
                case "errors":
                    await ack(response_action="errors", errors={"code": "wrong"})
                case "late" | "late_fail":
                    await asyncio.sleep(0.5)
                    await ack()
                    if listener["does"] == "late_fail":
                        await asyncio.sleep(0.2)
                        raise ValueError("no")
                case "slow":
                    await asyncio.sleep(1.5)
                    await ack()
                case "too_late":
                    await asyncio.sleep(3.5)
                    await ack()
                case "fail":
                    raise ValueError("no")

        handler.__name__ = listener["name"]
        return handler

    for listener in case.get("listeners", ALL):
        name = listener.get("is") or re.compile(listener["has"])
        getattr(app, listener["wants"])(name)(make(listener))
    return AsyncSocketModeHandler(app, "xapp-1", ping_interval=INTERVAL)


async def record(case):
    server, heard, connected = Server(case), [], []
    await server.start()
    handler = make_app(case, server, heard)
    task = asyncio.create_task(handler.start_async())
    here = -1
    for step in [*case["steps"], *case.get("after", [])]:
        connection = server.connections[here] if here >= 0 else None
        match step:
            case ["connect"]:
                here += 1
                await server.until(lambda: len(server.connections) > here)
            case ["send", message]:
                await connection["socket"].send_str(message if isinstance(message, str) else json.dumps(message))
            case ["frames", count]:
                await server.until(lambda: len(connection["frames"]) >= count)
            case ["heard", count]:
                await server.until(lambda: len(heard) >= count)
            case ["close"]:
                await connection["socket"].close()
            case ["drop"]:
                connection["request"].transport.abort()
            case ["mute"]:
                server.muted.append(here + 1)
            case ["rest", seconds]:
                await asyncio.sleep(seconds)
            case ["connected"]:
                connected.append(await handler.client.is_connected())
            case ["stop"]:
                await handler.close_async()
    result = {
        "calls": server.calls,
        "connections": [{"ticket": one["ticket"], "frames": one["frames"]} for one in server.connections],
        "heard": heard,
        "connected": connected,
    }
    if any(step[0] == "rest" and step[1] == 3.5 for step in case["steps"]):
        result["pings"] = server.connections[0]["pings"] >= 3
    task.cancel()
    await handler.close_async()
    await server.runner.cleanup()
    return {"listeners": ALL, **case, "result": result}


async def main():
    done = await asyncio.gather(*(record(case) for case in CASES.values()), return_exceptions=True)
    for name, result in zip(CASES, done):
        if isinstance(result, BaseException):
            raise SystemExit(f"{name}: {result!r}")
    text = json.dumps(dict(zip(CASES, done)), indent=1, ensure_ascii=False) + "\n"
    # Rust has no half letters. It reads one as U+FFFD.
    text = text.encode("utf-16", "surrogatepass").decode("utf-16", "replace")
    (HERE / "live.json").write_text(text)


if __name__ == "__main__":
    logging.basicConfig(level=os.environ.get("LOG", "CRITICAL"))
    # The library takes a proxy from the environment, and the server is on this computer.
    for name in [name for name in os.environ if name.lower().endswith("_proxy")]:
        del os.environ[name]
    asyncio.run(main())
