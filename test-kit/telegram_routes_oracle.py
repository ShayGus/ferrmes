"""Record which saved chat Hermes v1.0.8 goes on in after a new start.

    telegram_routes_oracle.py HERMES tests/gateway/hermes/telegram_routes.json > NEW

`session` and `entry` have the usual columns of a chat and the usual fields of its route, and `source` has the usual
sender. A case names only what is different. Its fields:
  sessions  the rows of `sessions`; `messages` is the number of messages of the chat
  routes    the rows of `gateway_routing`, by session key
  mirror    the routes that only `sessions/sessions.json` has
  steps     what happens after the start of the gateway: `{"message": SENDER}`, `{"new": SENDER}` for `/new`, 
            `"start"` for one more start, or `{"rows": ROWS}` for what another program does to the rows of `sessions`:
            a row has only its new columns. A turn follows each message.
Each case gets `expected`, with one item for the first start and one for each step:
  opened    the chat of the message or of `/new`
  routes    the routes that the gateway has then
  log       the lines of `gateway.session`
  sessions  the rows of `sessions`, in the order in which they were made
A chat that Hermes makes becomes NEW1, NEW2 and so on. The time of the run becomes NOW. Other times are seconds.
Each case has a temporary home. The script opens no connection.
"""
import json
import logging
import os
from datetime import datetime
from pathlib import Path
import re
import sqlite3
import sys
import tempfile

root, source = sys.argv[1:]
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(root).resolve()))
temporary = tempfile.TemporaryDirectory()
path = os.environ["PATH"]
os.environ.clear()
os.environ.update(HOME=temporary.name, HERMES_HOME=str(Path(temporary.name) / "initial"), PATH=path, TZ="UTC",
                  HERMES_DISABLE_LAZY_INSTALLS="1")


def offline(event, args):
    if event in ("socket.getaddrinfo", "socket.connect"):
        raise PermissionError("no network in this script")


sys.addaudithook(offline)
answers = os.fdopen(os.dup(1), "w")
os.dup2(2, 1)
from channel_logs import recorded_log
from gateway.config import GatewayConfig
from gateway.session import SessionSource, SessionStore
from hermes_constants import set_hermes_home_override
from persistence_assembly import open_persistence, profile_scope

TIME_OF_THE_RUN = 1_750_000_000
COLUMNS = ("id", "source", "session_key", "user_id", "chat_id", "chat_type", "thread_id", "parent_session_id",
           "model_config", "started_at", "ended_at", "end_reason")


def moment(value):
    if isinstance(value, str):
        value = datetime.fromisoformat(value).timestamp()
    return "NOW" if value is not None and value > TIME_OF_THE_RUN else value


class Case:
    def __init__(self, cases, case, home):
        self.cases, self.case, self.home = cases, case, home
        self.store = None
        self.names = {}
        (home / "sessions").mkdir(parents=True)
        # The first write makes the tables.
        made = open_persistence(profile_scope(home))
        made.state_meta.set("case", "")
        made.close()
        with self.connection() as conn:
            for row in case.get("sessions", []):
                self.add_session(conn, {**cases["session"], **row})
            for key, entry in self.entries("routes").items():
                scope = str((home / "sessions").resolve())
                conn.execute("INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at)"
                             " VALUES (?, ?, ?, 1)", (scope, key, json.dumps(entry)))
        if "mirror" in case:
            (home / "sessions" / "sessions.json").write_text(json.dumps(self.entries("mirror")))

    def entries(self, name):
        return {key: {**self.cases["entry"], "session_key": key, **entry}
                for key, entry in self.case.get(name, {}).items()}

    def connection(self):
        conn = sqlite3.connect(self.home / "state.db")
        conn.row_factory = sqlite3.Row
        return conn

    def add_session(self, conn, row):
        messages = row.pop("messages", 0)
        names = ", ".join(row)
        conn.execute(f"INSERT INTO sessions ({names}) VALUES ({', '.join('?' * len(row))})", tuple(row.values()))
        for number in range(messages):
            conn.execute("INSERT INTO messages (session_id, role, content, timestamp) VALUES (?, 'user', 'Hi', ?)",
                         (row["id"], row["started_at"] + number))

    def name(self, session):
        if session is None or not re.fullmatch(r"\d{8}_\d{6}_[0-9a-f]{8}", session):
            return session
        return self.names.setdefault(session, f"NEW{len(self.names) + 1}")

    def renamed(self, text):
        for session, name in self.names.items():
            text = text.replace(session, name)
        return text

    def start(self):
        if self.store is not None:
            self.store.close_all_db_handles()
        self.store = SessionStore(self.home / "sessions", GatewayConfig(sessions_dir=self.home / "sessions"))
        self.store._ensure_loaded()

    def do(self, step):
        if step == "start":
            return self.start()
        (kind, sender), = step.items()
        if kind == "rows":
            return self.change(sender)
        sender = SessionSource.from_dict({**self.cases["source"], **sender})
        key = self.store._generate_session_key(sender)
        entry = None
        if kind == "new":
            entry = self.store.reset_session(key)
        if entry is None:
            entry = self.store.get_or_create_session(sender, force_new=kind == "new")
        return key, entry.session_id

    def change(self, rows):
        with self.connection() as conn:
            for row in rows:
                names = ", ".join(f"{name} = :{name}" for name in row)
                if not conn.execute(f"UPDATE sessions SET {names} WHERE id = :id", row).rowcount:
                    self.add_session(conn, {**self.cases["session"], **row})

    def result(self, step):
        with recorded_log("gateway.session") as lines:
            done = self.do(step)
        with self.connection() as conn:
            rows = [dict(row) for row in conn.execute(f"SELECT {', '.join(COLUMNS)} FROM sessions ORDER BY rowid")]
            # How often a conversation started new.
            resets = [list(row) for row in conn.execute(
                "SELECT source, session_key, generation FROM conversation_generations ORDER BY source, session_key")]
        for row in rows:
            row["id"] = self.name(row["id"])
        for row in rows:
            row["parent_session_id"] = self.name(row["parent_session_id"])
            row["model_config"] = row["model_config"] and json.loads(self.renamed(row["model_config"]))
            row["started_at"], row["ended_at"] = moment(row["started_at"]), moment(row["ended_at"])
        routes = {key: entry.to_dict() for key, entry in self.store._entries.items()}
        for entry in routes.values():
            for name in ("session_id", "prev_session_id"):
                entry[name] = self.name(entry[name])
            for name in ("created_at", "updated_at"):
                entry[name] = moment(entry[name])
        result = {"routes": routes, "log": [self.renamed(line) for line in lines], "resets": resets, "sessions": rows}
        if done:
            key, session = done
            result["opened"] = self.name(session)
            self.store.update_session(key)
        return result


logging.getLogger("gateway.session").propagate = False
cases = json.loads(Path(source).read_text())
for number, case in enumerate(cases["cases"]):
    home = Path(temporary.name) / f"home{number}"
    token = set_hermes_home_override(str(home))
    run = Case(cases, case, home)
    case["expected"] = [run.result(step) for step in ["start", *case["steps"]]]
    run.store.close_all_db_handles()
parts = [f'"{name}": {json.dumps(cases[name])}' for name in ("session", "entry", "source")]
parts.append('"cases": [\n' + ",\n".join(json.dumps(case) for case in cases["cases"]) + "\n]")
print("{" + ",\n".join(parts) + "}", file=answers)
