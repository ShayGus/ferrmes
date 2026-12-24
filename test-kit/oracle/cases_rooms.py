"""A room, where the agents of two profiles talk with a person, and the task board, where agents take the work."""
import re

from cases_apps import case
from fake_llm import tools
from world import text

MEMBERS = [{"member_id": "host", "profile": "default", "handle": "host"},
           {"member_id": "helper", "profile": "work", "handle": "helper"}]
GHOST = {"member_id": "ghost", "profile": "ghost", "handle": "ghost"}


class Room:
    """The room `lab`, as the desktop app uses it."""

    def __init__(self, client):
        self.client, self.count = client, 0

    def call(self, verb, **params):
        return self.client.call(f"groups.{verb}", **{"room_id": "lab", **params})

    def says(self, text):
        self.count += 1
        return self.call("send", event_id=f"line-{self.count}", payload={"text": text, "thread_id": "main"})

    def log(self):
        return self.call("log")["events"]

    def ends(self):
        """How many talks of the room ended."""
        return sum(event["kind"] == "room.activity" for event in self.log())


@case({"what do you see": text("I see a room."), "Hello all": text("Hello Ann."),
       "one more thing": {**text("Too late."), "hold": True}, "Hello again": text("I am back.")})
def two_agents_in_a_room(apps):
    world = apps.world
    world.hermes("profile", "create", "work", "--no-alias", "--no-skills")
    work = world.home / "profiles/work"
    apps.config({}, home=work)
    apps.start(gateway={"multiplex_profiles": True}, hosted_rooms={"profiles": {"work": str(work)}})
    room = Room(world.connect())
    made = {"room": room.call("create", name="Lab", members=MEMBERS),
            "again": room.call("create", name="Lab", members=MEMBERS),
            "with an agent that nobody knows": room.call("create", room_id="x", name="X", members=[*MEMBERS, GHOST])}
    sent = [room.says("@helper what do you see?")]
    world.until(lambda: room.ends() == 1)
    sent += [room.says("Hello all")]
    world.until(lambda: room.ends() == 2)
    sent += [room.says("@host one more thing")]
    world.until(lambda: "one more thing" in world.model.asked)
    stopped = room.call("stop", cancel_id="stop-1")
    world.model.release()
    world.until(lambda: any(event["kind"] == "turn.cancelled" for event in room.log()))
    code = apps.restart()
    room.client = world.connect()
    sent += [room.says("@host Hello again")]
    world.until(lambda: room.ends() == 3)
    result = {"made": made, "sent": sent, "stopped": stopped, "exit code": code, "log": room.call("log"),
              "state": room.call("state"), "list": room.client.call("groups.list"), "asked": world.model.asked}
    gone = room.call("disband")
    gone["tombstone"]["disbanded_at"] = "<time>"
    return {**result, "gone": gone, "after the end": room.says("Hello")}


@case({"work kanban task": [tools(("kanban_complete", {"summary": "The wall is blue."})), text("It is ready."),
                            tools(("kanban_block", {"reason": "Which colour?"})), text("I wait.")]})
def a_task_board(apps):
    hermes, bot = apps.world.hermes, apps.bot
    apps.start(kanban={"dispatch_interval_seconds": 1})
    apps.ann.says("/kanban create 'Paint the wall' --assignee default")
    bot.wait("The wall is blue")
    bot.wait("Side answer")  # the agent of the chat reads the result too
    apps.ann.says("/kanban create 'Paint the door' --assignee default")
    bot.wait("Which colour")
    bot.wait("Side answer", 2)
    apps.world.until(lambda: len(apps.world.model.asked) == 4)
    apps.ann.says("/kanban list")
    bot.wait("Paint the door")
    result = {"sent": bot.sent, "list": hermes("kanban", "list"), "asked": apps.world.model.asked,
              "chats": apps.rows("select source, message_count from sessions")}
    return without_ids(result)


def without_ids(value):
    if type(value) is dict:
        return {key: without_ids(item) for key, item in value.items()}
    if type(value) is list:
        return list(map(without_ids, value))
    return re.sub(r"\bt(\\*_)[0-9a-f]{8}\b", r"t\1<task>", value) if type(value) is str else value
