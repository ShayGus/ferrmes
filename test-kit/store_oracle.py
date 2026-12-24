"""Asks the storage of Hermes v1.0.8 what is right for the Rust package `ferrmes-storage`.

    store_oracle.py HERMES schema              prints the statements that make the tables of a new state.db
    store_oracle.py HERMES answers STEPS       does the steps of a JSON file, and prints what is stored and read
    store_oracle.py HERMES read STATE_DB ID    prints a chat of a file that another program wrote

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder.

The steps and the answers are JSON that each program can read. Three kinds of values have a form of their own there:
{"$json": TEXT} is a value that only Python can read from JSON, {"$bytes": HEX} is bytes, and {"error": NAME} stands in
place of a read that Hermes refuses.
"""

import json
import logging
import math
import os
import re
import sqlite3
import sys
import tempfile
import time
from dataclasses import fields
from pathlib import Path

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)

from persistence.conversation.messages import NewMessage
from persistence.conversation.sessions import NewSession
from persistence.sqlite._holder import StoreHolder
from persistence_assembly import open_persistence, profile_scope

HEADER = """\
-- The tables of a new `state.db`, version 35, as Hermes v1.0.8 makes them. Do not change this file by hand:
-- test-kit/store_oracle.py asks Hermes for it. The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
"""

# What a read gives in Rust too. The rest of a chat belongs to other parts of the port.
SESSION_FIELDS = (
    "source created_source user_id session_key chat_id chat_type thread_id display_name origin model model_config "
    "model_config_corrupt system_prompt cwd git_repo_root profile_name transport_profile started_at ended_at end_reason "
    "message_count tool_call_count"
).split()
MESSAGE_FIELDS = (
    "id role content timestamp tool_call_id tool_calls tool_name effect_disposition token_count finish_reason reasoning "
    "reasoning_content reasoning_details codex_reasoning_items codex_message_items platform_message_id observed "
    "compressed_summary api_content display_kind display_metadata message_uid absorbed_message_uids tool_call_uids "
    "tool_call_uid"
).split()
TABLES = {"system_prompts": "hash", "sessions": "id", "messages": "id"}
RANDOM_NAME = re.compile(r"\b[0-9a-f]{32}\b")


def schema(folder):
    path = Path(folder) / "state.db"
    StoreHolder(path).close()
    base = sqlite3.connect(path)
    rows = base.execute("SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY rowid").fetchall()
    # SQLite makes its own tables, and those that a search index keeps its data in.
    indexes = [name for _, name, sql in rows if sql.startswith("CREATE VIRTUAL TABLE")]
    own = [f"{name}_{end}" for name in indexes for end in ("data", "idx", "content", "docsize", "config")]
    print(HEADER)
    for _, name, sql in rows:
        if name not in own and not name.startswith("sqlite_"):
            print(f"{sql};")


class Log(logging.Handler):
    """Keeps each line that Hermes writes to its log."""

    def __init__(self):
        super().__init__()
        self.lines = []

    def emit(self, record):
        self.lines.append(f"{record.levelname} {record.name}: {record.getMessage()}")


def filled(record, names):
    """The values of a record. A chat without settings always has {}, so that is left out too."""
    values = {name: getattr(record, name) for name in names}
    return {name: shown(value) for name, value in values.items() if value is not None and (name, value) != ("model_config", {})}


def shown(value):
    if isinstance(value, bytes):
        return {"$bytes": value.hex()}
    return value if is_plain(value) else {"$json": json.dumps(value)}


def is_plain(value, level=1):
    """Other programs read the same value from the JSON of this one."""
    if isinstance(value, str):
        return not any("\ud800" <= ch <= "\udfff" for ch in value)
    if isinstance(value, float):
        return math.isfinite(value)
    if isinstance(value, int):
        return -(2**63) <= value < 2**64
    if isinstance(value, dict):
        value = [*value, *value.values()]
    return not isinstance(value, (list, tuple)) or (level < 100 and all(is_plain(item, level + 1) for item in value))


def given(value):
    """The opposite of shown()."""
    if isinstance(value, dict) and "$json" in value:
        return json.loads(value["$json"])
    if isinstance(value, dict) and "$bytes" in value:
        return bytes.fromhex(value["$bytes"])
    return value


def new(kind, values):
    lists = {field.name for field in fields(kind) if str(field.type).startswith("tuple")}
    values = {name: given(value) for name, value in values.items()}
    return kind(**{name: tuple(value) if name in lists else value for name, value in values.items()})


def do(store, path, step):
    (verb, values), = step.items()
    if verb == "sql":
        with sqlite3.connect(path) as base:
            base.execute(values)
        base.close()
    elif verb == "create":
        store.sessions.create(new(NewSession, values))
    elif verb == "append":
        store.messages.append(values["chat"], new(NewMessage, values["message"]))
    elif verb == "append_batch":
        store.messages.append_batch(values["chat"], [new(NewMessage, message) for message in values["messages"]])
    else:
        raise ValueError(f"unknown step {verb}")


def answer(scenario):
    log = Log()
    logging.basicConfig(handlers=[log], level=logging.NOTSET, force=True)
    with tempfile.TemporaryDirectory() as home:
        store = open_persistence(profile_scope(home=home), eager=True)
        path = Path(home) / "state.db"
        start = time.time()
        errors = []
        for step in scenario["steps"]:
            try:
                do(store, path, step)
                errors.append(None)
            except Exception as error:
                errors.append(type(error).__name__)
        answer = {"name": scenario["name"], "errors": errors, "stored": stored(path), "read": read(store, scenario["read"])}
        store.close()
        if log.lines:
            answer["log"] = log.lines
        return settled(answer, start, time.time())


def stored(path):
    """The rows as they are in the file. A value that is NULL is left out."""
    base = sqlite3.connect(path)
    base.row_factory = sqlite3.Row
    base.text_factory = lambda text: text.decode(errors="replace")
    try:
        return {
            table: [
                {name: value.hex() if isinstance(value, bytes) else shown(value) for name, value in dict(row).items() if value is not None}
                for row in base.execute(f"SELECT * FROM {table} ORDER BY {order}")
            ]
            for table, order in TABLES.items()
        }
    finally:
        base.close()


def read(store, chats):
    def chat(name):
        chat = store.sessions.get(name)
        return chat and filled(chat, SESSION_FIELDS)

    def messages(name):
        return [filled(message, MESSAGE_FIELDS) for message in store.messages.read_transcript(name)]

    def or_error(read, name):
        try:
            return read(name)
        except Exception as error:
            return {"error": type(error).__name__}

    return [{"chat": or_error(chat, name), "messages": or_error(messages, name)} for name in chats]


def settled(answer, start, end):
    """Replaces what is different in each run: the time of the run, and random names in the order of their use."""
    names = {}

    def settle(value):
        if isinstance(value, dict):
            value = {name: settle(item) for name, item in value.items()}
            if value.get("timestamp") == "now" and "display_identity" in value:
                value["display_identity"] = "from now"
            return value
        if isinstance(value, list):
            return [settle(item) for item in value]
        if isinstance(value, float) and start <= value <= end + 1:
            return "now"
        if isinstance(value, str):
            return RANDOM_NAME.sub(lambda name: names.setdefault(name[0], f"random-{len(names) + 1}"), value)
        return value

    return settle(answer)


if not os.environ.get("HERMES_HOME"):
    sys.exit("Set HERMES_HOME to an empty folder.")
if WORK == "schema":
    with tempfile.TemporaryDirectory() as folder:
        schema(folder)
elif WORK == "answers":
    scenarios = json.loads(Path(ARGUMENTS[0]).read_text())
    print("[", ",\n".join(json.dumps(answer(scenario)) for scenario in scenarios), "]", sep="\n")
elif WORK == "read":
    path, chat = Path(ARGUMENTS[0]), ARGUMENTS[1]
    store = open_persistence(profile_scope(home=path.parent), eager=True)
    print(json.dumps({"stored": stored(path), "read": read(store, [chat])}, indent=1))
    store.close()
else:
    sys.exit(__doc__)
