"""Asks Hermes v1.0.8 what is right between a tool and the person who may allow it, for `crates/approval`.

    approval_gate_oracle.py HERMES answers FILE      prints FILE with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md). FILE is
one of the files below in `crates/approval/tests/hermes`. Each case gets its own Python process and its own new folder
`<root>`, with `home`, `home/.hermes` and `work`. This program writes the answer of a case to its "expected". To add a
case, write it without one. Many cases follow the tests of Hermes (MIT, see HERMES-LICENSE).

`turns.json`: calls of the real tools in a chat of the gateway. The commands really run.

    config, files      `config.yaml` as JSON, and what is in `<root>` before the first call
    calls              the calls one after the other, each with "tool", "args" and
        person         what happens to each question of the call: the "choice" of the person with a "reason", "late" (no
                       answer before the time is over), "leaves" (the turn ends), or an object with "stops" (the user stops
                       the turn, for this reason) or with "unreachable" (no chat gets the question, for this reason)
        nobody         true if the chat has no way to ask
        guard          what the model for `approvals.mode: smart` says each time, or an object with "error"
        approval       `security.approval` in `config.yaml` from this call on
        yolo           true to turn the questions of the chat off from this call on, as `/yolo` does
        finite         true for a call in a turn that no person sees, as `hermes chat -q` starts it

An answer has the text for the model, each question, how each question ended, and the lines in the log. After the calls
come the files of the chat (null: gone) and the list of the commands that are always allowed.

`chats.json`: a chat on this computer as its client sees it. Its steps have the time "at", and one of these:

    turn               "starts" or "ends"
    open               asks a question with these fields. "limit" is `approvals.timeout`, and "remote" is true for a chat
                       that shows no limit
    many               asks so many questions, and each one ends without an answer
    join               a client reads the open questions
    answer             the choice of the client for the question "of" (a number from 0, or an id). "turn" is the number of
                       another turn than the one that runs, from 0
    type               the person types this command
    ends               the wait for this question ends without an answer
    restart            the gateway starts again

An answer has what the client gets, the events, and the record of the questions if it changed. After the steps comes what
each tool got: the choice and the reason.

`people.json`: a command of someone in a chat of a messenger, with the questions that wait there, who asked them, and the
`extra` settings of the platform. "managed" is true for a computer whose settings come from a package manager.

`reviewer.json`: the requests to the model for `approvals.mode: smart`. "config" is a part of `config.yaml`, where SERVER
is the address of the server, and "replies" is what the server sends: a status with a body, or "closes" for a connection
that ends. An answer has the requests, the pauses between them in seconds, and the verdict. "shows_log" adds the lines in
the log.

A command can have half of a surrogate pair (`\\ud83d`). The error of Python for it has a place in the script around the
command. That depends on the path of `<root>`, so the answers of `turns.json` do not have it.
"""

import asyncio
import json
import logging
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}
CHAT = "agent:main:local:dm:chat"


def shown(value, signs):
    """Signs in place of what is new in each run."""
    text = json.dumps(value, ensure_ascii=False)
    for name, sign in signs:
        text = text.replace(name, sign)
    text = re.sub(r"\brequest_id=[0-9a-f]{32}\b", "request_id=<id>", text)
    text = re.sub(r"\bproc_[0-9a-f]+\b", "<id>", text)
    text = re.sub(r"\bblocked-\d+-[0-9a-f]{8}\b", "blocked-<id>", text)
    text = re.sub(r'(\\?"pid\\?": )\d+', r"\1<pid>", text)
    return json.loads(text)


class Lines(logging.Handler):
    """The lines of the gate in the log."""

    def __init__(self):
        super().__init__(logging.INFO)
        self.lines = []
        logging.getLogger("approval.gate").setLevel(logging.INFO)
        logging.getLogger("approval.gate").addHandler(self)

    def emit(self, record):
        self.lines.append(f"{record.levelname} {record.name}: {record.getMessage()}")

    def take(self):
        lines, self.lines = self.lines, []
        # The clock is another one in each run.
        return [re.sub(r"after \d+\.\ds", "after <seconds>s", line) for line in lines]


# --- turns.json ---


def tree(root):
    """Each file of the chat with its text. The home of Hermes belongs to other parts."""
    paths = [path for part in ("home", "work") for path in sorted((root / part).rglob("*"))]
    return {
        str(path.relative_to(root)): path.read_text() for path in paths
        if path.is_file() and ".hermes" not in path.relative_to(root).parts
        and path.name != ".motd_shown"}  # some systems write it at a login


def turn(case, root):
    from approval import context, gate
    from gateway import session_context
    from hermes_cli import config
    from terminal_backends.process_registry import process_registry
    from tools import context as tool_context
    from tools import terminal_tool
    from tools.builtin.files import tool as file_tool  # brings the tools into the registry
    from tools.registry import registry

    os.environ["HERMES_EXEC_ASK"] = "1"  # as `start_gateway` does
    log = Lines()
    session_context.set_session_vars(platform="local", session_key=CHAT, session_id="chat", chat_id="chat", chat_type="dm")
    context.set_current_session_key(CHAT)
    before = tree(root)

    def play(call):
        people, guards = list(call.get("person", [])), list(call.get("guard", []))
        questions, ends = [], []
        if "approval" in call:
            settings = {**config.read_raw_config(), "security": {"approval": call["approval"]}}
            config.get_config_path().write_text(json.dumps(settings))
        if call.get("yolo"):
            gate.enable_session_yolo(CHAT)
        os.environ["HERMES_SINGLE_QUERY_SESSION"] = "1" if call.get("finite") else ""

        def ask(request):
            person = people.pop(0) if people else "nobody"
            questions.append({key: value for key, value in request.items() if key != "request_id"})
            gate.observe_gateway_settle(CHAT, request["request_id"], ends.append)
            if person in ("late", "nobody"):
                return
            if person == "leaves":
                gate.unregister_gateway_notify(CHAT)
            elif "unreachable" in person:
                raise ConnectionError(person["unreachable"])
            elif "stops" in person:
                tool_context.set_interrupt(True, reason=person["stops"])
            else:
                gate.resolve_gateway_approval(
                    CHAT, person["choice"], reason=person.get("reason"), request_id=request["request_id"])

        def guard(*_, **__):
            says = guards.pop(0)
            if isinstance(says, dict):
                raise RuntimeError(says["error"])
            return SimpleNamespace(choices=[SimpleNamespace(message=SimpleNamespace(content=says), finish_reason="stop")])

        if not call.get("nobody"):
            gate.register_gateway_notify(CHAT, ask)
        with mock.patch("agent.auxiliary_client.call_llm", guard):
            if call["tool"] == "terminal":
                text = terminal_tool._handle_terminal(call["args"], task_id="chat", session_id="chat")
            else:
                text = registry.get_entry(call["tool"]).handler(call["args"], task_id="chat")
        gate.unregister_gateway_notify(CHAT)
        tool_context.set_interrupt(False)
        expected = len(call.get("person", []))
        assert len(questions) == expected and not guards, f"{questions} for {expected} people in {call}: {text}"
        text = re.sub(r"in position \d+", "in position <number>", text)
        return {"answer": text, "questions": questions, "ends": ends, "log": log.take()}

    answers = [play(call) for call in case["calls"]]
    process_registry.kill_all()
    after = tree(root)
    changed = {name: after.get(name) for name in sorted(before | after) if before.get(name) != after.get(name)}
    return {"calls": answers, "files": changed, "always": config.load_config_readonly().get("command_allowlist") or []}


# --- chats.json ---


async def gateway(home, name):
    """A gateway without a network, as its own tests start it."""
    from gateway.config import GatewayConfig
    from gateway.run import GatewayRunner
    from gateway.session_authority import SessionAuthority, initialize_session_authority
    from persistence_assembly import open_persistence, profile_scope

    SessionAuthority._schedule = lambda self, ref: None  # a turn starts only when the case says so
    persistence = GatewayRunner.persistence = open_persistence(profile_scope(home=home))
    runner = GatewayRunner(GatewayConfig(sessions_dir=home / "sessions"))
    return await initialize_session_authority(
        runner, profile_id=str(home), instance_id=name, persistence=persistence)


async def chat(case, root):
    from approval import gate
    from approval.gateway_wait import _ApprovalEntry
    from gateway import session_pending_controls, session_prompt_restore
    from gateway import session_prompt_ledger as ledger
    from gateway.session_contract import SessionActor
    from gateway.session_controls import AuthorityConnection
    from gateway.session_local import create_local_session
    from persistence_assembly import close_stores_under

    home = root / "home/.hermes"
    now = [0.0]
    session_prompt_restore.time = session_pending_controls.time = SimpleNamespace(
        time=lambda: now[0], monotonic=time.monotonic)
    authority = await gateway(home, "first")
    owner = SessionActor("test-owner", str(home), frozenset({"session:create"}), "fixture")
    ref = create_local_session(authority, owner, {"request_id": "chat", "source": "cli", "model": "x", "toolsets": []})
    waits, turns, events = [], [], []
    signs = [(ref.session_id, "<chat>")]

    def connect():
        rights = ["session:read", "session:submit", "session:control", "session:approve"]
        connection = AuthorityConnection(authority, SimpleNamespace(write=lambda _: None), {
            "provider": "local", "user_id": "test-owner", "profile_id": authority.profile_id,
            "instance_id": authority.instance_id, "capabilities": rights})
        stream = authority.sessions[ref.session_id].event_stream
        publish = stream.publish

        def record(session, payload, *, event_type="message.complete", **more):
            if event_type.startswith("approval."):
                events.append([event_type, json.loads(json.dumps(payload))])
            return publish(session, payload, event_type=event_type, **more)

        stream.publish = record
        return connection

    connection = connect()

    def route():
        return authority.sessions[ref.session_id].route

    def saved():
        return authority.persistence.state_meta.get(ledger.KEY_PREFIX + ref.session_id)

    def running():
        handle = authority._handle(ref)
        return handle.execution_generation if handle.execution_state == "running" else None

    def end(wait, reason):
        """What the tool that waits does at its end (`_await_gateway_decision`)."""
        queue = gate._gateway_queues.get(route(), [])
        if wait in queue:
            queue.remove(wait)
        observers, wait.observers = wait.observers, []
        for observer in observers:
            observer(reason)

    async def open_question(fields, limit, is_remote=False):
        wait = _ApprovalEntry({**fields, "timeout_s": limit})
        gate._gateway_queues.setdefault(route(), []).append(wait)
        signs.append((wait.data["request_id"], f"<question {len(waits)}>"))
        waits.append(wait)
        await asyncio.to_thread(authority.register_approval, ref.session_id, running(), route(), wait.data,
                                timeout_s=None if is_remote or limit <= 0 else limit)  # `prompt_timeout_s`
        return wait

    async def ask(method, **params):
        reply = await connection.dispatch({"id": 1, "method": method, "params": {"session_id": ref.session_id, **params}})
        return reply.get("result", reply.get("error"))

    async def do(step):
        nonlocal authority, connection
        if step.get("turn") == "starts":
            store = authority.persistence.admissions
            store.admit(epoch=authority.epoch, principal_id="test-owner", session_id=ref.session_id,
                        request_id=f"turn-{len(turns)}", payload={"text": "go"})
            turns.append(store.claim(epoch=authority.epoch, session_id=ref.session_id))
            return {"epoch": authority.epoch, "generation": turns[-1].generation}
        if step.get("turn") == "ends":
            gate.unregister_gateway_notify(route())
            for wait in waits:
                await asyncio.to_thread(end, wait, "session_closed")
            authority.persistence.admissions.settle(
                epoch=authority.epoch, admission_id=turns[-1].admission_id, generation=turns[-1].generation,
                outcome="completed")
            authority.sessions[ref.session_id].controls.snapshot(ref.session_id, None)
        elif "open" in step:
            await open_question(step["open"], step["limit"], step.get("remote", False))
        elif "many" in step:
            for number in range(step["many"]):
                wait = await open_question({"command": f"rm -rf old-{number}", "description": "delete"}, 300)
                await asyncio.to_thread(end, wait, "timeout")
            events.clear()
        elif "join" in step:
            return list((await authority.attach(connection.actor, ref, history=False)).prompts)
        elif "answer" in step:
            of = step["of"]
            generation = turns[step["turn"]].generation if "turn" in step else running() or turns[-1].generation
            prompt = waits[of].data["request_id"] if isinstance(of, int) else of
            reply = await ask("approval.respond", prompt_id=prompt, choice=step["answer"], execution_generation=generation)
            await end_answered()
            return reply
        elif "type" in step:
            reply = await ask("slash.exec", command=step["type"])
            await end_answered()
            return reply
        elif "ends" in step:
            await asyncio.to_thread(end, waits[step["ends"]], "timeout")
        elif "restart" in step:
            gate._gateway_queues.clear()
            close_stores_under(home)
            authority = await gateway(home, f"after {authority.epoch}")
            connection = connect()
            return {"epoch": authority.epoch}
        return None

    async def end_answered():
        for wait in waits:
            if wait.event.is_set():
                await asyncio.to_thread(end, wait, "resolved")

    answers, last = [], None
    # Only a client that joined may answer.
    await authority.attach(connection.actor, ref, history=False)
    for step in case["steps"]:
        now[0] = float(step["at"])
        reply = await do(step)
        if "restart" in step:
            await authority.attach(connection.actor, ref, history=False)
        answer = {"reply": reply, "events": list(events)}
        events.clear()
        if (record := saved()) != last:
            answer["record"] = last = record
        answers.append(shown(answer, signs))
    yolo = authority.runner.session_store.lookup_by_session_key(route())
    given = [[wait.result, wait.reason] for wait in waits]
    return {"steps": answers, "answers": given, "yolo": yolo.yolo is True, "is_yolo": gate.is_session_yolo_enabled(route())}


# --- people.json ---


async def people(case, _root):
    from approval import gate
    from approval.gateway_wait import _ApprovalEntry
    from gateway.config import Platform
    from gateway.platforms.event import MessageEvent
    from gateway.run import GatewayRunner
    from gateway.session import SessionSource

    if case.get("managed"):
        os.environ["HERMES_MANAGED"] = "true"
    runner = object.__new__(GatewayRunner)
    runner.config = SimpleNamespace(platforms={Platform.TELEGRAM: SimpleNamespace(extra=case.get("extra", {}))})
    runner.session_store, runner.adapters = None, {}
    source = SessionSource(platform=Platform.TELEGRAM, user_id=case.get("sender", "ann"), user_name="Ann", chat_id="room",
                           chat_type=case.get("chat_type", "group"))
    event = MessageEvent(text=case["text"], source=source)
    route = runner._session_key_for_source(source)
    waits = []
    for question in case.get("waiting", []):
        wait = _ApprovalEntry({"command": question["command"], "timeout_s": 300})
        wait.authority = {**wait.authority, **question["authority"]}
        wait.text_deny_only = question.get("text_deny_only", False)
        waits.append(wait)
        gate._gateway_queues.setdefault(route, []).append(wait)
    command = case["text"].split()[0].lstrip("/")
    text = await getattr(runner, f"_handle_{command}_command")(event)
    return {"text": str(getattr(text, "text", text)), "answers": [[wait.result, wait.reason] for wait in waits],
            "yolo": gate.is_session_yolo_enabled(route)}


# --- reviewer.json ---


def review(case, root):
    replies, requests, pauses = list(case["replies"]), [], []

    class Server(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            self.send_error(404)

        def do_POST(self):
            body = json.loads(self.rfile.read(int(self.headers["content-length"])))
            requests.append({"path": self.path, "authorization": self.headers["authorization"], "body": body})
            reply = replies.pop(0)
            if reply == "closes":
                self.close_connection = True
                return
            data = json.dumps(reply["body"]).encode()
            self.send_response(reply["status"])
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    server = ThreadingHTTPServer(("127.0.0.1", 0), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    model = {"default": "test-model", "provider": "custom", "base_url": f"http://127.0.0.1:{server.server_port}/v1",
             "api_key": "test-key"}
    config = json.dumps({"model": model, **case.get("config", {})}).replace("SERVER", model["base_url"])
    (root / "home/.hermes/config.yaml").write_text(config)

    from agent import auxiliary_client
    from approval import smart

    class Clock:
        sleep = staticmethod(pauses.append)

        def __getattr__(self, name):
            return getattr(time, name)

    log = Lines()
    with mock.patch.object(auxiliary_client, "time", Clock()):
        verdict = smart._smart_approve(case["command"], case["description"])
    server.shutdown()
    assert not replies, f"nobody asked for {replies}"
    lines = {"log": log.take()} if case.get("shows_log") else {}
    return {"requests": requests, "pauses": pauses, "verdict": verdict, **lines}


# --- all files ---

PARTS = {"turns.json": turn, "chats.json": chat, "people.json": people, "reviewer.json": review}


def answer(part, case):
    """The answer for one case, from a Python process of its own."""
    with tempfile.TemporaryDirectory(prefix="chat-") as folder:
        root = Path(folder).resolve()
        case = json.loads(json.dumps(case).replace("<root>", str(root)))
        files = {
            "home/.hermes/config.yaml": json.dumps(case.get("config", {})),
            "home/.profile": f"export PATH=/usr/bin:/bin\n",
            **case.get("files", {}),
        }
        (root / "work").mkdir()
        for name, text in files.items():
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_text(text)
        env = {"HOME": f"{root}/home", "HERMES_HOME": f"{root}/home/.hermes", "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8",
               "TERMINAL_CWD": f"{root}/work", "PYTHONDONTWRITEBYTECODE": "1"}
        run = subprocess.run(
            [sys.executable, "-B", __file__, str(Path(HERMES).resolve()), "case", part], input=json.dumps(case), text=True,
            capture_output=True, cwd=root / "work", env=env, check=False)
        if run.returncode:
            raise SystemExit(f"{case['name']}: {run.stderr[-6000:]}")
        return shown(json.loads(run.stdout.splitlines()[-1]), [(str(root), "<root>")])


def answers(file):
    given = json.loads(file.read_text())
    cases = [{key: value for key, value in case.items() if key != "expected"} for case in given["cases"]]
    with ThreadPoolExecutor(6) as threads:
        found = list(threads.map(lambda case: answer(file.name, case), cases))
    lines = ",\n".join(
        json.dumps({**case, "expected": expected}, ensure_ascii=False) for case, expected in zip(cases, found))
    # A file can have half of a surrogate pair only as `\\ud83d`.
    lines = re.sub("[\ud800-\udfff]", lambda half: f"\\u{ord(half[0]):04x}", lines)
    return f'{{\n"_meta": {json.dumps(SOURCE)},\n"cases": [\n{lines}\n]\n}}\n'


if __name__ == "__main__":
    if WORK == "answers":
        sys.stdout.write(answers(Path(ARGUMENTS[0])))
    else:
        part = PARTS[ARGUMENTS[0]]
        given = part(json.load(sys.stdin), Path(os.environ["HOME"]).parent)
        given = asyncio.run(given) if asyncio.iscoroutine(given) else given
        print()
        print(json.dumps(given), flush=True)
        # Threads of Hermes would keep the process.
        os._exit(0)
