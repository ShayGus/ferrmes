"""Asks a running gateway of Hermes v1.0.8 what it does when the settings of Telegram change.

    platform_changes_oracle.py HERMES CASES [PART OF A NAME]

Each case starts `hermes gateway run` in a home of its own, with a stand-in for the Bot API of Telegram and one for the
model server, and does its steps one after the other. The cases and the answers are in the same JSON file. To add a
case, write it without `answers`.

`config` is the part of `config.yaml` below the address of the Bot API, and `env` is `.env`. `variables` are variables
of the process, and `options` are options of the command. `during_the_start` has steps for the time before the gateway
runs. From the beginning, the Bot API does not answer the method in `held`, and refuses the one in `refused` as the
step `refuse` does. `finder` is "either" if the gateway looks at its files at the same moment as a step asks, so that either
of the two can find the change. A step is one of these:

    {"config": TEXT}, {"env": TEXT}   writes the file in one go, as a program that saves settings does
    {"whole_config": TEXT}            writes `config.yaml` without the address of the Bot API
    {"ask": PARAMS}                   asks `reconcile-platforms` on the control socket. With `later`, the answer comes
                                      with the step {"answer": true}
    {"refuse": [METHOD, STATUS]}      the Bot API refuses this method from now on. `null` ends it
    {"hold": METHOD}                  the Bot API does not answer this method from now on. `null` ends it
    {"write": TEXT}                   the owner writes to the bot
    {"model": WORD}                   "waits": the model takes its time, "works": waits for a turn that asks it,
                                      "answers": it goes on, "answers once": it does so for one turn
    {"log": TEXT}                     waits for this text in the log
    {"call": METHOD}                  waits for a call of this method
    {"says": TEXT}                    waits for a text of the bot
    {"state": STATE}                  waits for this state of Telegram in `gateway_state.json`

The answer to each step has what the control socket said, and the lines of the log, the calls of the Bot API and the
state of Telegram since the step before it. Hermes writes its log and its state a moment later, so a step ends when
both have been the same for a moment. What a step waits for can thus come during the step before it, so it looks there
too. The chat apps that ferrmes does not have are left out. See test-kit/README.md.
"""

import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qsl

HERMES, CASES, *PART = sys.argv[1:]
COMMAND = [str(Path(sys.executable).with_name("hermes")), "--profile", "default", "gateway", "run"]
AT_THE_SAME_TIME = 4
PATIENCE = 120
A_MOMENT = 0.5
# More turns than a case has.
MANY = 99
WORK = Path.home() / ".cache" / "ferrmes-platform-changes-oracle"
OWNER = 42
# The watcher of Hermes looks at the files for the first time a moment after the last line of the start.
FIRST_LOOK = 3
# What the bot calls when it connects, works and ends. The other calls depend on the time.
CALLS = ("getMe", "sendMessage", "editMessageText", "setMessageReaction")
# Hermes looks for a plugin to install at each start, and says so when the computer is slow.
ABOUT_PLUGINS = "Plugin install for this profile's platforms"
# The lines about the bot as a whole. The adapter has lines of its own.
LOGGERS = ("gateway.run", "gateway.run_platform_reconcile", "gateway.config", "gateway.platforms._shared")
LINE = re.compile(r"^\S+ \S+ (?P<level>[A-Z]+) (?:\[[^]]*\] )?(?P<logger>\S+): (?P<text>.*)$")


class Server(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, handler):
        super().__init__(("127.0.0.1", 0), handler)
        threading.Thread(target=self.serve_forever, daemon=True).start()
        self.address = f"http://127.0.0.1:{self.server_port}"


class Quiet(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def body(self):
        return self.rfile.read(int(self.headers.get("Content-Length", 0))).decode()

    def give(self, answer, status=200):
        text = json.dumps(answer).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(text)))
        self.end_headers()
        self.wfile.write(text)


class BotApi:
    def __init__(self):
        self.updates, self.calls, self.refused, self.held, self.number = [], [], None, None, 0
        api = self

        class Handler(Quiet):
            def do_POST(self):
                method, fields = self.path.rsplit("/", 1)[1], dict(parse_qsl(self.body()))
                token = self.path.rsplit("/", 2)[1].removeprefix("bot")
                try:
                    self.give(*api.answer(method, fields, token))
                except OSError:
                    pass  # the bot went away

            do_GET = do_POST

        self.server = Server(Handler)

    def write(self, text):
        self.number += 1
        person = {"id": OWNER, "is_bot": False, "first_name": "Ada"}
        chat = {"id": OWNER, "type": "private", "first_name": "Ada"}
        message = {"message_id": self.number, "date": int(time.time()), "chat": chat, "from": person, "text": text}
        if text.startswith("/"):
            message["entities"] = [{"type": "bot_command", "offset": 0, "length": len(text.split()[0])}]
        self.updates.append({"update_id": self.number, "message": message})

    @staticmethod
    def told(method, fields, token):
        if method == "getMe":
            return token
        if method == "setMessageReaction":
            return "".join(sign["emoji"] for sign in json.loads(fields.get("reaction") or "[]"))
        return fields["text"].replace("\\", "")

    def answer(self, method, fields, token):
        if method in CALLS:
            self.calls.append([method, self.told(method, fields, token)])
        while self.held == method:
            time.sleep(0.02)
        if self.refused and self.refused[0] == method:
            status = self.refused[1]
            return {"ok": False, "error_code": status, "description": "refused"}, status
        if method == "getUpdates":
            end = time.monotonic() + 0.5
            while not self.updates and fields.get("timeout", "0") != "0" and time.monotonic() < end:
                time.sleep(0.02)
            return {"ok": True, "result": [self.updates.pop(0)] if self.updates else []}, 200
        if method == "getMe":
            return {"ok": True, "result": {"id": 123456, "is_bot": True, "first_name": "Example", "username": "ExampleBot"}}, 200
        if method in ("sendMessage", "editMessageText"):
            self.number += 1
            chat = {"id": OWNER, "type": "private", "first_name": "Ada"}
            return {"ok": True, "result": {"message_id": 1000 + self.number, "chat": chat, "date": int(time.time()),
                                           "text": fields["text"]}}, 200
        return {"ok": True, "result": True}, 200


class Model:
    def __init__(self):
        self.works, self.turns = threading.Event(), threading.Semaphore(MANY)
        model = self

        class Handler(Quiet):
            def do_GET(self):
                self.give({"data": [{"id": "small"}]})

            def do_POST(self):
                wants_stream = json.loads(self.body()).get("stream")
                if wants_stream:  # a title for the chat is no turn
                    model.works.set()
                    model.turns.acquire(timeout=PATIENCE)
                try:
                    model.say(self, wants_stream)
                except OSError:
                    pass  # the turn ended

        self.server = Server(Handler)

    @staticmethod
    def say(handler, wants_stream):
        whole = {"id": "1", "object": "chat.completion", "created": 1, "model": "small"}
        if not wants_stream:
            message = {"role": "assistant", "content": "Done"}
            return handler.give({**whole, "choices": [{"index": 0, "message": message, "finish_reason": "stop"}]})
        handler.send_response(200)
        handler.send_header("Content-Type", "text/event-stream")
        handler.send_header("Connection", "close")
        handler.end_headers()
        for delta, end in ({"role": "assistant", "content": "Done"}, None), ({}, "stop"):
            part = {**whole, "object": "chat.completion.chunk",
                    "choices": [{"index": 0, "delta": delta, "finish_reason": end}]}
            handler.wfile.write(f"data: {json.dumps(part)}\n\n".encode())
        handler.wfile.write(b"data: [DONE]\n\n")
        handler.close_connection = True


class Run:
    def __init__(self, folder, case):
        self.api, self.model = BotApi(), Model()
        self.user, self.home = folder / "user", folder / "home"
        self.user.mkdir()
        self.home.mkdir(mode=0o700)
        self.save({"config": case.get("config", "")} | case)
        self.read, self.called, self.later, self.past_state = 0, 0, None, {}
        self.before = 0, 0
        self.api.held, self.api.refused = case.get("held"), case.get("refused")
        env = {"PATH": f"{Path(COMMAND[0]).parent}:/usr/bin:/bin", "HOME": str(self.user), "TMPDIR": str(self.user),
               "XDG_CONFIG_HOME": str(self.user / "config"), "HERMES_HOME": str(self.home), "LANG": "C.UTF-8",
               "HERMES_DISABLE_LAZY_INSTALLS": "1", "HERMES_GATEWAY_LOCK_DIR": str(folder / "locks"),
               "HERMES_TELEGRAM_DISABLE_FALLBACK_IPS": "1", **case.get("variables", {})}
        self.output = (folder / "output").open("w+")
        self.process = subprocess.Popen([*COMMAND, *case.get("options", [])], env=env, stdin=subprocess.DEVNULL,
                                        stdout=self.output, stderr=subprocess.STDOUT)

    def save(self, step):
        for kind, name in (("config", "config.yaml"), ("whole_config", "config.yaml"), ("env", ".env")):
            if kind not in step:
                continue
            text = step[kind]
            if kind == "config":
                text = (f"model:\n  provider: custom\n  base_url: {self.model.server.address}/v1\n  default: small\n"
                        f"  api_key: secret-1\nplatforms:\n  telegram:\n    extra:\n"
                        f"      base_url: {self.api.server.address}/bot\n{text}")
            new = self.home / f"{name}.new"
            new.write_text(text)
            new.rename(self.home / name)

    def log(self):
        try:
            return (self.home / "logs" / "gateway.log").read_text()
        except FileNotFoundError:
            return ""

    def state(self):
        try:
            return json.loads((self.home / "gateway_state.json").read_text())["platforms"].get("telegram")
        except (FileNotFoundError, KeyError, ValueError):
            return None

    def wait(self, what, is_there):
        end = time.monotonic() + PATIENCE
        while not (found := is_there()):
            if time.monotonic() > end or self.process.poll() is not None:
                self.output.seek(0)
                raise RuntimeError(f"no {what}, exit code {self.process.poll()}\n{self.log()}\n{self.output.read()}")
            time.sleep(0.02)
        return found

    def control(self, params):
        pointer = self.home / "gateway.sock.path"
        path = pointer.read_text() if pointer.exists() else str(self.home / "gateway.sock")
        with socket.socket(socket.AF_UNIX) as client:
            client.settimeout(PATIENCE)
            client.connect(path)
            request = {"protocol": 1, "verb": "reconcile-platforms", "params": params}
            client.sendall(json.dumps(request).encode() + b"\n")
            return json.loads(client.makefile().readline())

    def do(self, step):
        self.save(step)
        match step:
            case {"ask": params, "later": True}:
                self.later = ThreadPoolExecutor(1).submit(self.control, params)
            case {"ask": params}:
                return self.control(params)
            case {"answer": _}:
                return self.later.result(PATIENCE)
            case {"refuse": refused}:
                self.api.refused = refused
            case {"hold": method}:
                self.api.held = method
            case {"write": text}:
                self.api.write(text)
            case {"model": "waits"}:
                self.model.works.clear()
                self.model.turns = threading.Semaphore(0)
            case {"model": "works"}:
                self.wait("turn", self.model.works.is_set)
            case {"model": "answers once"}:
                self.model.works.clear()
                self.model.turns.release()
            case {"model": "answers"}:
                self.model.turns.release(MANY)
            case {"log": text}:
                self.wait(text, lambda: text in self.log()[self.before[0]:])
            case {"call": method}:
                self.wait(method, lambda: any(name == method for name, _ in self.api.calls[self.before[1]:]))
            case {"says": text}:
                self.wait(text, lambda: any(text in said for _, said in self.api.calls[self.before[1]:]))
            case {"state": state}:
                self.wait(state, lambda: (self.state() or {}).get("state") == state)
        return None

    def clean(self, text):
        for place, name in ((self.api.server.address, "API"), (self.model.server.address, "MODEL"),
                            (str(self.home), "HOME"), (str(self.user), "USER")):
            text = text.replace(place, name)
        return re.sub(r"\d+\.\d\ds\)", "0.00s)", text)

    def settle(self):
        seen = None
        while seen != (seen := (self.log(), self.state(), len(self.api.calls))):
            time.sleep(A_MOMENT)

    def news(self, said):
        """What changed since the last step."""
        self.before = self.read, self.called
        answer = {} if said is None else {"said": json.loads(self.clean(json.dumps(said)))}
        result = answer.get("said", {}).get("result", {})
        for of_each in "platforms", "reasons":
            if of_each in result:
                result[of_each] = {name: value for name, value in result[of_each].items() if name == "telegram"}
        self.settle()
        text = self.log()
        lines = [found for line in text[self.read:].splitlines() if (found := LINE.match(line))]
        self.read = len(text)
        lines = [f"{line['level']} {line['logger']}: {self.clean(line['text'])}" for line in lines
                 if line["logger"] in LOGGERS
                 and ("telegram" in line["text"].lower() or "reconcile" in line["logger"])
                 and not line["text"].startswith(ABOUT_PLUGINS)]
        calls, self.called = self.api.calls[self.called:], len(self.api.calls)
        state = {name: value for name, value in (self.state() or {}).items()
                 if name in ("state", "error_code", "error_message", "needs_attention", "retrying_since")}
        if state.get("retrying_since"):
            state["retrying_since"] = "TIME"
        for name, value in ("log", lines), ("calls", calls):
            if value:
                answer[name] = value
        if state != self.past_state:
            answer["state"] = self.past_state = state
        return answer


def answers_of(case):
    WORK.mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(dir=WORK))
    run = Run(folder, case)
    try:
        for step in case.get("during_the_start", []):
            run.do(step)
        run.wait("start", lambda: "Press Ctrl+C to stop" in run.log())
        time.sleep(FIRST_LOOK)
        answers = [run.news(None)]
        for step in case["steps"]:
            answers.append(run.news(run.do(step)))
        if run.process.poll() is not None:
            answers.append({"exit_code": run.process.returncode})
        return answers
    finally:
        run.model.turns.release(MANY)
        run.api.held = None
        run.process.send_signal(signal.SIGKILL)
        run.process.wait()
        end_all(folder)
        shutil.rmtree(folder, ignore_errors=True)


def end_all(folder):
    """Ends the programs that Hermes left behind."""
    mark = f"={folder}/".encode()
    for path in Path("/proc").glob("[0-9]*/environ"):
        try:
            if mark in path.read_bytes():
                os.kill(int(path.parent.name), signal.SIGKILL)
        except OSError:
            pass


def main():
    cases = json.loads(Path(CASES).read_text())
    chosen = [case for case in cases if not PART or PART[0] in case["name"]]
    with ThreadPoolExecutor(AT_THE_SAME_TIME) as pool:
        for case, run in [(case, pool.submit(answers_of, case)) for case in chosen]:
            try:
                case["answers"] = run.result()
            except (OSError, RuntimeError, ValueError) as error:
                case.pop("answers", None)
                print(f"{case['name']}: {error}", file=sys.stderr)
    print(json.dumps(cases, indent=1, ensure_ascii=False))


if __name__ == "__main__":
    main()
