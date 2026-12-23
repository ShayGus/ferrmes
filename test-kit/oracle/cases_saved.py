"""What a chat keeps in the database, and how it goes on after a restart."""
import contextlib
import json
import sqlite3

from cases_life import a_turn_that_waits, case
from world import text

HELLO = {"Hello one": text("Good morning"), "Hello two": text("Good evening"), "Hello three": text("Good night")}
WAIT = {"Wait please": {**text("It is done"), "hold": True}, "Hello two": text("Good evening")}


def again(world, signal="SIGTERM"):
    """Ends the gateway and starts it again."""
    world.signal(signal)
    world.process.wait(60)
    world.start()
    return world.connect()


def turn(client, chat, question, **more):
    """Asks and waits for the end of the turn. Returns the receipt."""
    receipt = client.ask(chat, question, **more)
    while client.event("message.complete")["payload"].get("admission_id") != receipt["admission_id"]:
        pass
    return client.call("prompt.receipt", session_id=chat, admission_id=receipt["admission_id"], include_result=True)


def view(snapshot):
    """What a client gets for a chat, without the settings of the chat."""
    if "error" in snapshot:
        return snapshot
    return {key: value for key, value in snapshot.items() if key != "info"}


def rows(world, table, *columns, where="1", order="rowid"):
    """The rows of a table. The text of a JSON column is read."""
    with contextlib.closing(sqlite3.connect(f"file:{world.home}/state.db?mode=ro", uri=True)) as base:
        # A gateway takes the mark of a turn away shortly after the client got the end of the turn.
        marked = "SELECT 1 FROM gateway_routing WHERE json_extract(entry_json, '$.active_turn_token') IS NOT NULL"
        world.until(lambda: not base.execute(marked).fetchall())
        found = base.execute(f"SELECT {', '.join(columns)} FROM {table} WHERE {where} ORDER BY {order}").fetchall()
    return [{name: readable(name, value) for name, value in zip(columns, row)} for row in found]


def readable(name, value):
    """The value of a column. The order of the names in a JSON text has no meaning, so the text is read, also inside."""
    if type(value) is bytes:
        return value.hex()
    if type(value) is str and (name.endswith("_json") or name in ("display_metadata", "value")) and value:
        value = json.loads(value)
    if type(value) is dict:
        return {key: readable(key, inner) for key, inner in value.items()}
    return value


def asked(world):
    """The messages that the model got with the last question, without the instructions of Hermes."""
    return [{"role": m["role"], "content": m["content"]} for m in world.model.bodies[-1]["messages"] if m["role"] != "system"]


@case(HELLO)
def a_chat_goes_on_after_a_restart(world):
    client = world.connect()
    chat = client.chat()
    first, second = turn(client, chat, "Hello one"), turn(client, chat, "Hello two")
    before = client.call("session.resume", session_id=chat)
    client = again(world)
    after = client.call("session.resume", session_id=chat)
    same = client.call("prompt.receipt", session_id=chat, admission_id=first["admission_id"], include_result=True)
    third = turn(client, chat, "Hello three")
    return {"before": view(before), "after": view(after), "first": first, "second": second, "first again": same,
            "third": third, "model gets": asked(world), "end": view(client.call("session.resume", session_id=chat))}


@case(HELLO)
def the_rows_of_a_chat(world):
    client = world.connect()
    chat = client.chat()
    turn(client, chat, "Hello one")
    turn(client, chat, "Hello two", api_text="Hello two, with more")
    return {
        "session": rows(world, "sessions", "id", "source", "created_source", "user_id", "session_key", "chat_id", "chat_type",
                        "origin_json", "model", "parent_session_id", "ended_at", "end_reason", "message_count", "tool_call_count",
                        "input_tokens", "output_tokens", "cwd", "billing_provider", "billing_base_url", "api_call_count",
                        "profile_name", "runtime_generation", "runtime_revision"),
        "messages": rows(world, "messages", "id", "session_id", "role", "content", "finish_reason", "platform_message_id",
                         "active", "compacted", "observed", "api_content", "display_kind", "display_metadata", "display_order",
                         "token_count"),
        "admissions": rows(world, "session_admissions", "seq", "request_id", "principal_id", "target_session_id", "lineage_json",
                           "payload_json", "intent", "status", "outcome", "owner_epoch", "generation", "transcript_mark"),
        "routes": rows(world, "gateway_routing", "scope", "session_key", "entry_json", order="scope"),
        "receipt": rows(world, "state_meta", "key", "value", where="key LIKE 'gateway.local_policy%'"),
        "model": rows(world, "session_model_usage", "model", "billing_provider", "billing_base_url", "task", "api_call_count",
                      "input_tokens", "output_tokens", where="task = ''"),
        "version": rows(world, "schema_version", "version"),
        "epoch": rows(world, "runtime_epoch", "singleton", "epoch"),
    }


@case(HELLO)
def the_same_requests_after_a_restart(world):
    client = world.connect()
    chat = client.chat()
    first = turn(client, chat, "Hello one")
    client = again(world)
    found = client.call("session.create", request_id="chat", source="cli")
    other = client.call("session.create", request_id="chat", source="cli", model="other")
    receipt = client.ask(chat, "Hello one")
    conflict = client.call("prompt.submit", session_id=chat, input_id="i-Hello one", text="Another text")
    return {"chat again": view(found), "changed chat": other, "message": first, "message again": receipt,
            "changed message": conflict}


@case(HELLO)
def a_chat_without_messages_after_a_restart(world):
    chat = world.connect().chat()
    client = again(world)
    return {"chat": view(client.call("session.resume", session_id=chat)), "answer": turn(client, chat, "Hello one")}


@case(HELLO)
def names_of_chats(world):
    client = world.connect()
    chat = client.chat()
    turn(client, chat, "Hello one")
    client = again(world)
    return {"short name": view(client.call("session.resume", session_id=chat[:22])),
            "shorter name": client.call("session.resume", session_id=chat[:21]),
            "unknown name": client.call("session.resume", session_id="local-" + "0" * 64),
            "unknown short name": client.call("session.resume", session_id="local-" + "0" * 16),
            "no name": client.call("session.resume", session_id="")}


@case(WAIT)
def a_crash_in_a_turn(world):
    client, chat = a_turn_that_waits(world)
    waiting = client.ask(chat, "Hello two")
    client = again(world, "SIGKILL")
    found = client.call("session.resume", session_id=chat)
    lost = found["pending"][0]
    wrong = client.call("prompt.resolve_unknown", session_id=chat, admission_id=lost["admission_id"], execution_generation=7)
    of_waiting = client.call("prompt.resolve_unknown", session_id=chat, admission_id=waiting["admission_id"], execution_generation=1)
    resolved = client.call("prompt.resolve_unknown", session_id=chat, admission_id=lost["admission_id"], execution_generation=1)
    client.event("message.complete")
    resolved_again = client.call("prompt.resolve_unknown", session_id=chat, admission_id=lost["admission_id"], execution_generation=1)
    return {"found": view(found), "wrong turn": wrong, "waiting message": of_waiting, "resolved": resolved,
            "resolved again": resolved_again, "model gets": asked(world),
            "end": view(client.call("session.resume", session_id=chat))}


@case(WAIT, config="agent:\n  restart_drain_timeout: 20\n")
def a_message_that_waits_during_a_restart(world):
    client, chat = a_turn_that_waits(world)
    waiting = client.ask(chat, "Hello two")
    world.signal("SIGTERM")
    world.until(lambda: world.state().get("gateway_state") == "draining")
    world.model.release()
    world.process.wait(60)
    client = world.start().connect()
    client.call("session.resume", session_id=chat)

    def answered():
        receipt = client.call("prompt.receipt", session_id=chat, admission_id=waiting["admission_id"], include_result=True)
        return receipt if receipt.get("status") == "terminal" else None
    return {"answer": world.until(answered), "chat": view(client.call("session.resume", session_id=chat))}


@case({"Hello one": text("Good morning"),
       "Bad": {"status": 400, "message": "this is not a good request", "headers": {}},
       "Long": {**text("The first part"), "finish": "length"},
       "Continue exactly": text(" and the second part"),
       "Refuse": {**text("I will not do that"), "finish": "content_filter"},
       "Wait please": {**text("It is done"), "hold": True},
       "Hello two": text("Good evening")})
def a_chat_with_turns_that_went_wrong(world):
    client = world.connect()
    chat = client.chat()
    ends = [turn(client, chat, question) for question in ("Hello one", "Bad", "Long", "Refuse")]
    client.ask(chat, "Wait please")
    world.until(lambda: world.model.asked[-1] == "Wait please")
    client.call("session.interrupt", session_id=chat, execution_generation=5)
    client.event("message.complete")
    ends.append(turn(client, chat, "Hello two"))
    before = client.call("session.resume", session_id=chat)
    last = asked(world)
    client = again(world)
    return {"ends": ends, "model gets": last, "before": view(before), "after": view(client.call("session.resume", session_id=chat))}


@case({"Continue exactly": text("The rest"), "cut off by a network error": text("sentence"),
       "Cut early": {**text(""), "finish": "length"},
       "Break off": {**text("Half of a"), "breaks": True},
       "Say nothing": text(""),
       "Repeat": {**text("The same words come again and again in this answer. " * 40), "finish": "length"},
       "Stall": {**text("Only the start"), "stalls": True},
       "Hello two": text("Good evening")})
def the_rows_of_unusual_answers(world):
    client = world.connect()
    chat = client.chat()
    ends = [turn(client, chat, question) for question in ("Cut early", "Break off", "Say nothing", "Repeat")]
    stalled = client.ask(chat, "Stall")
    while not client.event("message.delta")["payload"]["text"].endswith("start"):
        pass
    client.call("session.interrupt", session_id=chat, execution_generation=5)
    client.event("message.complete")
    ends.append(client.call("prompt.receipt", session_id=chat, admission_id=stalled["admission_id"], include_result=True))
    ends.append(turn(client, chat, "Hello two"))
    return {"ends": ends, "model gets": asked(world), "chat": view(client.call("session.resume", session_id=chat)),
            "rows": rows(world, "messages", "id", "role", "content", "finish_reason", "active", "compacted", "display_kind")}


@case({"output length limit": {**text("another part"), "finish": "length"},
       "cut off by a network error": {"status": 400, "message": "this is not a good request", "headers": {}},
       "Never complete": {**text("The first part"), "finish": "length"},
       "Break and fail": {**text("Half of a"), "breaks": True},
       "Hello two": text("Good evening")})
def the_rows_of_answers_that_stay_incomplete(world):
    client = world.connect()
    chat = client.chat()
    ends = [turn(client, chat, question) for question in ("Never complete", "Break and fail", "Hello two")]
    return {"ends": ends, "model gets": asked(world), "chat": view(client.call("session.resume", session_id=chat)),
            "rows": rows(world, "messages", "id", "role", "content", "finish_reason", "active", "compacted", "display_kind",
                         "display_metadata")}


@case(HELLO)
def another_text_for_the_model(world):
    client = world.connect()
    chat = client.chat()
    turn(client, chat, "Hello one", api_text=" Hello one, with more ")
    turn(client, chat, " Hello two ", api_text="Hello two")
    client = again(world)
    client.call("session.resume", session_id=chat)
    turn(client, chat, "Hello three")
    return {"model gets": asked(world), "rows": rows(world, "messages", "id", "role", "content", "api_content")}
