"""Slack and Discord: a person writes, permits a command, uses a command of Hermes, and goes on after a restart."""
import contextlib
import json
import os
from pathlib import Path

import cases_apps
from false_discord import Discord
from false_slack import Slack
from world import CASES, World

HOSTS = Path(__file__).resolve().parent / "false_hosts"


class App:
    """A gateway with one chat app."""

    def __init__(self, command, name, server):
        self.server = server
        env = {**server.env, "PYTHONPATH": str(HOSTS), "GATEWAY_ALLOW_ALL_USERS": "true"}
        self.world = World(command, {**cases_apps.REPLIES, **server.REPLIES}, env=env)
        if server.programs:
            self.world.more_env["PATH"] = f"{self.world.bin}:{server.programs}:{os.environ['PATH']}"
        settings = {"approvals": {"mode": "manual"}, "platforms": {name: server.settings}, **server.more_settings}
        self.world.config("".join(f"{key}: {json.dumps(value)}\n" for key, value in settings.items()))

    def restart(self):
        self.world.marker(".gateway-planned-stop.json")
        self.world.signal("SIGTERM")
        code = self.world.process.wait(60)
        self.server.line = None
        self.world.start()
        return code

    def close(self):
        self.world.close()
        self.server.close()


def case(name, server):
    def add(steps):
        def run(command):
            with contextlib.closing(App(command, name, server())) as app:
                app.world.start()
                return cases_apps.clean(app.world.clean(steps(app, app.server)))
        CASES[steps.__name__] = run
        return steps
    return add


def talk(app, chat, status):
    chat.says("Hello bot")
    chat.wait("Hi there")
    chat.rest()
    chat.says("Delete it")
    chat.wait("rm -rf")
    chat.rest()
    chat.presses("Once")
    chat.wait("It is gone")
    chat.rest()
    status()
    chat.wait("Gateway Status")
    chat.rest()
    code = app.restart()
    chat.says("Again")
    chat.wait("I remember")
    chat.rest()
    return seen(app, chat, code)


def each_one_time(signs):
    """The signs of Slack that the bot works. The name of a running command shows only when an answer takes longer than 2 seconds."""
    signs = [sign for sign in signs if not sign.get("status", "").startswith("is running")]
    return [json.loads(sign) for sign in sorted({json.dumps(sign, sort_keys=True) for sign in signs})]


def seen(app, chat, code):
    messages, signs = [], {}
    for sent in chat.sent:
        # A reaction and a message do not wait for each other, so only the order of the same kind counts.
        (messages if sent["do"].startswith(chat.MESSAGES) else signs.setdefault(sent["do"], [])).append(sent)
    for do in signs:
        if do.endswith(".setStatus"):  # the time decides how often it comes
            signs[do] = each_one_time(signs[do])
    questions = [[m["content"] for m in body["messages"] if m["role"] == "user"] for body in app.world.model.bodies]
    return {"messages": messages, "signs": signs, "exit code": code, "questions": questions}


@case("slack", Slack)
def a_person_writes_in_slack(app, chat):
    return talk(app, chat, lambda: chat.uses("/hermes", "status"))


@case("discord", Discord)
def a_person_writes_in_discord(app, chat):
    return talk(app, chat, lambda: chat.uses("status"))
