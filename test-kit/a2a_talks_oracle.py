"""Record talks of other agents over Agent2Agent with the whole gateway of Hermes v1.0.8.

    a2a_talks_oracle.py HERMES tests/gateway/hermes/a2a_talks.json > NEW [NAME...]

The gateway and the model server are those of email_talks_oracle.py. Agent2Agent is on by the variable A2A_PORT, or with
`settings` by these settings of `platforms.a2a`, where "PORT" is its port. `profiles` are other profiles, each with more of
its `config.yaml`. A step is one of those there, or
  {"post": {"method": NAME, "params": VALUE}}  another agent asks. `token` is its token, `path` the address and `fields` are
                        more fields of the head. TASK1 is the id of the first task that an answer names, CONTEXT1 the
                        first context, CALLS the address of a server that an agent can have called, and CALLS_PRIVATE
                        the same server with its IPv4 address as an integer (for testing `allow_private_urls` in remote mode)
  {"get": PATH}         it reads this address
  {"kill": true}        the gateway ends at once
  [STEP, ...]           these steps are one
Nobody waits for an answer: it belongs to the step in which it comes. With `streaming`, Hermes can send an answer of four
characters or more before its end, as the time falls. So an answer that is not held is shorter there.

Each step gets in `replies` the answers: the number of the request, the status, and the JSON, the next event of a stream,
or null for the end of a stream. `calls` has what the other server got. At the end `chats` has the chats with why they
ended, their messages and what became of their turns, and `kept` the files about the talks of other agents. `log` also has
the lines of Agent2Agent that are no warning. With `instructions`, `reads` is what the model reads about its chat, and with
`fails_to_start`, `exit` has the exit code of the gateway and what its state file says. Random names have numbers.
"""
import http.client
import json
import os
from pathlib import Path
import random
import re
import signal
import socket
import sqlite3
import threading
import time

import email_talks_oracle as base

# Until this line, Hermes ends each task at once with no answer. It answers later, and nobody gets that.
IS_READY = "Turn machinery warmed"
NAMES = {"task": "TASK", "ctx": "CONTEXT", "cfg": "CONFIG"}


def free_port():
    """A port for the agent. The system gives the other servers only higher ones."""
    while True:
        port = random.randrange(20_000, 30_000)
        with socket.socket() as free:
            try:
                free.bind(("127.0.0.1", port))
            except OSError:
                continue
        return port


class Talk(base.Talk):
    app, sent_name = "a2a", "calls"
    parts = ("hermes_plugins.platforms__a2a.security",)
    levels = r"WARNING|ERROR|INFO(?= hermes_plugins\.platforms__a2a\.)"

    def __init__(self, case):
        super().__init__(case)
        self.port, self.replies, self.requests, self.known = free_port(), [], 0, {kind: [] for kind in NAMES.values()}
        self.context, self.about_app, self.last_chats, self.exit = None, None, [], None

    def number(self, text):
        """The text with a number for each random name."""
        def named(found):
            kind, name = NAMES[found[1]], found[0]
            if name not in self.known[kind]:
                self.known[kind].append(name)
            return f"{kind}{self.known[kind].index(name) + 1}"

        with self.lock:
            text = re.sub(r"\b(task|ctx|cfg)-(?:[0-9a-f]{16}|[0-9a-f]{12})\b", named, text)
        text = re.sub(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|\+00:00)?", "TIME", text)
        return re.sub(r'(?<="ts": )\d+\.\d+', '"TIME"', text)

    def clean(self, text):
        return self.number(super().clean(text).replace(str(self.port), "PORT").replace(socket.gethostname(), "HOST"))

    def named(self, value):
        """The value with the real names in place of the numbers."""
        private = self.calls_at.replace("127.0.0.1", "2130706433")
        text = json.dumps(value).replace("CALLS_PRIVATE", private).replace("CALLS", self.calls_at)
        kinds = "|".join(NAMES.values())
        return json.loads(re.sub(rf"\b({kinds})(\d+)\b", lambda found: self.known[found[1]][int(found[2]) - 1], text))

    def said(self, value):
        """The JSON that another agent got, without the random names of its parts."""
        return value and json.loads(re.sub(r"\b[0-9a-f]{32}\b", "ID", self.clean(json.dumps(value))))

    def reply(self, number, status, value):
        self.note(self.replies, [number, status, self.said(value)])

    def ask(self, step):
        number = self.requests = self.requests + 1
        body = None
        fields = {"Host": f"127.0.0.1:{self.port}", **step.get("fields", {})}
        if "post" in step:
            body = json.dumps(self.named({"jsonrpc": "2.0", "id": number, **step["post"]})).encode()
            fields["Content-Type"] = "application/json"
        if "token" in step:
            fields["Authorization"] = f"Bearer {step['token']}"

        def wait():
            connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=300)
            try:
                connection.request("POST" if body else "GET", step.get("get") or step.get("path", "/"), body, fields)
                answer = connection.getresponse()
                if answer.headers["Content-Type"] != "text/event-stream":
                    return self.reply(number, answer.status, json.loads(answer.read()))
                while line := answer.readline().decode():
                    if line.startswith("data: "):
                        self.reply(number, answer.status, json.loads(line[6:]))
                    elif line.strip() and not line.startswith(":"):
                        self.reply(number, answer.status, line.strip())
                self.reply(number, answer.status, None)
            except (OSError, http.client.HTTPException):
                self.reply(number, None, None)
            finally:
                connection.close()

        threading.Thread(target=wait, daemon=True).start()
        self.last = time.time()

    def do(self, step):
        if isinstance(step, list):
            for part in step:
                self.do(part)
                time.sleep(0.5)
        elif "post" in step or "get" in step:
            self.ask(step)
        elif "kill" in step:
            os.killpg(self.process.pid, signal.SIGKILL)
            self.process.wait()
        elif "start" in step:
            super().do({**step, "until": step.get("until", IS_READY)})
        else:
            super().do(step)
        self.last = time.time()

    def model(self, body, write, refuse):
        text = next(m["content"] for m in body["messages"] if m["role"] == "system")
        _, about, chat = text.partition("## Current Session Context")
        self.context = self.clean(about + chat)
        self.about_app = next((line for line in text.splitlines() if line.startswith("You are reachable over")), None)
        super().model(body, write, refuse)

    def chats(self, home):
        database = sqlite3.connect(f"file:{home / 'state.db'}?mode=ro", uri=True)
        try:
            chats = []
            for id_, source, key, end in database.execute(
                    "SELECT id, source, session_key, end_reason FROM sessions ORDER BY started_at, rowid"):
                said = database.execute(
                    "SELECT role, content FROM messages WHERE session_id = ? AND role != 'session_meta' ORDER BY id", (id_,))
                turns = database.execute(
                    "SELECT status, outcome FROM session_admissions WHERE target_session_id = ? ORDER BY seq", (id_,))
                messages = [[role, self.clean(content or "")] for role, content in said]
                chats.append({"source": source, "key": key and self.clean(key), "end": end, "messages": messages,
                              "turns": [list(turn) for turn in turns]})
            return chats
        finally:
            database.close()

    def more(self, home):
        self.last_chats = self.chats(home)
        self.exit = [self.process.poll(), json.loads((home / "gateway_state.json").read_text())["gateway_state"]]
        replies, self.replies = sorted(self.replies, key=lambda reply: reply[0]), []
        return {"replies": replies}

    def receiver(talk):
        class Handler(base.http.server.BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_POST(self):
                said = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                is_signed = "X-A2A-Signature" in self.headers
                talk.note(talk.sent, {"to": self.path, "says": talk.said(said), "signed": is_signed})
                self.send_response(200)
                self.end_headers()

        return Handler

    def servers(self):
        receiver = self.serve(base.http.server.ThreadingHTTPServer, self.receiver())
        self.calls_at = f"http://127.0.0.1:{receiver.server_port}"
        home = Path(self.folder, "home")
        for name, more in self.case.get("profiles", {}).items():
            profile = home / "profiles" / name
            profile.mkdir(parents=True)
            (profile / "config.yaml").write_text(self.model_settings + more)
        self.case = {**self.case, "config": self.case.get("config", "")}
        names = {"A2A_PORT": self.port}
        if "settings" in self.case:
            names = {}
            settings = json.dumps(self.case["settings"]).replace('"PORT"', str(self.port))
            self.case["config"] = f"platforms: {{a2a: {settings}}}\n" + self.case["config"]
        return [receiver], names, {}

    def serve(self, kind, handler):
        server = super().serve(kind, handler)
        if not hasattr(self, "model_settings"):  # the first one is the model server
            self.model_settings = (
                f"_config_version: 60\nmodel: {{default: small, provider: custom, api_key: test-key, "
                f"context_length: 200000, base_url: 'http://127.0.0.1:{server.server_port}/v1'}}\n"
                "auxiliary: {title_generation: {enabled: false}}\n")
        return server

    def rows(self):
        """Also keeps the files about the talks, because their folder is gone at the end."""
        home = Path(self.folder, "home")
        files = sorted([*home.glob("a2a_conversations/*.jsonl"), *home.glob("a2a_audit.jsonl")])
        read = lambda path: [json.loads(self.clean(line)) for line in path.read_text().splitlines()]
        self.kept = {self.clean(str(path.relative_to(home))): read(path) for path in files}
        return super().rows()

    def run(self):
        given = self.case
        self.case = {"log_of_start": IS_READY, **given, "shows_rows": True}
        taken = socket.socket()
        if given.get("taken"):
            taken.bind(("127.0.0.1", self.port))
            taken.listen()
        with taken:
            found = super().run()
        results = {**{name: found[name] for name in ("expected", "log", "state")}, "hint": self.about_app}
        if given.get("shows_rows"):
            results["rows"] = json.loads(self.number(json.dumps(found["rows"])))
        results |= {"chats": self.last_chats, "kept": self.kept}
        if given.get("fails_to_start"):
            results["exit"] = self.exit
        if given.get("instructions"):
            results["reads"] = self.context
        saved = ("expected", "log", "state", "hint", "rows", "chats", "kept", "exit", "reads")
        return {**{name: value for name, value in given.items() if name not in saved}, **results}


if __name__ == "__main__":
    base.record(Talk)
