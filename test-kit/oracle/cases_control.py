"""What the control socket answers: to good questions, to wrong ones, and to a program that updates Hermes."""
import json

from cases_life import HELD, a_turn_that_waits, case
from world import text

BIG = "x" * 70_000

ENVELOPES = {
    "an unknown verb": {"protocol": 1, "id": 7, "verb": "rescan"},
    "a verb with quotes": {"protocol": 1, "verb": "it's \"new\"\n"},
    "no verb": {"protocol": 1, "id": "a"},
    "a verb that is a number": {"protocol": 1, "verb": 5},
    "a verb that is a list": {"protocol": 1, "verb": ["status", None, True, 1.5]},
    "no protocol": {"verb": "active-work"},
    "another protocol": {"protocol": 2, "verb": "active-work"},
    "one more field": {"protocol": 1, "verb": "active-work", "more": 1},
    "parameters that are a list": {"protocol": 1, "verb": "active-work", "params": [1]},
    "the id is null": {"protocol": 1, "verb": "active-work", "id": None},
    "the id is zero": {"protocol": 1, "verb": "active-work", "id": 0},
    "the id is a list": {"protocol": 1, "verb": "active-work", "id": [1, {"a": 2}]},
}
LINES = {
    "an empty line": b"\n", "nothing": b"", "no JSON": b"hello\n", "half a JSON": b'{"verb": "status"\n', "a list": b"[1]\n",
    "a text": b'"status"\n', "null": b"null\n", "not UTF-8": b'{"verb": "\xff"}\n', "two lines": b'{"verb": "active-work"}\n{"verb": "status"}\n',
    "a line that is too long": json.dumps({"verb": "active-work", "x": BIG}).encode() + b"\n",
}


def last_line(answer):
    return answer.decode().splitlines()


@case()
def the_form_of_a_request(world):
    found = {name: world.control(**request) if "verb" in request and set(request) <= {"verb"} else
             json.loads(world.raw(json.dumps(request).encode() + b"\n")) for name, request in ENVELOPES.items()}
    for name, line in LINES.items():
        found[name] = [json.loads(part) for part in last_line(world.raw(line))] if line else None
        for answer in found[name] or ():
            if "DecodeError" in answer.get("error", ""):
                # The rest of the text comes from the JSON library, and each library has its own texts.
                answer["error"] = answer["error"].partition(":")[0]
    return found


@case()
def tickets(world):
    who = world.ask("identify")
    good = {"profile_id": who["served_profiles"][0]["profile_id"], "instance_id": who["instance_id"], "purpose": "interactive"}
    login = 'auth:v1:["google","https://accounts.example","42"]'
    changes = {
        "good": {}, "for the profile": {"scope": "profile"}, "not in a restart": {"restart_wait": "refuse"},
        "another wait": {"restart_wait": "wait"}, "from the dashboard": {"via": "dashboard-login"}, "from elsewhere": {"via": "elsewhere"},
        "for me": {"subject": "uid:0"}, "for a login": {"subject": login}, "for a name": {"subject": "admin"}, "for nobody": {"subject": ""},
        "for a number": {"subject": 5}, "for a long name": {"subject": "auth:v1:" + "x" * 300}, "another gateway": {"instance_id": "x"},
        "another profile": {"profile_id": "/x"}, "another purpose": {"purpose": "x"}, "for a worker": {"purpose": "worker-adoption"},
        "another scope": {"scope": "x"}, "one more field": {"x": 1}, "no purpose": {"purpose": None},
    }
    found = {name: world.control("session-ticket", {**good, **change}) for name, change in changes.items()}
    found["no parameters"] = world.control("session-ticket")
    found["no protocol"] = json.loads(world.raw(json.dumps({"verb": "session-ticket", "params": good}).encode() + b"\n"))
    found["one more field outside"] = world.control("session-ticket", good, x=1)
    return found


@case()
def the_other_verbs_without_work(world):
    home = str(world.home)
    return {name: world.control(verb, params) for name, verb, params in [
        ("active work", "active-work", None), ("active work of a profile", "active-work", {"profile": "default"}),
        ("active work of another profile", "active-work", {"profile": "x"}),
        ("cancel an update", "cancel-update-pause", None),
        ("cancel the update of a store", "cancel-update-pause", {"store_pause": "a"}),
        ("update only if it waits", "pause-for-update", {"only_if_draining": True}),
        ("look for profiles", "rescan-profiles", None), ("serve a profile", "serve-profile", {"profile": "x"}),
        ("do not serve a profile", "unserve-profile", {"profile": "x"}),
        ("load the plugins", "reload-plugins", None), ("look at the chat apps", "reconcile-platforms", None),
        ("find the profile", "resolve-profile", {"home": home}), ("find another profile", "resolve-profile", {"home": "/x"}),
        ("find nothing", "resolve-profile", {}),
    ]}


@case()
def an_update_without_work(world):
    return {"answer": world.control("pause-for-update"), "end": world.ended()}


@case(HELD)
def an_update_waits_and_is_called_off(world):
    client, chat = a_turn_that_waits(world)
    found = {"asked": world.control("pause-for-update")}
    world.until(lambda: world.state()["restart_requested"])
    found["called off"] = world.control("cancel-update-pause")
    world.until(lambda: not world.state()["restart_requested"])
    found["called off again"] = world.control("cancel-update-pause")
    found["state"] = world.ask("status")
    world.model.release()
    client.event("message.complete")
    found["next"] = client.ask(chat, "And now")["status"]
    found["answer"] = client.event("message.complete")["payload"]["text"]
    return found


@case(HELD)
def an_update_asks_again(world):
    client, _ = a_turn_that_waits(world)
    found = [world.control("pause-for-update"), world.control("pause-for-update", {"only_if_draining": True}),
             world.control("cancel-update-pause")]
    world.model.release()
    client.event("message.complete")
    return found, world.ended()


@case(HELD)
def an_update_that_does_not_wait(world):
    client, chat = a_turn_that_waits(world)
    found = {"waits": world.control("pause-for-update"), "now": world.control("pause-for-update", {"force": True})}
    end = client.event("message.complete")["payload"]
    return {**found, "turn": [end["status"], end.get("text")], "end": world.ended()}


@case(HELD)
def an_update_joins_a_restart_that_waits(world):
    client, chat = a_turn_that_waits(world)
    world.signal("SIGUSR1")
    world.until(lambda: world.state()["restart_requested"])
    found = {"update": world.control("pause-for-update", {"store_pause": "a"}), "called off": world.control("cancel-update-pause", {"store_pause": "b"}),
             "called off by the store": world.control("cancel-update-pause", {"store_pause": "a"})}
    world.model.release()
    client.event("message.complete")
    return {**found, "end": world.ended()}


@case(HELD)
def an_update_with_a_name(world):
    client, _ = a_turn_that_waits(world)
    name = "4242\n1700000000\n"
    (world.home / ".hermes-update-in-progress").write_text(name)
    good = {"store_pause": name, "pid": world.process.pid, "started": world.birth()}
    found = {title: world.control("pause-for-update", {**good, **change}) for title, change in {
        "another name": {"store_pause": "x"}, "another process": {"pid": 1}, "another start": {"started": 1.5}, "good": {}}.items()}
    world.until(lambda: world.state()["restart_requested"])
    found["called off by nobody"] = world.control("cancel-update-pause", {"store_pause": "x"})
    found["called off"] = world.control("cancel-update-pause", {"store_pause": name})
    found["called off again"] = world.control("cancel-update-pause", {"store_pause": name})
    world.until(lambda: not world.state()["restart_requested"])
    world.model.release()
    client.event("message.complete")
    return found
