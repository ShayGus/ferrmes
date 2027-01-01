"""Record how Hermes v1.0.8 names a chat by itself.

    titles_oracle.py HERMES tests/gateway/hermes/titles.json > NEW

Each part of the file is a list of cases, and each case gets `expected`:
  texts      a first message -> whether it can give a title, and the title that comes at once
  answers    a first message and what the model says -> the title, and the lines of the log
  chats      a `config.yaml` with its `.env`, the questions of a chat and what the model server replies -> the titles
             after each step, the requests, the pauses between them, the lines of the log and the saved usage. Other chats can have a
             title already. A question can come with a title that a person gives the chat before it. `server` has other
             names for the server of the chat, as after a choice with `/model`.
Each case of `chats` runs in a process of its own with a temporary home and a server of its own.
"""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import logging
import multiprocessing
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import threading
import time
from types import SimpleNamespace
from unittest import mock

root, source = sys.argv[1:]
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(root).resolve()))
temporary = tempfile.TemporaryDirectory()
path = os.environ["PATH"]
os.environ.clear()
os.environ.update(HOME=temporary.name, HERMES_HOME=str(Path(temporary.name) / "initial"), PATH=path,
                  HERMES_DISABLE_LAZY_INSTALLS="1", HERMES_MANAGED_DIR=str(Path(temporary.name) / "none"))


HERE = ("127.0.0.1", "::1", "localhost")


def offline(event, args):
    if event == "socket.getaddrinfo" and args[0] not in HERE or event == "socket.connect" and args[1][0] not in HERE:
        raise PermissionError("no network in this script")


sys.addaudithook(offline)
# Hermes prints warnings too. Only the answers go to the output.
answers_to = os.fdopen(os.dup(1), "w")
os.dup2(2, 1)
from agent import auxiliary_client, title_generator
from hermes_cli.env_loader import load_hermes_dotenv


class Lines(logging.Handler):
    """The lines that a person finds in the log."""

    def __init__(self):
        super().__init__(logging.INFO)
        self.lines = []

    def emit(self, record):
        if record.name in ("agent.title_generator", "agent.auxiliary_client", "agent.auxiliary_structured_output"):
            self.lines.append(f"{record.levelname} {record.name}: {record.getMessage()}")


def texts(_home, case):
    text = case["text"]
    return {"is_titleable": title_generator.is_titleable_user_message(text), "title": title_generator.derive_title(text)}


def answers(_home, case):
    log = Lines()
    logging.getLogger("agent").addHandler(log)
    message = SimpleNamespace(**{"content": None, **case["message"]})
    choice = SimpleNamespace(message=message, finish_reason=case.get("finish_reason", "stop"))
    with mock.patch.object(title_generator, "call_llm", lambda **_: SimpleNamespace(choices=[choice])):
        title = title_generator.generate_title(case["text"])
    is_greeting = bool(title) and title_generator._is_provisional_greeting_title(title)
    return {"title": title, "is_greeting": is_greeting, "log": log.lines}


def chats(home, case):
    requests, pauses, replies = [], [], list(case.get("replies", []))

    class Server(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            self.send_error(404)

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["content-length"])))
            request = {"path": self.path, "authorization": self.headers["authorization"], "body": body}
            if team := self.headers["x-team"]:
                request["team"] = team
            requests.append(request)
            reply = replies.pop(0)
            data = json.dumps(reply["body"]).encode()
            self.send_response(reply.get("status", 200))
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    host = f"http://127.0.0.1:{server.server_port}"
    address = f"{host}/v1"
    model = {"default": "test-model", "provider": "custom", "base_url": address, "api_key": "test-key"}
    os.environ.update(HERMES_HOME=str(home), HOME=str(home.parent))
    config = json.dumps({"model": model, **case.get("config", {})}).replace("SERVER", address).replace("HOST", host).replace("PORT", str(server.server_port))
    (home / "config.yaml").write_text(config)
    (home / ".env").write_text(case.get("env", "").replace("PORT", str(server.server_port)))
    load_hermes_dotenv(hermes_home=home)
    from persistence.conversation.sessions import NewSession
    from persistence_assembly import open_persistence, profile_scope

    class Clock:
        sleep = staticmethod(pauses.append)

        def __getattr__(self, name):
            return getattr(time, name)

    log = Lines()
    logging.getLogger("agent").addHandler(log)
    store = open_persistence(profile_scope(home=home))
    for place, title in enumerate(case.get("others", [])):
        store.sessions.create(NewSession(session_id=f"other{place}", source="telegram"))
        store.sessions.set_title(f"other{place}", title)
    store.sessions.create(NewSession(session_id="chat", source="telegram"))
    runtime = {"model": "test-model", "provider": "custom", "base_url": address, "api_key": "test-key",
               "api_mode": "chat_completions", "session_id": "chat", **case.get("server", {})}
    file = sqlite3.connect(home / "state.db")
    now = lambda: list(file.execute("SELECT title, title_source FROM sessions WHERE id = 'chat'").fetchone())
    history, steps = [], []
    for question in case["questions"]:
        if isinstance(question, dict):
            store.sessions.set_title("chat", question["title"])
            question = question["text"]
        history.append({"role": "user", "content": question})
        renames = []
        with mock.patch.object(auxiliary_client, "time", Clock()):
            thread = title_generator.maybe_auto_title(
                store, "chat", question, conversation_history=history, main_runtime=runtime, persistence=store,
                title_callback=lambda title, source: renames.append(title) if source == "llm" else None)
            at_once = now()
            title_generator.start_title_upgrade(thread)
            title_generator.wait_for_title_upgrades(60)
        history.append({"role": "assistant", "content": "Fine"})
        steps.append({"at_once": at_once, "after": now(), "renames": renames})
    server.shutdown()
    store.close()
    assert not replies, f"{case['name']}: nobody asked for {replies}, {steps}, {log.lines}"
    columns = ("model, billing_provider, billing_base_url, billing_mode, task, api_call_count, input_tokens, output_tokens, "
               "cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd, actual_cost_usd, cost_status, "
               "cost_source")
    usage = [list(row) for row in file.execute(f"SELECT {columns} FROM session_model_usage WHERE session_id = 'chat'")]
    found = {"steps": steps, "requests": requests, "pauses": pauses, "log": log.lines, "usage": usage}
    return json.loads(json.dumps(found).replace(address, "SERVER").replace(host, "HOST")
                      .replace(f":{server.server_port}", ":PORT"))


def answer(task):
    part, case = task
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder) / "home"
        home.mkdir()
        return globals()[part](home, case)


cases = json.loads(Path(source).read_text())
tasks = [(part, case) for part, rows in cases.items() for case in rows]
# A case changes what its process knows, so each one gets a new process.
with multiprocessing.get_context("fork").Pool(min(16, os.cpu_count()), maxtasksperchild=1) as pool:
    for (_, case), expected in zip(tasks, pool.map(answer, tasks, chunksize=1)):
        case["expected"] = expected
parts = (f'"{part}": [\n' + ",\n".join(json.dumps(case, ensure_ascii=False) for case in rows) + "\n]"
         for part, rows in cases.items())
print("{" + ",\n".join(parts) + "}", file=answers_to)
