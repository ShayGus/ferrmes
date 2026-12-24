"""What happens when the agent asks the person something: a question, or whether it may run a command."""
import cases_apps
from cases_life import case
from fake_llm import tools
from world import text

COLOR = {"questions": [{"question": "Which color?", "choices": ["Red", "Blue"]}]}
NAME = {"questions": [{"question": "Which name?"}]}
REPLIES = {
    "Paint it": [tools(("clarify", COLOR)), text("I use this color.")],
    "Name it": [tools(("clarify", NAME)), text("I use this name.")],
    "Delete it": [tools(("terminal", {"command": "rm -rf /tmp/hko-nothing && echo it-works-$((40+2))"})), text("I looked at it.")],
    "Delete more": [tools(("terminal", {"command": "rm -rf /tmp/hko-other && echo it-works-$((40+3))"})), text("I looked again.")],
}


def tool(world):
    """What the model got from the last tool."""
    return [m["content"] for m in world.model.bodies[-1]["messages"] if m["role"] == "tool"][-1]


def number(event):
    """The numbers that an answer to this question needs. The number of the question is new in each run."""
    payload = event["payload"]
    return {"session_id": event["session_id"], "execution_generation": payload["execution_generation"], "prompt_id": payload["prompt_id"]}


def view(value):
    """An event or an answer without what is new in each run."""
    if type(value) is not dict:
        return value
    return {key: "<new>" if key in ("prompt_id", "request_id", "deadline_at") else view(item)
            for key, item in value.items() if key not in ("usage", "seq")}


@case(REPLIES, config="approvals:\n  mode: manual\n")
def a_client_answers_a_question(world):
    client, other = world.connect(), world.connect()
    chat = client.chat()
    other.call("session.resume", session_id=chat)
    found = {}
    for question, kind, answer in (("Paint it", "clarify", {"answer": "Blue"}), ("Name it", "clarify", {"answer": "Something else"}),
                                   ("Delete it", "approval", {"choice": "once"}), ("Delete more", "approval", {"choice": "deny"})):
        client.ask(chat, question)
        asked, method = client.event(f"{kind}.request"), f"{kind}.respond"
        found[question] = {
            "question": view(asked), "the other client": view(other.event(f"{kind}.request")),
            "wrong number": view(client.call(method, **{**number(asked), "prompt_id": "nothing"}, **answer)),
            "answer": view(client.call(method, **number(asked), **answer)), "again": view(other.call(method, **number(asked), **answer)),
            "settled": view(other.event(f"{kind}.settled")), "end": view(client.event("message.complete")), "tool": tool(world)}
    return found


@case(REPLIES)
def a_stop_ends_a_question(world):
    client = world.connect()
    chat = client.chat()
    client.ask(chat, "Paint it")
    asked = client.event("clarify.request")
    stop = client.call("session.interrupt", session_id=chat, execution_generation=asked["payload"]["execution_generation"])
    return {"stop": stop, "settled": view(client.event("clarify.settled")), "end": view(client.event("message.complete"))}


@cases_apps.case(REPLIES)
def a_person_answers_a_question_in_telegram(apps):
    bot, ann = apps.bot, apps.ann
    apps.start()
    ann.says("Paint it")
    ann.presses(bot.wait("callback_data"), "2")
    bot.wait("I use this color")
    found = [tool(apps.world)]
    ann.says("Name it")
    bot.wait("Which name?")
    ann.says("Something else")
    bot.wait("I use this name")
    return {"sent": bot.sent, "tools": [*found, tool(apps.world)]}
