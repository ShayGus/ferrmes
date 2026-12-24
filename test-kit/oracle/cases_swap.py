"""The ways in which Hermes starts its gateway. With ferrmes, `World.ready` also checks that each one is ferrmes."""
import re

import cases_apps
from cases_life import case
from world import text


@case()
def the_commands_that_start_a_gateway(world):
    first, old = world.process, world.ready()
    world.process = world.begin("gateway", "restart")
    found = {"end at a restart": first.wait(60)}
    old = world.ready(old)
    first, world.process = world.process, world.begin("gateway", "run", "--quiet", "--replace")
    found["end at a replacement"] = first.wait(60)
    old = world.ready(old)
    first, world.process = world.process, None
    found["restart in the background"] = world.hermes("gateway", "restart", "--detach")
    found["end at that"] = first.wait(60)
    world.ready(old)
    code, *status = world.hermes("gateway", "status")
    found["status"] = [code, *(re.sub(r"(?<=PID: )\d+", "<pid>", text) for text in status)]
    found["stop"] = world.hermes("gateway", "stop")
    return found


@case({"Hello one": text("Good morning")}, by_installer=True)
def a_hermes_from_its_installer(world):
    client = world.connect()
    chat = client.chat()
    client.ask(chat, "Hello one")
    found = {"answer": client.event("message.complete")["payload"]["text"]}
    first, old = world.process, world.ready()
    world.process = world.begin("gateway", "restart")
    found["end at a restart"] = first.wait(60)
    world.ready(old)
    code, *status = world.hermes("gateway", "status")
    found["status"] = [code, *(re.sub(r"(?<=PID: )\d+", "<pid>", line) for line in status)]
    world.signal("SIGTERM")
    return found | world.ended()


@cases_apps.case()
def a_restart_from_a_chat(apps):
    apps.start()
    apps.ann.says("Hello bot")
    apps.bot.wait("Hi there")
    first, old, apps.world.process = apps.world.process, apps.world.ready(), None
    apps.ann.says("/restart")
    code = first.wait(60)
    apps.world.ready(old)
    apps.ann.says("Again")
    apps.bot.wait("I remember")
    return {"sent": apps.bot.sent, "exit code": code}
