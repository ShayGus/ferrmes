"""Plays chats with tools through a real gateway, and prints what clients, the model and the file see.

    agent_oracle.py COMMAND CASES [PART OF A NAME]

COMMAND is the `hermes` program whose gateway answers: the one of Hermes v1.0.8 to save an answer, or the one of
`venv-rust` to look at ferrmes. CASES is a JSON list. Each case has `replies` for the scripted model of
`sessions/fake_llm.py` and `do`, the steps of the client. See test-kit/README.md, "Answers for chats with tools".

The answer of a case has the "events" and the "answers" that the client got, the "requests" of the gateway to the model,
the "rows" of the chat, the "files" of its folder and the "config". A part of a request that is the same as in the request
before is not there again. The test in `tests/gateway/agent.rs` has the same steps and puts the same words in the place of
what changes with each run.
"""

import asyncio
import json
import os
import re
import secrets
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import websockets

sys.path.insert(0, str(Path(__file__).resolve().parent / "sessions"))
from fake_llm import FakeLLM  # noqa: E402

COMMAND, CASES, PART = sys.argv[1], sys.argv[2], (sys.argv[3:] or [""])[0]
PATIENCE = int(os.environ.get("PATIENCE", "120"))
TOOLS = ["file", "terminal_tools"]
# What a client gets again and again, what has only numbers of the machine, and news about other parts of the gateway.
NOT_SHOWN = {"thinking.delta", "session.usage", "session.info", "reaction", "gateway.ready", "sessions.changed",
             "platforms.changed", "projects.changed"}
# The parts of the result of a turn that say what happened. The others say how the gateway of Hermes works.
OF_RESULT = {"final_response", "completed", "failed", "partial", "interrupted", "error", "failure_reason", "api_calls",
             "history_offset", "messages", "persisted_turn", "turn_exit_reason", "input_tokens", "output_tokens", "total_tokens"}
# What a client that shows the queue reads. The other fields are of parts that ferrmes does not have yet.
OF_PENDING = ("admission_id", "authority_epoch", "execution_generation", "input_id", "outcome", "ref", "sequence", "status", "text")
# What a message has from parts that ferrmes does not have yet.
OF_OTHER_PARTS = {"_db_row_snapshot"}
# These change with each run.
TIMES = {"timestamp", "created_at", "deadline_at", "started_at", "remaining_s", "duration_s", "last_sequence",
         "sequence", "duration", "elapsed", "ts", "time", "avg_latency_s", "avg_tps"}
NAMES = re.compile(r"\b(?:[0-9a-f]{64}|[0-9a-f]{32}|[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}|\d{8}_\d{6}_[0-9a-f]{6,8})\b")


class Run:
    def __init__(self, folder, case):
        self.case, self.folder = case, folder
        self.user, self.home, self.work = (folder / name for name in ("user", "home", "work"))
        for path in (self.user, self.home, self.work):
            path.mkdir()
        self.home.chmod(0o700)
        for name, text in case.get("files", {}).items():
            path = folder / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        self.model = FakeLLM([self.fill(reply) for reply in case["replies"]])
        config = {"model": {"provider": "custom", "default": "fake", "base_url": self.model.url, "context_length": 200000},
                  "platform_toolsets": {"cli": TOOLS}, "auxiliary": {"title_generation": {"enabled": False}},
                  "gateway": {"multiplex_profiles": False}, **case.get("config", {})}
        (self.home / "config.yaml").write_text(json.dumps(config))
        (self.home / "models_dev_cache.json").write_text(
            json.dumps({"offline": {"id": "offline", "env": [], "models": {}}}))
        self.found = {"name": case["name"], "events": [], "answers": []}
        self.known = {}
        self.process = None

    def fill(self, value):
        text = json.dumps(value).replace("HOME/", f"{self.home}/").replace("USER/", f"{self.user}/")
        return json.loads(text)

    def start(self):
        env = {"PATH": f"{Path(COMMAND).parent}:/usr/bin:/bin", "HOME": str(self.user), "TMPDIR": str(self.user),
               # A zone that no computer of a test has by itself.
               "TZ": "Asia/Tokyo",
               "HERMES_HOME": str(self.home), "LANG": "C.UTF-8", "HERMES_DISABLE_LAZY_INSTALLS": "1",
               "OPENAI_API_KEY": "no-key"}
        self.output = (self.folder / "output").open("a")
        self.process = subprocess.Popen([COMMAND, "--profile", "default", "gateway", "run"], env=env, cwd=self.user,
                                        stdin=subprocess.DEVNULL, stdout=self.output, stderr=self.output)
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end and self.process.poll() is None:
            identity = self.control("identify")
            if identity and identity.get("state") == "ready":
                self.identity = identity
                return
            time.sleep(0.1)
        raise RuntimeError(f"{self.case['name']}: not ready\n" + (self.folder / "output").read_text()[-3000:])

    def control(self, verb, **params):
        pointer = self.home / "gateway.sock.path"
        try:
            path = pointer.read_text() if pointer.exists() else str(self.home / "gateway.sock")
            with socket.socket(socket.AF_UNIX) as client:
                client.settimeout(10)
                client.connect(path)
                client.sendall(json.dumps({"protocol": 1, "verb": verb, "params": params}).encode() + b"\n")
                return json.loads(client.makefile().readline()).get("result")
        except OSError, ValueError:
            return None

    def stop(self, name="INT"):
        self.process.send_signal(getattr(signal, f"SIG{name}"))
        self.process.wait(PATIENCE)
        self.process = None

    async def connect(self):
        ticket = self.control("session-ticket", profile_id=self.identity["served_profiles"][0]["profile_id"],
                              instance_id=self.identity["instance_id"], purpose="interactive")["ticket"]
        address = self.identity["api_origin"].replace("http", "ws") + "/api/ws"
        self.socket = await websockets.connect(
            address, max_queue=None, max_size=None, ping_interval=None,
            subprotocols=["hermes-gateway-v1", f"hermes-gateway-ticket.{ticket}"])
        self.last_id = 0

    async def next(self):
        frame = json.loads(await asyncio.wait_for(self.socket.recv(), PATIENCE))
        if "method" in frame:
            event = frame["params"]
            kind, payload = event.get("type"), event.get("payload")
            if kind == "approval.request":
                self.prompt = payload
            if kind not in NOT_SHOWN:
                self.found["events"].append([kind, payload])
            return kind, payload
        return "answer", frame

    async def call(self, method, **params):
        self.last_id += 1
        await self.socket.send(json.dumps({"jsonrpc": "2.0", "id": self.last_id, "method": method, "params": params}))
        while True:
            kind, frame = await self.next()
            if kind == "answer" and frame.get("id") == self.last_id:
                return frame.get("result") if "result" in frame else {"error": frame["error"]}

    async def wait_for(self, wanted):
        while True:
            kind, payload = await self.next()
            if kind == wanted:
                return payload

    async def play(self):
        self.start()
        await self.connect()
        made = await self.call("session.create", request_id="1", source=self.case.get("source", "cli"),
                               cwd=str(self.work), **self.case.get("create", {}))
        if "error" in made:
            self.found["answers"].append(made)
            return
        self.chat = made["session_id"]
        for number, step in enumerate(self.case["do"]):
            await self.step(number, step)
        self.found["requests"] = without_repeats(self.model.requests)
        if self.model.extra:
            raise RuntimeError("the gateway asks the model for something else too")
        self.found["rows"] = self.rows()
        self.found["config"] = (self.home / "config.yaml").read_text() if self.case.get("shows_config") else None
        self.found["files"] = {str(path.relative_to(self.work)): path.read_text(errors="replace")
                               for path in sorted(self.work.rglob("*")) if path.is_file()}

    async def step(self, number, step):
        [(kind, value)] = step.items()
        note = self.found["answers"].append
        match kind:
            case "ask":
                options = value if isinstance(value, dict) else {"text": value}
                answer = await self.call("prompt.submit", session_id=self.chat, input_id=str(number), **options)
                self.admission = answer.get("admission_id")
            case "wait_for":
                await self.wait_for(value)
            case "until_done":
                await self.wait_for("message.complete")
                while True:
                    now = await self.call("session.resume", session_id=self.chat)
                    if not now["running"] and not now["pending"]:
                        break
                    await asyncio.sleep(0.05)
            case "result":
                receipt = await self.call("prompt.receipt", session_id=self.chat, admission_id=self.admission,
                                          include_result=True)
                result = receipt.get("result") or {}
                note({"outcome": receipt.get("outcome"),
                      "result": {name: value for name, value in result.items() if name in OF_RESULT}})
            case "resume":
                now = await self.call("session.resume", session_id=self.chat)
                note({name: now.get(name) for name in ("messages", "prompts", "running", "error")})
            case "waiting":
                note(await self.waiting())
            case "discard":
                for turn in (await self.waiting())["pending"]:
                    if turn["status"] == "unknown":
                        self.lost = {name: turn[name] for name in ("admission_id", "execution_generation")}
                note(await self.call("prompt.resolve_unknown", session_id=self.chat, **{**self.lost, **value}))
            case "close":
                now = await self.call("session.resume", session_id=self.chat)
                await self.call("session.detach", session_id=self.chat, subscription_id=now["subscription_id"],
                                end_reason=value)
                while self.rows()["chat"].get("end_reason") != value:
                    await asyncio.sleep(0.05)
            case "respond":
                prompt = {"prompt_id": self.prompt["prompt_id"],
                          "execution_generation": self.prompt["execution_generation"], **value}
                note(await self.call("approval.respond", session_id=self.chat, **prompt))
            case "slash":
                note(await self.call("slash.exec", session_id=self.chat, command=value))
            case "call":
                method, params = value
                note(await self.call(method, **{name: self.chat if text == "CHAT" else text for name, text in params.items()}))
            case "leave":
                await self.socket.close()
            case "come_back":
                await self.connect()
                now = await self.call("session.resume", session_id=self.chat)
                note({name: now.get(name) for name in ("messages", "prompts", "running", "error")})
            case "interrupt":
                now = await self.call("session.resume", session_id=self.chat)
                await self.call("session.interrupt", session_id=self.chat,
                                execution_generation=now["execution_generation"])
            case "wait_for_file":
                while not (self.work / value).exists():
                    await asyncio.sleep(0.01)
            case "edit":
                path, (old, new) = self.home / "config.yaml", value
                text = path.read_text()
                assert old in text, (old, text)
                path.write_text(text.replace(old, new))
            case "restart":
                await asyncio.to_thread(self.stop, value)
                self.start()
                await self.connect()
                now = await self.call("session.resume", session_id=self.chat)
                note({name: now.get(name) for name in ("messages", "prompts", "running", "error")})
            case _:
                raise ValueError(kind)

    async def waiting(self):
        now = await self.call("session.resume", session_id=self.chat)
        return {"execution_generation": now["execution_generation"],
                "pending": [{name: one[name] for name in OF_PENDING} for one in now["pending"]]}

    def rows(self):
        with sqlite3.connect(f"file:{self.home / 'state.db'}?mode=ro", uri=True) as db:
            db.row_factory = sqlite3.Row
            def rows(query):
                return [{name: row[name] for name in row.keys() if row[name] is not None} for row in db.execute(query)]
            chats = rows("SELECT message_count, tool_call_count, api_call_count, end_reason FROM sessions")
            queue = {"queue": rows("SELECT * FROM session_admissions ORDER BY seq")} if self.case.get("shows_queue") else {}
            return {"chat": chats[0], "messages": rows("SELECT * FROM messages ORDER BY id"), **queue}

    def clean(self, value, name=""):
        """Puts words in the place of what changes with each run."""
        if name in TIMES and isinstance(value, (int, float)):
            return "<time>"
        if isinstance(value, dict):
            # These lines tell about the computer, and `session.context_breakdown` counts them.
            if value.get("id") in ("system_prompt", "rules"):
                value = {**value, "tokens": "<count>"}
            if value.get("estimated_total"):
                value = {**value, "estimated_total": "<count>"}
            # In one order, so that a name has the same number for each gateway.
            return {key: self.clean(one, key) for key, one in sorted(value.items())
                    if key not in OF_OTHER_PARTS}
        if isinstance(value, list):
            return [self.clean(one) for one in value]
        if isinstance(value, bytes):
            return f"<{len(value)} bytes>"
        if not isinstance(value, str):
            return value
        for path, word in ((self.work, "WORK"), (self.home, "HOME"), (self.user, "USER"), (self.folder, "FOLDER")):
            value = value.replace(str(path), word)
        value = value.replace(self.model.url, "MODEL")
        value = value.replace(f"uid:{os.getuid()}", "uid:N")
        value = NAMES.sub(lambda name: self.known.setdefault(name[0], f"<name {len(self.known)}>"), value)
        value = re.sub(r"after \d+(\.\d+)?s", "after <time>s", value)
        value = re.sub(r"Conversation started: \w+, \w+ \d+, \d+", "Conversation started: <day>", value)
        value = re.sub(r'("(?:duration|duration_s|duration_seconds)": )[\d.]+', r"\1<time>", value)
        # These lines tell about the computer, and `/context` counts them.
        value = re.sub(r"(?m)^(?:Python toolchain: |Host: |You are running inside ).*\n+", "", value)
        return re.sub(r"(?m)^(. (?:System prompt|Rules|Free space) +)~ .*$", r"\1<count>", value)

    def close(self):
        if self.process and self.process.poll() is None:
            self.process.kill()
            self.process.wait()
        self.model.close()


def without_repeats(requests):
    shown, before = [], {}
    for request in requests:
        same = {name for name in ("model", "stream", "stream_options", "tools") if request.get(name) == before.get(name)}
        new = {name: value for name, value in request.items() if name not in same}
        old, messages = before.get("messages", []), request["messages"]
        count = next((place for place, pair in enumerate(zip(old, messages)) if pair[0] != pair[1]), min(len(old), len(messages)))
        if "tools" in new:
            new["tools"] = [tool["function"]["name"] for tool in new["tools"]]
        new["messages"] = [f"<the first {count} messages of the request before>", *messages[count:]] if count else messages
        shown.append(new)
        before = request
    return shown


def play(case):
    begin = time.monotonic()
    # Hermes cuts some texts with a path in them, so the test has a folder of this length too.
    folder = Path(f"/tmp/chat-{secrets.token_hex(4)}")
    folder.mkdir(0o700)
    run = Run(folder.resolve(), case)
    try:
        asyncio.run(asyncio.wait_for(run.play(), PATIENCE))
    except Exception as problem:  # the next case can still work
        run.found["problem"] = f"{type(problem).__name__}: {problem}"
        run.found["output"] = (run.folder / "output").read_text()[-3000:]
    finally:
        run.close()
        found = run.clean(run.found)
        shutil.rmtree(folder)
        print(f"{time.monotonic() - begin:5.1f}s  {case['name']}", file=sys.stderr)
    return found


cases = [case for case in json.loads(Path(CASES).read_text()) if PART in case["name"]]
with ThreadPoolExecutor(int(os.environ.get("AT_THE_SAME_TIME", "4"))) as pool:
    json.dump(list(pool.map(play, cases)), sys.stdout, indent=1, ensure_ascii=False)
print()
