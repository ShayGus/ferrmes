"""Mattermost, Buzz and A2A: a person writes, permits a command, uses a command of Hermes, and goes on after a restart."""
import json
import time

from cases_chat_apps import case, seen
from cases_small_apps import talk
from chat_server import PATIENCE
from false_team_apps import A2A, Buzz, Mattermost, SafeA2A


@case("mattermost", Mattermost)
def a_person_writes_in_mattermost(app, chat):
    return talk(app, chat)


@case("buzz", Buzz)
def a_person_writes_in_buzz(app, chat):
    return talk(app, chat)


@case("a2a", A2A)
def a_person_writes_over_a2a(app, chat):
    """Hermes marks each text as the text of a stranger, so there are no commands, and nobody can give a permission."""
    chat.says("Hello bot")
    chat.wait("Hi there")
    chat.rest()
    chat.says("Look there")
    chat.wait("There is something")
    chat.rest()
    code = app.restart()
    chat.says("Again")
    chat.wait("I remember")
    chat.rest()
    return seen(app, chat, code)


@case("a2a", SafeA2A)
def agents_use_all_of_a2a(app, chat):
    """Ann has a token and may write, Ben has a token and may not, and others have no token."""
    def do(method, params, key="token-of-ann", **headers):
        chat.keep(method, chat.calls(method, params, Authorization=f"Bearer {key}", **headers))

    hello = chat.message("Hello bot")
    for path in ("/.well-known/agent-card.json", "/.well-known/agent.json", "/health", "/nothing"):
        chat.keep(path, chat.asks("GET", path))
    chat.keep("health", chat.asks("GET", "/health", Authorization="Bearer token-of-ann"))
    chat.keep("broken", chat.asks("POST", "/", "{", Authorization="Bearer token-of-ann"))
    chat.keep("a list", chat.asks("POST", "/", "[]", Authorization="Bearer token-of-ann"))
    do("SendMessage", hello, "wrong")
    do("SendMessage", hello, "token-of-ben")
    do("SendMessage", hello, **{"A2A-Version": "0.3"})
    do("SendMessage", ["Hello bot"])
    do("Nothing", {})
    do("SendMessage", chat.message(""))
    do("SendMessage", {"message": {**hello["message"], "contextId": "../ann"}})
    do("SendMessage", hello, **{"A2A-Version": "1.0"})
    do("message/send", {"message": {"role": "user", "contextId": "old", "parts": [{"kind": "text", "text": "Look there"}]}})
    do("SendStreamingMessage", chat.message("Again"))
    task = chat.tasks()[-1]
    do("GetTask", {"id": task})
    do("tasks/get", {"id": "task-0"})
    do("ListTasks", {"contextId": "ann", "includeArtifacts": True})
    do("tasks/list", {"pageSize": 1})
    do("CancelTask", {"id": task})
    do("SubscribeToTask", {"id": task})
    config = {"taskId": task, "pushNotificationConfig": {"url": "https://ann.example.com/ready"}}
    do("CreateTaskPushNotificationConfig", {"taskId": task})
    do("CreateTaskPushNotificationConfig", config)
    do("GetTaskPushNotificationConfig", {"taskId": task})
    do("ListTaskPushNotificationConfigs", {"taskId": task})
    do("DeleteTaskPushNotificationConfig", {"taskId": task})
    do("ListTaskPushNotificationConfigs", {"taskId": task})
    chat.says("Delete it")
    end = time.monotonic() + PATIENCE
    while "Delete it" not in str(app.world.model.bodies):
        assert time.monotonic() < end, "the model did not get the message"
        time.sleep(0.1)
    time.sleep(3)  # now the bot waits for a permission
    do("ListTasks", {"status": "TASK_STATE_WORKING"})
    do("CancelTask", {"id": chat.tasks()[-1]})
    chat.wait('"to": "Delete it"')
    files = {file.name: [json.loads(line) for line in file.read_text().splitlines()]
             for file in sorted(app.world.home.glob("a2a_conversations/*.jsonl"))}
    return {**seen(app, chat, None), "files": chat.plain(files), "metrics": sorted(chat.asks("GET", "/metrics")[1])}
