"""Asks the gateway of Hermes v1.0.8 what is right for the gateway of ferrmes.

    gateway_oracle.py HERMES CASES gateways [PART OF A NAME]    does the cases of a JSON file with real gateways
    gateway_oracle.py HERMES CASES firsts [PART OF A NAME]      starts gateways while this program plays the first one
    gateway_oracle.py HERMES CASES readers [PART OF A NAME]     asks one question with a client that does not read
    gateway_oracle.py HERMES CASES frames [PART OF A NAME]      sends frames that are not all requests
    gateway_oracle.py HERMES CASES stops [PART OF A NAME]       stops a gateway while a turn runs
    gateway_oracle.py HERMES CASES answers [PART OF A NAME]     asks questions whose answer ends too early
    gateway_oracle.py HERMES CASES settings [PART OF A NAME]    asks a question with mistakes in the settings
    gateway_oracle.py HERMES CASES outages [PART OF A NAME]     asks questions while the model server has problems
    gateway_oracle.py HERMES CASES chats [PART OF A NAME]       plays chats that are saved in a file, over restarts
    gateway_oracle.py HERMES CASES logs [PART OF A NAME]        reads what a gateway writes to its log
    gateway_oracle.py HERMES CASES rotations                    writes to a log file that other programs change too
    gateway_oracle.py HERMES CASES notes                        reads the notes of the JSON file as a gateway does
    gateway_oracle.py HERMES CASES records                      judges the records of a first gateway in the JSON file
    gateway_oracle.py HERMES CASES limits                       reads what model servers say about their limits
    gateway_oracle.py HERMES CASES numbers [PART OF A NAME]     reads each value as a time and as the size of the log
    gateway_oracle.py HERMES CASES plugins [PART OF A NAME]     starts gateways with plugins in their homes
    gateway_oracle.py HERMES CASES hooks [PART OF A NAME]       starts gateways with hooks in their homes
    gateway_oracle.py HERMES CASES rights [PART OF A NAME]      starts gateways with a plugin that asks for a right
    gateway_oracle.py HERMES CASES looks                        reads config.yaml again and again, with a clock of its own
    gateway_oracle.py HERMES CASES minutes [PART OF A NAME]     counts the warnings of a gateway without work
    gateway_oracle.py HERMES CASES holds [PART OF A NAME]       uses gateways while a plugin computes or keeps Python

HERMES is the Hermes source directory. See test-kit/README.md, "Answers for the gateway in Rust",
for the test environment and how to save a complete set of answers.
"""

import asyncio
import contextlib
import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import socket
import sqlite3
import struct
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from datetime import UTC, datetime, timedelta
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from random import Random
from types import SimpleNamespace

HERMES, CASES, PART, *ARGUMENTS = sys.argv[1:]
COMMAND = [str(Path(sys.executable).with_name("hermes")), "--profile", "default", "gateway", "run"]
# The first start of Hermes in a new home takes long. More of them at the same time do not end sooner.
AT_THE_SAME_TIME = 4
PATIENCE = 120
HALF_OF_A_PAIR = "<half of a pair>"
# Each home gets thousands of files. A small /tmp in memory cannot hold them.
WORK = Path.home() / ".cache" / "ferrmes-gateway-oracle"
CONFIG = """\
model: {provider: custom, base_url: "http://127.0.0.1:PORT/v1", default: small, api_key: secret-1, context_length: 131072}
"""
FILES = ("gateway.lock", "gateway.pid", "gateway_state.json")
STATE = ("gateway_state", "exit_reason", "restart_requested", "desired_state")
NOTES = (".gateway-planned-stop.json", ".gateway-takeover.json")
# The lines of the log of Hermes for the parts that ferrmes has: the name of the logger, and the first words.
EVENTS = {
    ("agent.chat_completion_helpers", "Partial stream delivered before error; returning length-truncated stub with"),
    ("agent.chat_completion_helpers", "Partial stream ended on a context-overflow error after"),
    ("agent.chat_completion_helpers", "Streaming failed after partial delivery, not retrying"),
    ("agent.chat_completion_helpers", "Streaming failed before delivery"),
    ("agent.conversation_loop", "API call"),
    ("agent.conversation_loop", "API call failed"),
    ("agent.conversation_loop", "API call failed after"),
    ("agent.conversation_loop", "Empty response"),
    ("agent.conversation_loop", "Non-retryable client error"),
    ("agent.conversation_loop", "Provider unavailable"),
    ("agent.conversation_loop", "Repeated empty response detected"),
    ("agent.conversation_loop", "Retrying API call in"),
    ("agent.conversation_loop", "Turn ended"),
    ("agent.context_pin", "model.context_length pins gpt-"),
    ("agent.model_metadata", "Could not determine context length for model 'small'"),
    ("agent.stream_diag", "Stream drop on attempt"),
    ("agent.stream_diag", "Stream exhausted on attempt"),
    ("agent.turn_context", "conversation turn"),
    ("dotenv.main", "python-dotenv could not parse statement starting at line"),
    ("gateway.config", "Failed to process config.yaml — falling back to .env"),
    ("gateway.control_socket", "Gateway control socket listening at"),
    ("gateway.platforms.base", "[Local] Sending response"),
    ("gateway.run", "Auto-started gateway"),
    ("gateway.run", "Exiting with code"),
    ("gateway.run", "Gateway drain timed out after"),
    ("gateway.run", "Gateway stopped"),
    ("gateway.run", "Gateway stopped by an unexpected signal — persisting gateway_state"),
    ("gateway.run", "Gateway will continue running for cron job execution."),
    ("gateway.run", "Ignoring control interrupt message for session agent"),
    ("gateway.run", "No messaging platforms enabled."),
    ("gateway.run", "Press Ctrl+C to stop"),
    ("gateway.run", "Received SIGTERM — initiating shutdown"),
    ("gateway.run", "Refusing to start a second gateway on this host"),
    ("gateway.run", "Secret redaction"),
    ("gateway.run", "Shutdown context"),
    ("gateway.run", "Shutdown phase"),
    ("gateway.run", "Session storage"),
    ("gateway.run", "Skipping .clean_shutdown marker — drain timed out with interrupted agents; next startup will recover their interrupted turns."),
    ("gateway.run", "Starting Hermes Gateway..."),
    ("gateway.run", "Stopping gateway..."),
    ("gateway.run", "Timed out flushing terminal gateway runtime status"),
    ("gateway.run", "inbound message"),
    ("gateway.run", "response ready"),
    ("gateway.run", "✓ local disconnected"),
    ("gateway.run_sessions_only", "Sessions-only gateway"),
    ("gateway.session_controls", "client_gone session"),
    ("gateway.session_settlement_recovery", "Admission"),
    ("gateway.session_settlement_recovery", "Settlement of admission"),
    ("gateway.status", "Failed to persist gateway runtime status; later updates will retry"),
    ("hermes_cli.config", "Config ref '${env"),
    ("hermes_cli.config", "Config ref '${vault"),
    ("hermes_cli.config", "config.yaml"),
    ("hermes_cli.gateway", "gateway run refused"),
    ("hermes_state", "The disk holding"),
    ("run_agent", "Interrupt requested"),
    ("tui_gateway.ws", "ws accepted peer"),
    ("tui_gateway.ws", "ws closed peer"),
    ("tui_gateway.ws", "ws parse error peer"),
}

# The lines of the gateway that `plugins` looks for. The first three show how far the start is.
START_LINES = ("INFO gateway.control_socket: Gateway control socket listening", "INFO gateway.run: Starting Hermes Gateway",
               "INFO gateway.run: Press Ctrl+C to stop", "WARNING gateway.run: plugin discovery failed at gateway startup")


def start_time(pid):
    return int(Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[19])


class NotReady(Exception):
    def __init__(self, exit_code, output):
        super().__init__(f"not ready, exit code {exit_code}\n{output}")
        self.exit_code = exit_code


class Run:
    """One gateway in its own home. No setting of the person who runs this reaches it."""

    def __init__(self, folder, case):
        self.user, self.home = folder / "user", folder / "home" / case.get("profile", "")
        self.case, self.output = case, folder / "output"
        self.user.mkdir()
        self.home.mkdir(parents=True, exist_ok=True)
        self.write_settings("config.yaml", case.get("config", CONFIG), case.get("config_is"))
        if mode := case.get("state_mode"):
            (self.home / "gateway_state.json").write_text("{}")
            (self.home / "gateway_state.json").chmod(int(mode, 8))
        if text := case.get("dotenv"):
            self.write_settings(".env", text, case.get("dotenv_is"))
        for name, text in case.get("files", {}).items():
            (self.home / name).parent.mkdir(parents=True, exist_ok=True)
            (self.home / name).write_text(text.replace("HOME/", f"{self.home}/"))
        for name in case.get("read_only", []):
            (self.home / name).chmod(0o555)
        if case.get("log_is_a_file"):
            (self.home / "logs").touch()
        if case.get("managed"):
            (self.home / ".managed").touch()
            for name in ("cron", "sessions", "logs", "memories"):
                (self.home / name).mkdir()
        self.home.chmod(int(case.get("home_mode", "700"), 8))
        if case.get("group_acl"):
            # Each new file gets rights for the group from the folder, whatever the umask is.
            entries = [(1, 7, 2**32 - 1), (4, 5, 2**32 - 1), (32, 0, 2**32 - 1)]
            acl = struct.pack("<I", 2) + b"".join(struct.pack("<HHI", *entry) for entry in entries)
            os.setxattr(self.home, "system.posix_acl_default", acl)
        self.bin = folder / "bin"
        self.bin.mkdir()
        if state := case.get("service"):
            # A service of systemd for this home. Its name comes from the path of the home.
            name = f"hermes-gateway-{hashlib.sha256(str(self.home.resolve()).encode()).hexdigest()[:8]}.service"
            units = self.user / "config" / "systemd" / "user"
            units.mkdir(parents=True)
            (units / name).write_text("[Service]\nExecStart=/bin/true\n")
            systemctl = self.bin / "systemctl"
            systemctl.write_text(f"#!/bin/sh\ncase \"$*\" in *is-active*) echo {state};; *) echo running;; esac\n")
            systemctl.chmod(0o755)
        self.shown = self.home
        if case.get("home_link"):
            self.shown = folder / "link"
            self.shown.symlink_to(self.home)
        self.errors = folder / "errors"
        self.wait_until_settled()
        with self.output.open("w") as output, self.errors.open("w") as errors:
            self.process = self.start(case.get("options", []), {}, output, errors)

    def write_settings(self, name, text, kind=None):
        path = self.home / name
        if kind == "a folder":
            return path.mkdir()
        end = b"# \xe9\n" if kind == "not UTF-8" else b""
        path.write_bytes(text.replace("PORT", str(self.case.get("port", 9))).encode() + end)
        if kind == "closed":
            path.chmod(0)

    def wait_until_settled(self):
        """Hermes reads a file again that was less than two seconds old at the last time, see `mtime_is_racy` in `utils/files.py`."""
        if self.case.get("settles"):
            time.sleep(max(0, (self.home / "config.yaml").stat().st_ctime + 2.1 - time.time()))

    def start(self, options, env, output, errors=subprocess.DEVNULL):
        env = {"PATH": f"{self.bin}:{Path(COMMAND[0]).parent}:/usr/bin:/bin", "HOME": str(self.user),
               "TMPDIR": str(self.user), "XDG_CONFIG_HOME": str(self.user / "config"),
               "HERMES_HOME": str(self.shown), "LANG": "C.UTF-8", "HERMES_DISABLE_LAZY_INSTALLS": "1",
               **self.case.get("env", {}), **env}
        env = {name: value.replace("HOME/", f"{self.home}/") for name, value in env.items()}
        command = [COMMAND[0], *COMMAND[3:]] if "profile" in self.case else COMMAND
        return subprocess.Popen([*command, *options], env=env, stdin=subprocess.DEVNULL, stdout=output,
                                stderr=errors, umask=int(self.case.get("umask", "022"), 8))

    def control(self, verb, **params):
        """Sends one request to the control socket. Returns nothing if the gateway does not listen yet."""
        return self.request({"protocol": 1, "verb": verb, "params": params}, 10)

    def request(self, request, patience=PATIENCE):
        """Sends any request to the control socket. Returns nothing if no answer comes."""
        pointer = self.home / "gateway.sock.path"
        try:
            path = pointer.read_text() if pointer.exists() else str(self.home / "gateway.sock")
            with socket.socket(socket.AF_UNIX) as client:
                client.settimeout(patience)
                client.connect(path)
                client.sendall(json.dumps(request).encode() + b"\n")
                return json.loads(client.makefile().readline())
        except OSError, ValueError:
            return None

    def wait_until_ready(self):
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end and self.process.poll() is None:
            answer = self.control("identify")
            if answer and answer["result"].get("state") == "ready":
                return answer["result"]
            time.sleep(0.2)
        raise NotReady(self.process.poll(), self.output.read_text())

    def without_names(self, text):
        text = text.replace(str(self.shown), "HOME").replace(str(self.home), "HOME")
        return re.sub(r"\x1b\[[0-9;]*m", "", text).replace(str(self.process.pid), "PID")

    def write_note(self, name):
        record = {"target_pid": self.process.pid, "target_start_time": start_time(self.process.pid),
                  "written_at": datetime.now(UTC).isoformat()}
        new = self.home / f"{name}.new"
        new.write_text(json.dumps(record))
        new.rename(self.home / name)

    def turns(self):
        return json.loads((self.home / "gateway_state.json").read_text())["active_agents"]

    async def ask(self, question):
        """Begins a turn. No model answers, so Hermes tries it again and again."""
        client = await Client.connect(self)
        chat = (await client.call("session.create", request_id="1", source="cli", cwd="/"))["session_id"]
        await client.call("prompt.submit", session_id=chat, input_id="a", text=question)
        while self.turns() != 1:
            await asyncio.sleep(0.1)

    async def interrupt(self):
        client = await Client.connect(self)
        chat = (await client.call("session.create", request_id="1", source="cli", cwd="/"))
        await client.call("session.interrupt", session_id=chat["session_id"],
                          execution_generation=chat["execution_generation"])

    def do(self, step):
        match step:
            case {"signal": name}:
                self.process.send_signal(getattr(signal, f"SIG{name}"))
                time.sleep(0.02)
            case {"note": name}:
                self.write_note(name)
            case {"desired_state": wanted}:
                # As the start and stop commands in a container do.
                path = self.home / "gateway_state.json"
                path.write_text(json.dumps(json.loads(path.read_text()) | {"desired_state": wanted}))
            case {"chmod": mode}:
                self.home.chmod(int(mode, 8))
            case {"ticket": _}:
                identity = self.control("identify")["result"]
                answer = self.control("session-ticket", profile_id=identity["served_profiles"][0]["profile_id"],
                                      instance_id=identity["instance_id"], purpose="interactive")
                return {"ticket": answer["ok"], "error": answer.get("error")}
            case {"says": _}:
                """What it says about its kind and its work."""
                kinds = [self.control(verb)["result"].get("sessions_only") for verb in ("identify", "status")]
                work = [self.control("active-work", **params)["result"]
                        for params in ({}, {"profile": "default"}, {"profile": "ops"})]
                return {"sessions_only": kinds, "work": [found | {"pid": "PID"} for found in work]}
            case {"ask": question}:
                asyncio.run(asyncio.wait_for(self.ask(question), PATIENCE))
            case {"pipe": name}:
                # Who reads or writes it waits, as with a disk that does not answer.
                time.sleep(3)  # Hermes writes it some more times after its start
                (self.home / name).unlink()
                os.mkfifo(self.home / name, 0o600)
            case {"folder": name}:
                # Nobody can put a file in its place.
                time.sleep(3)
                (self.home / name).unlink()
                (self.home / name).mkdir()
            case {"beside": options}:
                # The gateway of another install of Hermes. It ends before the next step.
                folder = self.home.parent / "beside"
                folder.mkdir()
                other = Run(folder, self.case | {"options": options, "env": {"HOME": str(self.user)}})
                try:
                    other.wait_until_ready()
                    other.process.send_signal(signal.SIGINT)
                    code = other.process.wait(PATIENCE)
                except NotReady as error:
                    code = f"not ready: {error.exit_code}"
                return {"exit_code": code, "first_runs": self.process.poll() is None}
            case {"interrupt": _}:
                asyncio.run(asyncio.wait_for(self.interrupt(), PATIENCE))
            case {"looks": seconds}:
                """What others see after some time."""
                time.sleep(seconds)
                state = json.loads((self.home / "gateway_state.json").read_text())
                identity = self.control("identify")["result"]
                return {name: state.get(name) for name in STATE} | {
                    "says": [identity.get("state"), identity.get("drain_reason")]}
            case {"on_a_terminal": env}:
                """A second gateway whose stdout is a terminal."""
                ours, theirs = os.openpty()
                second = self.start([], {"TERM": "xterm", **env}, theirs)
                os.close(theirs)
                second.wait(PATIENCE)
                output = os.read(ours, 100_000).decode().replace("\r\n", "\n")
                os.close(ours)
                return {"output": output.replace(str(self.process.pid), "PID")}
            case {"second": options}:
                begin = time.monotonic()
                second = self.start(options, step.get("env", {}), subprocess.PIPE)
                if step.get("stays"):
                    # It takes the place of the first one, and the next steps are for it.
                    first, self.process = self.process, second
                    first_code = first.wait(PATIENCE)
                    self.wait_until_ready()
                    return {"first_exit_code": first_code}
                output, _ = second.communicate(timeout=PATIENCE)
                print(f"{self.case['name']}: {time.monotonic() - begin:.1f} s", file=sys.stderr)
                return {"exit_code": second.returncode, "output": self.without_names(output.decode())}
        return None


def end_all(folder):
    """Ends the programs that Hermes left behind, so that they do not fill the folder again after its removal."""
    mark = f"={folder}/".encode()
    while pids := [path.parent.name for path in Path("/proc").glob("[0-9]*/environ") if mark in read(path)]:
        for pid in pids:
            with contextlib.suppress(ProcessLookupError):
                os.kill(int(pid), signal.SIGKILL)
        time.sleep(0.1)


def read(path):
    try:
        return path.read_bytes()
    except OSError:  # it ended, or it belongs to another user
        return b""


def answer(case):
    """Does one case. A gateway that replaces another one gets more tries.

    Hermes looks every 0.5 s if the old gateway is gone. The old one needs about as long to end, and its last threads
    can still hold the lock of the user when its process counts as gone. Then the new one ends with 75. It is the same
    case, so only a run in which the new one stays counts.
    """
    tries = 8 if any(step.get("stays") for step in case["do"]) else 1
    for left in reversed(range(tries)):
        try:
            return answer_once(case)
        except NotReady as error:
            if not left or error.exit_code != 75:
                raise


def answer_once(case):
    with tempfile.TemporaryDirectory(dir=WORK) as folder:
        run = Run(Path(folder), case)
        try:
            run.wait_until_ready()
            modes = {name: f"{(run.home / name).stat().st_mode & 0o777:o}" for name in (".", *FILES)}
            steps = [found for step in case["do"] if (found := run.do(step))]
            exit_code = run.process.wait(PATIENCE)
        finally:
            end_all(folder)
        is_there = (run.home / "gateway_state.json").is_file()
        state = json.loads((run.home / "gateway_state.json").read_text()) if is_there else {}
        return {
            "name": case["name"], "modes": modes, "steps": steps, "exit_code": exit_code,
            "state": {name: state.get(name) for name in STATE},
            "state_mode": f"{(run.home / 'gateway_state.json').stat().st_mode & 0o777:o}",
            "left": [name for name in (*FILES, *NOTES) if (run.home / name).exists()],
        }


def in_gateways(cases):
    WORK.mkdir(parents=True, exist_ok=True)
    return at_the_same_time(answer, cases)


class First:
    """This program as the first gateway of the user: it holds the lock, leaves a record and answers questions."""

    def __init__(self, folder, case):
        self.case, self.home, self.locks = case, folder / "home", folder / "locks"
        # Without a name in the record, a second gateway looks in its own home.
        first_home = self.home if case.get("record") == "no home" else self.home / "profiles" / "ops"
        first_home.mkdir(parents=True)
        self.locks.mkdir(mode=0o700)
        self.lock = (self.locks / "host-gateway.lock").open("w")
        fcntl.flock(self.lock, fcntl.LOCK_EX)
        self.process, self.pid = None, os.getpid()
        if command := case.get("process"):
            # A process that a gateway can end. It has the lock as its stdin.
            self.process = subprocess.Popen(["/bin/sh", "-c", command], stdin=self.lock, stdout=subprocess.PIPE)
            self.lock.close()
            self.pid = self.process.pid
            self.child = int(self.process.stdout.readline())
        record = {"role": "gateway", "pid": self.pid, "startTime": start_time(self.pid), "protocolVersion": 1}
        if of_home := case.get("process_file"):
            (self.home / "gateway.pid").write_text(json.dumps({
                "pid": self.pid, "kind": "hermes-gateway", "argv": ["hermes", "gateway", "run"],
                "start_time": start_time(self.pid), "hermes_home": of_home.replace("HOME", str(self.home))}))
        if case.get("record") != "no home":
            record["home"] = str(first_home)
        if case.get("record") != "nothing":
            (self.locks / "host-gateway.json").write_text(json.dumps(record))
        path = first_home / "gateway.sock"
        if pointer := case.get("pointer"):
            path = folder / "short.sock"
            if pointer == "pipe":
                os.mkfifo(first_home / "gateway.sock.path")
            else:
                (first_home / "gateway.sock.path").write_text(pointer.replace("PATH", str(path)))
        self.listener = socket.create_server(str(path), family=socket.AF_UNIX)
        path.chmod(0o600)
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                client, _ = self.listener.accept()
            except OSError:  # the end of the case
                return
            with client, client.makefile("rwb") as lines:
                verb = json.loads(lines.readline())["verb"]
                result = json.loads(json.dumps(self.case["says"].get(verb)).replace("HOME", str(self.home)))
                if result is not None and verb == "identify":
                    result.setdefault("pid", self.pid)
                lines.write(json.dumps({"ok": result is not None, "protocol": 1, "result": result}).encode() + b"\n")

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.listener.shutdown(socket.SHUT_RDWR)
        self.listener.close()
        self.lock.close()
        if self.process:
            for pid in (self.child, self.pid):
                with contextlib.suppress(ProcessLookupError):
                    os.kill(pid, signal.SIGKILL)
            self.process.wait()

    def left(self):
        """Which of its processes still run."""
        if not self.process:
            return {}
        states = [read(Path(f"/proc/{pid}/stat")).decode().rpartition(") ")[2][:1] for pid in (self.pid, self.child)]
        return {"first_runs": [state not in ("", "Z") for state in states]}


def in_firsts(cases):
    """Starts a gateway beside the first one, and stops it if it stays."""
    WORK.mkdir(parents=True, exist_ok=True)

    def answer(case):
        with tempfile.TemporaryDirectory(dir=WORK) as folder, First(Path(folder), case) as first:
            env = case.get("env", {}) | {"HERMES_GATEWAY_LOCK_DIR": str(first.locks)}
            run = Run(Path(folder), case | {"env": env})
            try:
                if name := case.get("signal"):
                    begin = time.monotonic()
                    while b"Replacing existing gateway" not in read(run.home / "logs" / "agent.log"):
                        if time.monotonic() - begin > PATIENCE:
                            raise RuntimeError("it does not replace the first one")
                        time.sleep(0.1)
                    run.process.send_signal(getattr(signal, name))
                run.wait_until_ready()
                found = {"stays": True} | first.left()
                run.process.send_signal(signal.SIGINT)
                return {"name": case["name"], **found, "exit_code": run.process.wait(PATIENCE), "output": None}
            except NotReady as error:
                output = run.without_names(run.output.read_text()).replace(str(first.pid), "FIRST")
                state = json.loads(read(run.home / "gateway_state.json") or "{}")
                if state:
                    first_state = {"state": {name: state.get(name) for name in STATE}}
                else:
                    first_state = {}
                return {"name": case["name"], "stays": False, **first.left(), "exit_code": error.exit_code,
                        "output": output, **first_state}
            finally:
                end_all(folder)

    return at_the_same_time(answer, cases)


def at_the_same_time(answer, cases):
    if ARGUMENTS:
        cases = [case for case in cases if ARGUMENTS[0] in case["name"]]
    with ThreadPoolExecutor(AT_THE_SAME_TIME) as pool:
        answers = [(case["name"], pool.submit(answer, case)) for case in cases]
    if failed := [f"{name}: {found.exception()}" for name, found in answers if found.exception()]:
        sys.exit("\n".join(failed))  # a part of the answers must not replace all of them
    return [found.result() for _, found in answers]


class Model:
    """Answers each question with many parts, and ends the answer when it is told to."""

    def __init__(self, parts, size):
        self.end, self.sent = threading.Event(), threading.Event()
        model = self
        # Hermes stops an answer that repeats itself.
        random = Random(1)
        self.texts = ["".join(random.choices("abcdefgh ", k=size)) for _ in range(parts)]
        chunks = [b"data: " + json.dumps({"choices": [{"index": 0, "delta": {"content": text}}]}).encode() + b"\n\n"
                  for text in self.texts]

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def do_GET(self):
                self.send_error(404)

            def do_POST(self):
                self.rfile.read(int(self.headers["Content-Length"]))
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                with contextlib.suppress(OSError):  # the gateway stopped the turn
                    for chunk in chunks:
                        self.wfile.write(chunk)
                    model.sent.set()
                    model.end.wait(PATIENCE)
                    self.wfile.write(b'data: {"choices": [{"delta": {}, "finish_reason": "stop"}]}\n\ndata: [DONE]\n\n')

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


class Client:
    """One WebSocket. It takes frames from the network only when somebody waits for one."""

    def __init__(self, socket):
        self.socket, self.events, self.last_id = socket, [], 0

    @classmethod
    async def connect(cls, run, has_small_buffers=False):
        import websockets
        identity = run.control("identify")["result"]
        ticket = run.control("session-ticket", profile_id=identity["served_profiles"][0]["profile_id"],
                             instance_id=identity["instance_id"], purpose="interactive")["result"]["ticket"]
        address = identity["api_origin"].replace("http", "ws") + "/api/ws"
        network = socket.socket()
        if has_small_buffers:
            # If the client stops reading, about 72 KB fill the connection. With the defaults of Linux, it takes more
            # than 4 MB. The send buffer of the gateway grows with the size of a segment.
            network.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
            network.setsockopt(socket.IPPROTO_TCP, socket.TCP_MAXSEG, 536)
        network.connect(("127.0.0.1", int(identity["api_origin"].rsplit(":", 1)[1])))
        return cls(await websockets.connect(
            address, sock=network, max_queue=1, max_size=None, ping_interval=None,
            subprotocols=["hermes-gateway-v1", f"hermes-gateway-ticket.{ticket}"]))

    async def next(self):
        return json.loads(await asyncio.wait_for(self.socket.recv(), PATIENCE))

    async def call(self, method, **params):
        self.last_id += 1
        await self.socket.send(json.dumps({"jsonrpc": "2.0", "id": self.last_id, "method": method, "params": params}))
        while (frame := await self.next()).get("id") != self.last_id:
            self.events.append(frame["params"])
        return frame.get("result") or frame

    async def next_event(self):
        return self.events.pop(0) if self.events else (await self.next())["params"]


async def ask_and_do_not_read(run, case, model):
    slow, other = await Client.connect(run, has_small_buffers=True), await Client.connect(run)
    chat = (await slow.call("session.create", request_id="1", source="oneshot", cwd="/"))["session_id"]
    accepted = await slow.call("prompt.submit", session_id=chat, input_id="a", text="Hello?", finite=True)

    async def receipt():
        return await other.call("prompt.receipt", session_id=chat, admission_id=accepted["admission_id"],
                                include_result=True)

    if not await asyncio.to_thread(model.sent.wait, PATIENCE):
        raise RuntimeError("the gateway did not take all parts")
    await asyncio.sleep(3)  # the gateway also needs time for the parts
    found = {"name": case["name"], "status_after_the_parts": (await receipt())["status"], "turns": [run.turns()]}
    now = await other.call("session.resume", session_id=chat)
    # The turn stops when its only client goes away, so this one must not watch the chat.
    await other.call("session.detach", session_id=chat, subscription_id=now["subscription_id"])
    requests = {
        "question": ("runtime.describe", {}),
        "message": ("prompt.submit", {"session_id": chat, "input_id": "b", "text": "And now?", "finite": True}),
        "stop": ("session.interrupt", {"session_id": chat, "execution_generation": now["execution_generation"]}),
        "wrong stop": ("session.interrupt", {"session_id": chat, "execution_generation": 7}),
    }

    async def send(name):
        method, params = requests[name]
        await slow.socket.send(json.dumps({"jsonrpc": "2.0", "id": name, "method": method, "params": params}))

    text = "".join(model.texts).strip()
    if case.get("reads_before_the_end"):
        found |= await read_late(slow, chat, text)
    if case.get("goes_away"):
        slow.socket.transport.abort()
    if case.get("sends"):
        await asyncio.sleep(10)  # an answer before the connection is full would still reach the client
        for request in case["sends"]:
            for _ in range(request.get("times", 1)):
                await send(request["name"])
    if acts := any(case.get(act) for act in ("reads_before_the_end", "goes_away", "sends")):
        await asyncio.sleep(2)
        found["status_after_the_client"] = (await receipt())["status"]
    model.end.set()
    while (end := await receipt())["status"] != "terminal":
        await asyncio.sleep(0.2)
    if end["outcome"] == "failed":
        raise RuntimeError(str(end)[-2000:])
    await asyncio.sleep(2)
    found["turns"].append(run.turns())
    found |= {"outcome": end["outcome"], "has_whole_answer": end["result"]["final_response"].strip() == text}
    if not acts:
        found |= await read_late(slow, chat, text)
    if case.get("sends"):
        messages = (await other.call("session.resume", session_id=chat))["messages"]
        found["questions"] = [message["content"] for message in messages if message["role"] == "user"]
    return found


async def read_late(slow, chat, text):
    """Reads what waited for the client, and returns how it ends."""
    last, seen = None, ""
    while last not in ("message.complete", "session.replay_gap"):
        event = await slow.next_event()
        last = event["type"]
        seen += event["payload"]["text"] if last == "message.delta" else ""
    found = {"last_event": last, "saw_whole_answer": seen.strip() == text}
    if last == "session.replay_gap":
        with contextlib.suppress(TimeoutError):
            async with asyncio.timeout(1):
                # Hermes also tells each client about its channels.
                while (later := await slow.next_event()).get("session_id") != chat:
                    pass
            found["event_after_the_gap"] = later["type"]
        now = await slow.call("session.resume", session_id=chat)
        gap = event["payload"]
        found |= {"gap": sorted(gap), "same_epoch": gap["replay_epoch"] == now["replay_epoch"],
                  "gap_is_before_the_end": gap["latest_seq"] < now["last_sequence"]}
    return found


async def send_frames(run, case):
    """Sends each frame of the case, and returns the answers before the one to one more request."""
    import websockets
    client = await Client.connect(run)
    await client.next()  # the greeting
    chat = (await client.call("session.create", request_id=case["name"]))["session_id"] if case.get("in_a_chat") else ""
    found = {"name": case["name"], "answers": []}
    try:
        for frame in case["sends"]:
            await client.socket.send(bytes(frame["bytes"]) if isinstance(frame, dict) else frame.replace("CHAT", chat))
        await asyncio.sleep(1)  # the answer to a stop does not wait for the others
        await client.socket.send(json.dumps({"jsonrpc": "2.0", "id": "end", "method": "session.stats"}))
        while (frame := await client.next()).get("id") != "end":
            if frame.get("method") != "event":
                if len(str(frame.get("result"))) > 50:
                    frame["result"] = "a long one"
                found["answers"].append(frame)
    except websockets.ConnectionClosed as closed:
        found["close"] = closed.rcvd and [closed.rcvd.code, closed.rcvd.reason]
    return found


def in_frames(cases):
    WORK.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=WORK) as folder:
        run = Run(Path(folder), {"options": ["--sessions-only"]})
        try:
            run.wait_until_ready()
            return at_the_same_time(lambda case: asyncio.run(asyncio.wait_for(send_frames(run, case), PATIENCE)), cases)
        finally:
            end_all(folder)


def in_readers(cases):
    WORK.mkdir(parents=True, exist_ok=True)

    def answer(case):
        model = Model(case["parts"], case["size"])
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            run = Run(Path(folder), {**case, "options": ["--sessions-only"], "port": model.server.server_port})
            try:
                run.wait_until_ready()
                return asyncio.run(asyncio.wait_for(ask_and_do_not_read(run, case, model), 2 * PATIENCE))
            finally:
                end_all(folder)
                model.server.shutdown()

    return at_the_same_time(answer, cases)


async def stop_during_a_turn(run, case, model):
    """Sends a signal while a turn runs, and writes down what its client and the other clients see."""
    import websockets
    client, other = await Client.connect(run), await Client.connect(run)
    chat = (await client.call("session.create", request_id="1", source="cli", cwd="/"))["session_id"]
    await client.call("prompt.submit", session_id=chat, input_id="a", text="Hello?")
    if not await asyncio.to_thread(model.sent.wait, PATIENCE):
        raise RuntimeError("the gateway asked no question")
    if case.get("has_a_waiting_message"):
        await client.call("prompt.submit", session_id=chat, input_id="b", text="And now?")
    await asyncio.sleep(0.5)
    begin = time.monotonic()
    run.process.send_signal(getattr(signal, f"SIG{case['signal']}"))
    found = {"name": case["name"]}

    async def look():
        """What a gateway that waits for its turn still does."""
        if not case.get("looks"):
            return
        await asyncio.sleep(1)
        state = json.loads((run.home / "gateway_state.json").read_text())
        identity = run.control("identify")["result"]
        found["state"] = {name: state.get(name) for name in STATE}
        found["work"] = [{**unit, "session": unit["session"].replace(chat, "CHAT"), "pid": unit["pid"] == run.process.pid,
                          **{name: isinstance(unit[name], float) for name in ("elapsed_s", "idle_s")}}
                         for unit in state["active_work"]]
        found["says"] = {name: identity.get(name) for name in ("state", "drain_reason")}
        found["capabilities"] = len(identity.get("capabilities") or []) > 0
        ticket = run.control("session-ticket", profile_id=identity["served_profiles"][0]["profile_id"],
                             instance_id=identity["instance_id"], purpose="interactive")
        found["ticket"] = ticket["ok"] or ticket
        for name, method, params in (
                ("describe", "runtime.describe", {}),
                ("resume", "session.resume", {"session_id": chat}),
                ("new_chat", "session.create", {"request_id": "2", "source": "cli", "cwd": "/"}),
                ("same_message", "prompt.submit", {"session_id": chat, "input_id": "a", "text": "Hello?"}),
                ("message", "prompt.submit", {"session_id": chat, "input_id": "b", "text": "And now?"})):
            try:
                answer = await other.call(method, **params)
                found[name] = answer.get("error", "good")
            except websockets.ConnectionClosed as closed:
                found[name] = f"closed with {closed.rcvd and closed.rcvd.code}"

    async def answer():
        if seconds := case.get("answers_after"):
            await asyncio.sleep(seconds)
            model.end.set()

    async def watch():
        last = {}
        try:
            while True:
                event = await client.next_event()
                if event["type"] == "message.complete":
                    last = {name: event["payload"].get(name) for name in ("status", "text")}
                    found.setdefault("ends", []).append(last)
        except websockets.ConnectionClosed as closed:
            found["close"] = closed.rcvd and [closed.rcvd.code, closed.rcvd.reason]

    await asyncio.gather(look(), answer(), watch())
    found["exit_code"] = await asyncio.to_thread(run.process.wait, PATIENCE)
    found["seconds"] = int(time.monotonic() - begin)
    state = json.loads((run.home / "gateway_state.json").read_text())
    found["last_state"] = {name: state.get(name) for name in STATE}
    return found


def in_stops(cases):
    WORK.mkdir(parents=True, exist_ok=True)

    def answer(case):
        model = Model(2, 5)
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            run = Run(Path(folder), {**case, "config": CONFIG + case.get("config", ""), "options": ["--sessions-only"],
                                     "port": model.server.server_port})
            try:
                run.wait_until_ready()
                return asyncio.run(asyncio.wait_for(stop_during_a_turn(run, case, model), PATIENCE))
            finally:
                end_all(folder)
                model.server.shutdown()

    return at_the_same_time(answer, cases)


def all_parts(parts):
    """A part can stand for many: `times` parts with their number in place of `#`."""
    for part in parts:
        if isinstance(part, str):
            yield part
        else:
            yield from (part["text"].replace("#", str(number)) for number in range(part["times"]))


def shorten(text):
    return text if len(text) < 2000 else f"{text[:20]} and so on, {len(text)} characters"


class Script:
    """Gives each question the replies of its case. The question is the name of the case."""

    ENDS = {"complete": ["stop"], "limit": ["length"], "no reason": [], "closed": None, "reset": None, "held": None,
            "silent": None}

    def __init__(self, cases):
        self.replies = {case["name"]: list(case["replies"]) for case in cases}
        self.asked = {case["name"]: [] for case in cases}
        self.may_answer = {case["name"]: threading.Event() for case in cases}
        script = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_):
                pass

            def do_GET(self):
                self.send_error(404)

            def write(self, text):
                self.wfile.write(f"{len(text.encode()):x}\r\n{text}\r\n".encode())
                self.wfile.flush()

            def do_POST(self):
                request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                chat = [[message["role"], message["content"]] for message in request["messages"]
                        if message["role"] != "system"]
                name = chat[0][1].split("\n\n")[0]  # Hermes can put a reminder after the question
                if not request.get("stream") or name not in script.asked:  # Hermes looks for a title of the chat
                    return self.send_error(404)
                script.asked[name].append(chat)
                script.may_answer[name].wait(PATIENCE)
                reply = script.replies[name].pop(0)
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.send_header("Transfer-Encoding", "chunked")
                self.end_headers()
                self.close_connection = True
                with contextlib.suppress(OSError):  # the gateway stopped the turn
                    for part in all_parts(reply["parts"]):
                        kind = reply.get("as", "content")
                        if kind == "reasoning_details":
                            part = [{"type": "reasoning.text", "text": part}]
                        self.write(f'data: {json.dumps({"choices": [{"index": 0, "delta": {kind: part}}]})}\n\n')
                    reasons = script.ENDS[reply["end"]]
                    for reason in reasons or []:
                        self.write(f'data: {json.dumps({"choices": [{"delta": {}, "finish_reason": reason}]})}\n\n')
                    if reasons is not None:
                        self.write("data: [DONE]\n\n")
                    if reply["end"] in ("held", "silent"):
                        self.connection.settimeout(PATIENCE)
                        self.rfile.read(1)
                    if reply["end"] == "reset":
                        self.connection.shutdown(socket.SHUT_RDWR)
                    else:
                        self.write("")

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


async def ask_for_an_answer(run, case, script):
    viewer, other = await Client.connect(run), await Client.connect(run)
    made = await viewer.call("session.create", request_id=case["name"], source="cli", cwd="/")
    chat = made["session_id"]
    accepted = await viewer.call("prompt.submit", session_id=chat, input_id="a", text=case["name"],
                                 finite=case["finite"])
    if not case["watched"]:
        await viewer.call("session.detach", session_id=chat, subscription_id=made["subscription_id"])
    script.may_answer[case["name"]].set()

    async def receipt():
        return await other.call("prompt.receipt", session_id=chat, admission_id=accepted["admission_id"],
                                include_result=True)

    work = None
    if any(reply["end"] == "held" for reply in case["replies"]):
        while not script.asked[case["name"]]:
            await asyncio.sleep(0.1)
        await asyncio.sleep(2)  # the gateway needs time for the parts
        work = (await asyncio.to_thread(run.control, "active-work"))["result"]["active_work"]
        work = [unit | {"session": unit["session"].replace(chat, "CHAT"), "pid": "PID"}
                | {name: type(unit[name]).__name__ for name in ("elapsed_s", "idle_s")}
                for unit in work if chat in unit.get("session", "")]
        now = await other.call("session.resume", session_id=chat)
        await other.call("session.interrupt", session_id=chat, execution_generation=now["execution_generation"])
    while (end := await receipt())["status"] != "terminal":
        await asyncio.sleep(0.1)
    deltas, event = [], {}
    while case["watched"] and event.get("type") != "message.complete":
        event = await viewer.next_event()
        if event["type"] == "message.delta":
            deltas.append(event["payload"]["text"])
    result = end["result"]
    shown = (await other.call("session.resume", session_id=chat))["messages"]
    shown = [[row["role"], shorten(row["content"])] for row in shown if row.get("display_kind") != "hidden"]
    if case.get("asks_again"):
        accepted = await other.call("prompt.submit", session_id=chat, input_id="b", text="And now?")
        while (await receipt())["status"] != "terminal":
            await asyncio.sleep(0.1)
    if len(deltas) > 40:
        deltas = {"count": len(deltas), "characters": len("".join(deltas))}
    return {
        "work": work,
        "name": case["name"], "outcome": end["outcome"], "deltas": deltas,
        "final_response": shorten(re.sub(r"\d+\.\d+s elapsed", "SECONDS elapsed", result["final_response"])),
        "error": result.get("error"), "shown": shown,
        "messages": [[message["role"], shorten(message["content"])] for message in result["messages"]],
        "requests": [[[role, shorten(text)] for role, text in chat] for chat in script.asked[case["name"]]],
    }


def in_answers(cases):
    WORK.mkdir(parents=True, exist_ok=True)
    if ARGUMENTS:
        cases = [case for case in cases if ARGUMENTS[0] in case["name"]]
    script = Script(cases)

    async def ask_all(run):
        room = asyncio.Semaphore(AT_THE_SAME_TIME)

        async def ask(case):
            async with room:
                return await asyncio.wait_for(ask_for_an_answer(run, case, script), PATIENCE)

        return await asyncio.gather(*map(ask, cases))

    with tempfile.TemporaryDirectory(dir=WORK) as folder:
        run = Run(Path(folder), {"options": ["--sessions-only"], "port": script.server.server_port})
        try:
            run.wait_until_ready()
            return asyncio.run(ask_all(run))
        finally:
            end_all(folder)


def in_settings(cases):
    """Asks one question with each kind of settings."""
    WORK.mkdir(parents=True, exist_ok=True)

    async def ask(run, case, script):
        client, name = await Client.connect(run), case["name"]
        made = await client.call("session.create", request_id="1", source="cli", cwd="/")
        if "error" in made:
            return {"refused": made["error"]}
        accepted = await client.call("prompt.submit", session_id=made["session_id"], input_id="a", text=name)
        script.may_answer[name].set()
        while (now := await client.call("prompt.receipt", session_id=made["session_id"], include_result=True,
                                        admission_id=accepted["admission_id"]))["status"] != "terminal":
            await asyncio.sleep(0.1)
        return {"outcome": now["outcome"], "requests": len(script.asked[name])}

    def answer(case):
        script = Script([{"name": case["name"], "replies": [{"parts": ["Four."], "end": "complete"}] * 3}])
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            run = Run(Path(folder), {**case, "options": ["--idle-exit"], "port": script.server.server_port})
            try:
                run.wait_until_ready()
                if text := case.get("later"):
                    run.write_settings("config.yaml", text)
                return {"name": case["name"], **asyncio.run(asyncio.wait_for(ask(run, case, script), PATIENCE))}
            except NotReady as error:
                return {"name": case["name"], "exit_code": error.exit_code}
            finally:
                end_all(folder)

    return at_the_same_time(answer, cases)


def of_a_request(message):
    """The role and the text of a message, and what it says about tools."""
    of_tools = {name: message[name] for name in ("tool_calls", "tool_call_id") if name in message}
    text = message.get("content")
    return [message["role"], text if text is None else shorten(text), *([of_tools] if of_tools else [])]


class Outage:
    """A model server with problems. It gives the replies of a case, and the last one again and again."""

    def __init__(self, case):
        self.requests, self.chats, self.asked = [], [], threading.Event()
        replies = [reply for reply in case["replies"] for _ in range(reply.get("times", 1))]
        whole = case.get("whole", {"status": 500})
        whole = whole if isinstance(whole, list) else [whole]
        outage, last_chat = self, None

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_):
                pass

            def do_GET(self):
                self.send_error(404)

            def do_POST(self):
                nonlocal last_chat
                now = time.monotonic()
                request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                if request.get("stream"):
                    outage.requests.append((now, "request"))
                    reply = replies.pop(0) if len(replies) > 1 else replies[0]
                    last_chat = request["messages"]
                    outage.chats.append([of_a_request(message) for message in last_chat if message["role"] != "system"])
                elif last_chat and request.get("messages", [None])[0] == last_chat[0]:
                    outage.requests.append((now, "request for the whole answer"))
                    reply = whole.pop(0) if len(whole) > 1 else whole[0]
                else:  # Hermes looks for a title of the chat
                    return self.send_error(404)
                outage.asked.set()
                body, breaks = with_times(reply.get("body", "")).encode(), reply.get("breaks")
                self.close_connection = True
                self.send_response(reply.get("status", 200))
                self.send_header("Content-Type", reply.get("type", "text/event-stream"))
                if pause := reply.get("retry_after"):
                    self.send_header("Retry-After", pause)
                for name, value in reply.get("headers", {}).items():
                    self.send_header(name, with_times(value))
                self.send_header(*(("Transfer-Encoding", "chunked") if breaks else ("Connection", "close")))
                self.end_headers()
                # After its only part, the client waits for the next one.
                self.wfile.write(b"%x\r\n%s\r\n" % (len(body), body) if breaks else body)
                if reply.get("holds"):
                    time.sleep(PATIENCE)
                if breaks == "reset":
                    time.sleep(0.2)  # else the client does not get the part
                    self.connection.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
                    self.connection.close()

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler, bind_and_activate=False)
        self.server.server_bind()
        if "comes_back_after" not in case:
            self.listen()

    def listen(self):
        self.server.server_activate()
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


async def ask_in_an_outage(run, case, outage):
    client, other = await Client.connect(run), await Client.connect(run)
    chat = (await client.call("session.create", request_id="1", source="cli", cwd="/"))["session_id"]
    start, trace = time.monotonic(), []
    if after := case.get("comes_back_after"):
        asyncio.get_running_loop().call_later(after, outage.listen)

    async def stop():
        await asyncio.sleep(0.5)
        now = await other.call("session.resume", session_id=chat)
        await other.call("session.interrupt", session_id=chat, execution_generation=now["execution_generation"])

    async def stop_after_a_request():
        await asyncio.to_thread(outage.asked.wait, PATIENCE)
        await stop()

    async def ask(text, stop_at):
        accepted = await client.call("prompt.submit", session_id=chat, input_id=str(client.last_id), text=text)
        stopping = asyncio.create_task(stop_after_a_request()) if stop_at == "request" else None
        kind = None
        while kind != "message.complete":
            event = client.events.pop(0) if client.events else json.loads(await client.socket.recv())["params"]
            kind, payload = event["type"], event["payload"]
            if kind in ("message.delta", "status.update", "thinking.delta"):
                trace.append((time.monotonic(), f"{kind}: {payload['text']}"))
                if stop_at and stop_at in payload["text"]:
                    await stop()
                    stop_at = None
        if stopping:
            await stopping
        end = await other.call("prompt.receipt", session_id=chat, admission_id=accepted["admission_id"], include_result=True)
        limit_ends_at = end["result"].get("failure_resets_at")
        names = ("final_response", "error", "failure_reason", "failure_retryable", "partial", "api_calls", "turn_exit_reason")
        return {"outcome": end["outcome"], **{name: end["result"].get(name) for name in names},
                "limit_ends_in": limit_ends_at and f"{(limit_ends_at - time.time()) / 60:.0f} minutes", "shown": payload["text"],
                "messages": [[message["role"], message["content"]] for message in end["result"]["messages"]]}

    questions = ["".join(all_parts(question)) for question in case.get("questions", [])]
    turns = [await ask((questions or [case["name"]])[0], case.get("stop_at"))]
    for question in questions[1:] or ["And now?"] * case.get("asks_again", False):
        trace.append((time.monotonic(), "question"))
        turns.append(await ask(question, None))
    trace = sorted(trace + outage.requests, key=lambda step: step[0])
    times = [now for now, _ in trace]
    # The time since the step before, and the step.
    trace = [[round(now - before, 1), what] for now, before, (_, what) in zip(times, times[:1] + times, trace)]

    def without_chance(text):
        for pattern, name in ((r"thinking.delta: .* [a-z]+ing\.\.\.$", "thinking.delta: FACE"), (r"\b\d\d:\d\d\b", "TIME"),
                              (r"127\.0\.0\.1:\d+", "ADDRESS"), (r"request \d+ KB", "request SIZE")):
            text = re.sub(pattern, name, text)
        return text

    answer = {"name": case["name"], "turns": walk(turns, without_chance), "trace": walk(trace, without_chance)}
    return answer | ({"chats": outage.chats} if questions else {})


def with_times(text):
    """Puts a time in place of words such as `ISO+300`, which is in 300 seconds."""
    def time_of(found):
        form, seconds = found.groups()
        then = datetime.now(UTC) + timedelta(seconds=int(seconds))
        match form:
            case "EPOCH":
                return str(int(then.timestamp()))
            case "EPOCH_MS":
                return str(int(then.timestamp() * 1000))
            case "ISO":
                return then.strftime("%Y-%m-%dT%H:%M:%SZ")
            case "LOCAL":
                return then.astimezone().strftime("%Y-%m-%d %H:%M:%S")
            case "HTTP":
                return then.strftime("%a, %d %b %Y %H:%M:%S GMT")
            case "CLOCK":
                return then.strftime("%H:%M")
            case "CLOCK_12":
                return then.astimezone().strftime("%I:%M %p")
    return re.sub(r"\b(EPOCH|EPOCH_MS|ISO|LOCAL|HTTP|CLOCK|CLOCK_12)([+-]\d+)", time_of, text)


def walk(value, change):
    """Changes each text in a value."""
    if isinstance(value, dict):
        return {name: walk(part, change) for name, part in value.items()}
    if isinstance(value, list):
        return [walk(part, change) for part in value]
    return change(value) if isinstance(value, str) else value


def in_outages(cases):
    """Asks a question while the model server has problems, and writes down each request and each notice."""
    WORK.mkdir(parents=True, exist_ok=True)
    if ARGUMENTS:
        cases = [case for case in cases if ARGUMENTS[0] in case["name"]]
    starts = threading.Semaphore(AT_THE_SAME_TIME)

    def answer(case):
        outage = Outage(case)
        config = CONFIG + f"agent: {json.dumps(case.get('agent', {}))}\n"
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            with starts:
                run = Run(Path(folder), {**case, "config": config, "options": ["--idle-exit"], "port": outage.server.server_port})
                run.wait_until_ready()
            try:
                return asyncio.run(asyncio.wait_for(ask_in_an_outage(run, case, outage), 1000))
            except Exception as error:
                return {"name": case["name"], "problem": repr(error)}
            finally:
                end_all(folder)

    with ThreadPoolExecutor(16) as threads:
        return list(threads.map(answer, cases))


def in_limits(cases):
    """Reads the error that the library of Hermes makes of each answer of a model server."""
    sys.path.insert(0, HERMES)
    import httpx
    import openai

    from agent.agent_runtime_helpers import extract_api_error_context
    from agent.conversation_compression_image_shrink import parse_payload_limit_bytes
    from agent.credential_pool_timestamps import _parse_absolute_timestamp
    from agent.error_classifier import classify_api_error
    from agent.retry_utils import provider_retry_after_seconds

    def answer(case):
        headers = {name: with_times(value) for name, value in case.get("headers", {}).items()}
        body = with_times(case["body"])
        response = httpx.Response(case.get("status", 429), headers={"Content-Type": "application/json"} | headers,
                                  content=body.encode(), request=httpx.Request("POST", "http://127.0.0.1/v1"))
        error = client._make_status_error_from_response(response)
        kind = classify_api_error(error, provider="custom", model="small")

        def seconds_until(then):
            return then and round(then - time.time(), 3)

        return {"name": case["name"], "reason": kind.reason.value, "largest_request": parse_payload_limit_bytes(str(error)),
                "pause": provider_retry_after_seconds(error),
                "ends_in": seconds_until(_parse_absolute_timestamp(extract_api_error_context(error).get("reset_at"))),
                "usage_ends_in": seconds_until(kind.error_context.get("reset_at"))}

    with tempfile.TemporaryDirectory() as folder, openai.OpenAI(api_key="secret", base_url="http://127.0.0.1/v1") as client:
        os.environ["HERMES_HOME"] = folder
        return [answer(case) for case in cases]


def events_of(text):
    """The level, the name and the first words of each line, without the names and numbers of this run. A warning from before
    the log is open has only its words."""
    line = re.compile(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d,\d{3} ([A-Z]+)( \[[^]]+\])? ([^ :]+): (.*)")
    found = [line.fullmatch(one) for one in text.splitlines()]
    found = [(level, " [chat]" if chat else "", name, re.split(r"\b[0-9a-f]{32}\b|[=:#(0-9/~]", words)[0].strip())
             for level, chat, name, words in (match.groups() for match in found if match)]
    bare = (
        "python-dotenv could not parse statement starting at line",
        "Config ref '${env:",
        "Config ref '${vault:",
        "config.yaml: unsupported model.",
    )
    # A warning about the end is one about the worker threads of Python, which ferrmes does not have.
    found = [one for one in found if (one[0], one[3]) != ("WARNING", "Shutdown phase")]
    return sorted({f"{level}{chat} {name}: {words}" for level, chat, name, words in found if (name, words) in EVENTS}
                  | {prefix for one in text.splitlines() for prefix in bare if one.startswith(prefix)})


def lines_of_the_stop(text):
    """What the gateway and its turns write from the begin of the stop on, in this order and without the times and names of
    this run. The answer of a stopped turn says how long it waited, so its length is a time too."""
    line = re.compile(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d,\d{3} ([A-Z]+ (?:gateway\.run|run_agent): .*)")
    found = [match[1] for match in map(line.fullmatch, text.splitlines()) if match]
    found = found[next(place for place, one in enumerate(found) if ": Stopping gateway" in one):]
    found = [re.sub(r"\d+\.\d+s|(?<= response=)\d+", "TIME", one) for one in found]
    return [re.sub("local-[0-9a-f]+", "CHAT", one) for one in found]


def lines_about_sizes(text, port):
    """The warnings about the size of the model. The other lines are about asking the server, which ferrmes does not do."""
    line = re.compile(r"[-\d]+ [:,\d]+ (WARNING(?: \[[^]]+\])? agent\.(?:context_pin|model_metadata): .*)")
    found = [match[1] for match in map(line.fullmatch, text.splitlines()) if match]
    return [one.replace(f":{port}", ":PORT") for one in found]


async def ask_for_the_log(run, case, outage):
    client = await Client.connect(run)
    made = await client.call("session.create", request_id="1", source=case.get("source", "cli"), cwd="/")
    if "error" in made:  # with these settings
        return await client.socket.close()
    chat = made["session_id"]
    if frame := case.get("sends"):
        await client.socket.send(frame)
        while "error" not in await client.next():
            pass
    if statements := case.get("sql"):
        with contextlib.closing(sqlite3.connect(run.home / "state.db", timeout=20)) as db:
            db.executescript(statements)
    accepted = await client.call("prompt.submit", session_id=chat, input_id="a", text="Hello?")
    if case.get("still_runs"):
        await asyncio.to_thread(outage.asked.wait, PATIENCE)
        return await client.socket.close()
    if case.get("goes_away"):
        await asyncio.to_thread(outage.asked.wait, PATIENCE)
        await client.socket.close()
        client = await Client.connect(run)
    while (await client.call("prompt.receipt", session_id=chat, admission_id=accepted["admission_id"]))["status"] != "terminal":
        await asyncio.sleep(0.1)
    await client.socket.close()


def in_logs(cases):
    """Asks a question and stops the gateway. Returns the events in each log file and on stderr."""
    WORK.mkdir(parents=True, exist_ok=True)

    def answer(case):
        outage = Outage(case)
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            more = case.get("config", "")
            config = more if more.startswith("model:") else CONFIG + more
            run = Run(Path(folder), {**case, "config": config, "port": outage.server.server_port})
            try:
                run.wait_until_ready()
                asyncio.run(asyncio.wait_for(ask_for_the_log(run, case, outage), PATIENCE))
                if case.get("starts_a_second"):
                    # The first one does not answer.
                    run.process.send_signal(signal.SIGSTOP)
                    run.start([], {}, subprocess.DEVNULL).wait(PATIENCE)
                    run.process.send_signal(signal.SIGCONT)
                time.sleep(1)  # the last lines of the turn
                for step in case.get("do", []):
                    run.do(step)
                run.process.send_signal(signal.SIGTERM)
                run.process.wait(PATIENCE)
            finally:
                end_all(folder)
            logs = run.home / "logs"
            files = sorted(path.name for path in logs.iterdir() if path.name.split(".")[0] in ("agent", "errors", "gateway"))
            found = {"name": case["name"], "files": {name: f"{(logs / name).stat().st_mode & 0o777:o}" for name in files},
                     "folder": f"{logs.stat().st_mode & 0o777:o}"}
            if case.get("only_files"):  # which lines are left depends on the size of all others
                return found
            texts = {name: (logs / name).read_text() for name in files} | {"stderr": run.errors.read_text()}
            if case.get("stop"):
                found["stop"] = lines_of_the_stop(texts["agent.log"])
            if case.get("sizes"):
                found["sizes"] = lines_about_sizes(texts["agent.log"], outage.server.server_port)
            return found | {"events": {name: events_of(text) for name, text in texts.items()}}

    return at_the_same_time(answer, cases)


def lines_of_plugins(text, loggers, counts=False):
    """The lines of these loggers without their time, and the lines that say how far the start of the gateway is."""
    line = re.compile(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d,\d{3} ([A-Z][A-Za-z0-9 ]*? ([^ :]+): .*)")
    found, is_known, is_stderr = [], True, counts
    for one in text.splitlines():
        if one.endswith(" WARNING gateway.run: No messaging platforms enabled."):
            # It never has more lines. An error that Python prints below it is one of its own.
            counts = is_stderr
            continue
        if match := line.fullmatch(one):
            start = next((start for start in START_LINES if match[1].startswith(start)), None)
            if match[1].endswith("hook(s) loaded"):
                start = match[1]
            counts, is_known, one = match[2] in loggers or start is not None, True, start or match[1]
        if one.startswith("[plugins] "):
            counts = is_known = True  # HERMES_PLUGINS_DEBUG=1 writes it. The lines of an error can come after it.
        if one.startswith("Last-known-good backup "):
            # Before it has a log, Hermes prints this each time when a part of it reads the settings.
            counts = False
        if "Config issues detected in config.yaml" in one:
            counts = is_stderr  # the text above it was such a warning
        if one.startswith("Thread 0x"):
            # The other threads are not the same in ferrmes. An empty line is above each one.
            is_known = False
            if found and not found[-1]:
                found.pop()
            continue
        # In a traceback, only the places in the home are the same in ferrmes.
        if one.startswith('  File "'):
            is_known = one.startswith('  File "HOME')
        # A line without a time belongs to the line before it.
        if counts and (is_known or not one.startswith("  ")):
            found.append(re.sub(r"(fd=|^\((?=\d+ more threads))\d+", r"\1N", one))
    return found


def of_the_watchdog(home):
    """What the watchdog of the loop left in the home: the parts that are the same in each run."""
    text = (home / "logs" / "gateway-shutdown-watchdog.log").read_text().replace(str(home), "HOME")
    header, *lines = text.splitlines()
    header = json.loads(header)
    snapshot = header.pop("snapshot")
    ledger = json.loads((home / "state" / "gateway.lifecycle.json").read_text())
    return {
        "header": {name: header[name] for name in ("event", "delay_s", "monitored_loop_thread_name")},
        "names": sorted(header), "snapshot": sorted(snapshot),
        "strikes": [snapshot["strikes"], snapshot["probe_interval_s"]],
        "lines": [line for line in lines if line.startswith(("---", '  File "HOME'))],
        "ledger": {name: ledger[name] for name in ("phase", "exit_code", "exit_reason")},
        "knows_the_memory": ("host_memory_pressure" in ledger
                             and ledger["host_memory_pressure"] == snapshot["host_memory_pressure"]),
        "restart_requested": json.loads((home / "gateway_state.json").read_text())["restart_requested"],
    }


async def open_a_chat(run):
    client = await Client.connect(run)
    assert "session_id" in await client.call("session.create", request_id="a chat", source="cli", cwd="/")
    await client.socket.close()


def copies_of_the_settings(home, case):
    """The copies of a good `config.yaml`, with their last line, and their rights without those of the group, which come from
    the umask of the person who runs this. A new copy has the time in its name."""
    old = [Path(name).name for name in case["files"]]
    found = [*home.glob("config.yaml.*"), *home.glob("backups/config/*")]
    rights = lambda path: oct(path.stat().st_mode & 0o707) if case["copies"] == "with rights" else ""
    files = [[str(path.relative_to(home)) if path.name in old else "a new copy", rights(path),
              path.read_text().splitlines()[-1]] for path in found if ".corrupt." not in path.name]
    # How often each one comes depends on the age of the file, see `warnings_by_moment`.
    warnings = re.findall(r"WARNING hermes_cli\.config_backups: (.* is unreadable):", (home / "logs" / "agent.log").read_text())
    return {"files": sorted(files), "warnings": sorted({line.replace(str(home), "HOME") for line in warnings})}


DAMAGED_COPY = "WARNING hermes_cli.config_backups: Last-known-good backup"


def warnings_by_moment(home):
    """How many warnings about a damaged copy the log has before each of these lines, and after the last one that is there.
    Almost each part of Hermes reads `config.yaml` for itself, and each of these reads warns."""
    moments = [*START_LINES[:3], "INFO gateway.run: Stopping gateway"]
    counts = [0]
    for line in (home / "logs" / "agent.log").read_text().splitlines():
        if len(counts) <= len(moments) and moments[len(counts) - 1] in line:
            counts.append(0)
        elif DAMAGED_COPY in line:
            counts[-1] += 1
    return counts


def in_plugins(cases):
    """Starts a gateway with plugins, waits for the files that they write, asks it on its control socket, and stops it."""
    WORK.mkdir(parents=True, exist_ok=True)

    def answer(case):
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            empty = Path(folder) / "no-plugins"
            empty.mkdir()
            # The plugins that come with Hermes need parts that ferrmes does not have yet.
            run = Run(Path(folder), {**case, "env": {"HERMES_BUNDLED_PLUGINS": str(empty), **case.get("env", {})}})
            read_text = lambda path: run.without_names(path.read_text()) if path.exists() else ""
            answers = []
            begin = time.monotonic()
            try:
                if signals := case.get("signals"):
                    # The plugin loads, and the command waits for it when the banner is there for some time.
                    while not (run.home / "loading").exists() or "Press Ctrl+C" not in run.output.read_text():
                        if time.monotonic() - begin > PATIENCE:
                            raise NotReady(run.process.poll(), run.errors.read_text())
                        time.sleep(0.1)
                    time.sleep(4)
                    for name in signals:
                        run.process.send_signal(getattr(signal, name))
                        time.sleep(0.5)
                    (run.home / "go").touch()
                elif not case.get("ends"):
                    run.wait_until_ready()
                    while not all((run.home / name).exists() for name in case.get("waits_for", [])):
                        if time.monotonic() - begin > PATIENCE:
                            raise NotReady(run.process.poll(), run.errors.read_text())
                        time.sleep(0.1)
                    if asks := case.get("asks"):
                        # The gateway answers before it writes all lines of its start.
                        while "Press Ctrl+C to stop" not in read_text(run.home / "logs" / "gateway.log"):
                            time.sleep(0.1)
                    for ask in asks or []:
                        for name in ask.get("remove", []):
                            path = run.home / name
                            shutil.rmtree(path) if path.is_dir() else path.unlink()
                        for name, text in ask.get("files", {}).items():
                            (run.home / name).parent.mkdir(parents=True, exist_ok=True)
                            (run.home / name).write_text(text)
                        run.wait_until_settled()
                        if ask.get("opens_a_chat"):
                            asyncio.run(open_a_chat(run))
                            continue
                        request = json.loads(json.dumps(ask["request"]).replace("HOME", str(run.home)))
                        reply = run.without_names(json.dumps(run.request(request)))
                        # The JSON library of Rust cannot read half of a surrogate pair.
                        answers.append(json.loads(reply.replace("\\ud83d", HALF_OF_A_PAIR)))
                    if "warnings" in case:
                        time.sleep(4)  # the first reads after the start, and those of the last request
                    if not case.get("ends_after_it"):
                        run.process.send_signal(signal.SIGTERM)
                exit_code = run.process.wait(PATIENCE)
            finally:
                end_all(folder)
            for name in case.get("read_only", []):
                if (run.home / name).exists():
                    (run.home / name).chmod(0o755)
            loggers = {"hermes_cli.plugins", "hermes_cli.plugin_capabilities", "gateway.run_plugin_rewire", *case.get("loggers", [])}
            logs = {name: lines_of_plugins(read_text(run.home / "logs" / name), loggers)
                    for name in ("agent.log", "errors.log", "gateway.log")}
            said = {"stderr": lines_of_plugins(read_text(run.errors), loggers, True),
                    "stdout": [line for line in read_text(run.output).splitlines() if line and line[0] not in "┌│├└"]}
            ran = run.home / "ran.json"
            found = {"name": case["name"], "exit_code": exit_code, "logs": logs, "said": said,
                     "ran": json.loads(ran.read_text()) if ran.exists() else None,
                     "left": [name for name in case.get("looks_for", []) if (run.home / name).exists()]}
            if "reads" in case:
                found["files"] = {name: [f"{path.stat().st_mode & 0o777:o}", path.read_text()]
                                  for name in case["reads"] if (path := run.home / name).is_file()}
            if "asks" in case:
                found["answers"] = answers
            if "state" in case:
                last = json.loads((run.home / "gateway_state.json").read_text())
                found["state"] = {name: last[name] for name in ("gateway_state", "exit_reason")}
                found["state"]["has_pid_file"] = (run.home / "gateway.pid").exists()
            if "watchdog" in case:
                found["watchdog"] = of_the_watchdog(run.home)
            if "copies" in case:
                found["copies"] = copies_of_the_settings(run.home, case)
            if "warnings" in case:
                found["warnings"] = warnings_by_moment(run.home)
            return found

    return at_the_same_time(answer, cases)


class Words:
    """Answers each question with one word every 0.1 s."""

    def __init__(self, count):
        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def do_GET(self):
                self.send_error(404)

            def do_POST(self):
                if not json.loads(self.rfile.read(int(self.headers["Content-Length"]))).get("stream"):
                    return self.send_error(404)  # Hermes looks for a title of the chat
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                for number in range(count):
                    self.wfile.write(f'data: {json.dumps({"choices": [{"delta": {"content": f"word{number} "}}]})}\n\n'.encode())
                    time.sleep(0.1)
                self.wfile.write(b'data: {"choices": [{"delta": {}, "finish_reason": "stop"}]}\n\ndata: [DONE]\n\n')

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


async def read_the_words(run, case):
    """Reads an answer to its end, or until the gateway closes the connection. After some words, the plugin gets its sign."""
    from websockets.exceptions import ConnectionClosed
    client = await Client.connect(run)
    chat = (await client.call("session.create", request_id="1", source="cli", cwd="/"))["session_id"]
    await client.call("prompt.submit", session_id=chat, input_id="a", text="Count")
    text, event = "", {}
    try:
        while event.get("type") != "message.complete":
            event = await client.next_event()
            text += event["payload"]["text"] if event.get("type") == "message.delta" else ""
            if len(text.split()) >= case["holds_after"]:
                (run.home / "go").touch()
    except ConnectionClosed as end:
        return {"words": len(text.split()), "close_code": end.code}
    await client.socket.close()
    return {"words": len(text.split()), "close_code": None}


async def ask_while_it_computes(run, case):
    client = await Client.connect(run)
    (run.home / "go").touch()
    begin = time.monotonic()
    pings = [(await client.call("gateway.ping"))["ok"] for _ in range(case["pings"])]
    origin = run.control("identify")["result"]["api_origin"]
    web = subprocess.run(["curl", "-s", "-o", "/dev/null", "-w", "%{http_code}", f"{origin}/unknown"], capture_output=True)
    print(f"{case['name']}: {time.monotonic() - begin:.1f} s", file=sys.stderr)
    return {"pings": pings.count(True), "http_code": int(web.stdout)}


def in_holds(cases):
    """Uses a gateway while a plugin computes or keeps the interpreter lock, or while a client is in the middle of its first
    request, and stops it."""
    WORK.mkdir(parents=True, exist_ok=True)

    def answer(case):
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            empty = Path(folder) / "no-plugins"
            empty.mkdir()
            words = Words(case.get("words", 0))
            run = Run(Path(folder), {**case, "port": words.server.server_port, "env": {"HERMES_BUNDLED_PLUGINS": str(empty)}})
            found, half = {"name": case["name"]}, None
            try:
                identity = run.wait_until_ready()
                while "Press Ctrl+C to stop" not in (run.home / "logs" / "gateway.log").read_text():
                    time.sleep(0.1)
                if "words" in case:
                    found |= asyncio.run(read_the_words(run, case))
                if "pings" in case:
                    found |= asyncio.run(ask_while_it_computes(run, case))
                if text := case.get("half_of_a_request"):
                    half = socket.create_connection(("127.0.0.1", int(identity["api_origin"].rsplit(":", 1)[1])))
                    half.sendall(text.encode())
                    time.sleep(1)
                begin = time.monotonic()
                run.process.send_signal(getattr(signal, f"SIG{case['signal']}"))
                if half:
                    half.settimeout(PATIENCE)
                    found["gets"] = half.recv(1000).decode()
                    print(f"{case['name']}: closed after {time.monotonic() - begin:.1f} s", file=sys.stderr)
                found["exit_code"] = run.process.wait(PATIENCE)
                print(f"{case['name']}: ended after {time.monotonic() - begin:.1f} s", file=sys.stderr)
            finally:
                end_all(folder)
            return found

    return at_the_same_time(answer, cases)


def in_minutes(cases):
    """Counts the warnings about a damaged copy that a gateway without work writes after its start, until each of these
    seconds. With `edits`, it gets a new `config.yaml` after the count of that second."""
    WORK.mkdir(parents=True, exist_ok=True)

    def answer(case):
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            empty = Path(folder) / "no-plugins"
            empty.mkdir()
            run = Run(Path(folder), {**case, "env": {"HERMES_BUNDLED_PLUGINS": str(empty)}})
            log = run.home / "logs" / "agent.log"
            try:
                run.wait_until_ready()
                while START_LINES[2] not in log.read_text():
                    time.sleep(0.1)
                begin, counts = time.monotonic(), []
                for second in case["seconds"]:
                    time.sleep(max(0, begin + second - time.monotonic()))
                    counts.append(log.read_text().split(START_LINES[2])[1].count(DAMAGED_COPY))
                    if text := case.get("edits", {}).get(str(second)):
                        (run.home / "config.yaml").write_text(text)
            finally:
                end_all(folder)
            return {"name": case["name"], "warnings": counts}

    return at_the_same_time(answer, cases)


def in_looks(cases):
    """Reads `config.yaml` in the three ways of a gateway: for its plugins, for the skills, and for the rest. Counts the
    warnings of each about a damaged copy. The age of the file is that of the case."""
    sys.path.insert(0, HERMES)
    import logging

    from hermes_cli import config, config_backups
    from hermes_cli.config_effective import load_user_config_effective, load_user_config_raw_last_good
    from utils import files

    warnings = []
    counter = logging.Handler()
    counter.emit = warnings.append
    config_backups.logger.addHandler(counter)

    def count(read):
        warnings.clear()
        return read(), len(warnings)

    os.environ["HERMES_MANAGED_DIR"] = os.devnull
    clock, seconds = SimpleNamespace(), iter(range(100, 1000))
    files.time = clock
    # Each copy gets a later name than the one before, also in the same second.
    config_backups.time = SimpleNamespace(strftime=lambda _: f"20260101-000{next(seconds)}")

    def answer(case):
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder)
            os.environ["HERMES_HOME"] = folder
            path, copies = home / "config.yaml", home / "backups" / "config"
            copies.mkdir(parents=True)
            for number, text in enumerate(case["copies"]):
                (copies / f"config.yaml.good.20260101-00000{number}").write_text(text)
            looks = []
            for number, look in enumerate(case["looks"]):
                if "text" in look:
                    path.unlink(missing_ok=True)
                    if look["text"] is not None:
                        path.write_text(look["text"])
                        # Two writes in the same moment can leave the same times.
                        os.utime(path, (number, number))
                last = path.stat().st_ctime_ns if path.exists() else 0
                clock.time_ns = lambda last=last, look=look: last + look["age"] * 10**9
                settings, of_plugins = count(config.load_config)
                _, of_others = count(load_user_config_effective)
                _, of_skills = count(load_user_config_raw_last_good)
                newest = max((copy for copy in copies.iterdir() if ".good." in copy.name), default=None)
                looks.append({"enabled": (settings.get("plugins") or {}).get("enabled"),
                              "newest_copy": newest and newest.read_text(),
                              "warnings": {"plugins": of_plugins, "others": of_others, "skills": of_skills}})
            return {"name": case["name"], "looks": looks}

    return [answer(case) for case in cases]


def in_rotations(cases):
    """Writes to a log file with the code of Hermes, and returns all files and their rights."""
    sys.path.insert(0, HERMES)
    import logging

    from hermes_logging import _ManagedRotatingFileHandler

    def answer(case):
        with tempfile.TemporaryDirectory() as folder:
            os.environ["HERMES_HOME"], os.environ["HERMES_MANAGED"] = folder, case.get("managed", "")
            folder = Path(folder) / "logs"
            folder.mkdir()
            path = folder / "a.log"
            handler = _ManagedRotatingFileHandler(str(path), maxBytes=case["size"], backupCount=case["backups"])
            for step in case["do"]:
                match step:
                    case str():
                        handler.handle(logging.makeLogRecord({"msg": step}))
                    case {"rename": name}:
                        path.rename(folder / name)
                    case {"remove": name}:
                        (folder / name).unlink()
                    case {"write": text}:
                        path.write_text(text)
                    case {"mode": mode}:
                        path.chmod(int(mode, 8))
            handler.close()
            files = {found.name: [found.read_text(), f"{found.stat().st_mode & 0o777:o}"] for found in sorted(folder.iterdir())}
            return {"name": case["name"], "files": files}

    os.umask(0o022)
    return [answer(case) for case in cases]


def in_notes(notes):
    """Lets this process read each note as if it were the gateway."""
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder).resolve() / "home"
        home.mkdir()
        os.environ["HERMES_HOME"] = str(home)
        sys.path.insert(0, HERMES)
        from gateway import status

        def ask(text, question):
            now = datetime.now(UTC)
            for name, value in {
                "PID": os.getpid(), "START": start_time(os.getpid()), "HOME": home, "NOW": now.isoformat(),
                "BEFORE": (now - timedelta(seconds=61)).isoformat(), "SOON": (now + timedelta(hours=1)).isoformat(),
                "NO_ZONE": now.replace(tzinfo=None).isoformat(),
            }.items():
                text = text.replace(name, str(value))
            path = home / NOTES[0]
            path.write_text(text)
            try:
                found = question()
            except TypeError:  # the gateway catches it, and then no stop was planned
                found = False
            left = path.exists()
            path.unlink(missing_ok=True)
            return [found, left]

        return [{"note": note, "seen": ask(note, status.planned_stop_marker_targets_self),
                 "taken": ask(note, status.consume_planned_stop_marker_for_self)} for note in notes]


def in_records(cases):
    """Asks if each record of the gateway of a user names one that runs."""
    with tempfile.TemporaryDirectory() as folder:
        os.environ |= {"HERMES_HOME": folder, "HERMES_GATEWAY_LOCK_DIR": f"{folder}/locks"}
        sys.path.insert(0, HERMES)
        from gateway import host_rendezvous as host
        host.ensure_host_state_dir()
        path, lock = host.record_path("gateway"), host.lock_path("gateway")
        start = start_time(os.getpid())
        names = {
            "PID": os.getpid(), "NOBODY": 2**22 + 1, "START+150": start + 150, "START+250": start + 250, "START": start,
            "CREATED+5": host.process_create_time() + 5, "CREATED": host.process_create_time(),
            "BOOT": host._current_boot_epoch(),
        }

        def ask(case):
            text = case["record"]
            for name, value in names.items():
                text = text.replace(name, str(value))
            path.write_text(text)
            lock.unlink(missing_ok=True)
            with contextlib.ExitStack() as stack:
                if case["is_locked"]:
                    fcntl.flock(stack.enter_context(lock.open("w")), fcntl.LOCK_EX)
                record = host.read_record("gateway")
                return {"record": case["record"], "is_locked": case["is_locked"],
                        "is_alive": record is not None and host.record_names_live_owner(record)}

        return [ask({"record": record, "is_locked": is_locked}) for record in cases for is_locked in (True, False)]


# What a row or a message has from parts that ferrmes does not have yet: titles, signs of life, the system prompt, the
# names of the tools, the settings of the model server, the size of the context for each model, and the print of a row
# that one Hermes program checks.
OF_OTHER_PARTS = {
    "_db_row_snapshot", "context_max", "display_identity", "git_metadata_generation", "last_activity_at",
    "last_activity_description", "last_activity_provenance", "prompt_cache_clock", "system_prompt_hash", "title",
    "title_source", "tool_names",
}


def settled(value, times, names):
    """Replaces what is different in each run. The names of chats and messages keep their order of appearance."""
    if isinstance(value, dict):
        # The saved answers leave out that a message has no thoughts. `agent/answers.json` has it.
        return {name: settled(value[name], times, names) for name in sorted(value)
                if name not in OF_OTHER_PARTS and not (name == "reasoning" and value[name] is None)}
    if isinstance(value, list):
        return [settled(item, times, names) for item in value]
    if isinstance(value, float) and times[0] <= value <= time.time() + 1:
        return "now"
    if isinstance(value, str):
        for text, name in names["texts"]:
            value = value.replace(text, name)
        value = re.sub(r"uid:\d+", "uid:N", re.sub(r"\d+\.\ds elapsed", "SECONDS elapsed", value))
        for kind, pattern in (("CHAT", r"local-[0-9a-f]{64}"), ("PART", r"\d{8}_\d{6}_[0-9a-f]{8}"),
                              ("OWNER", r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}"), ("ID", r"\b[0-9a-f]{32}\b")):
            known = names.setdefault(kind, {})
            value = re.sub(pattern, lambda found: known.setdefault(found[0], f"{kind}{len(known) + 1}"), value)
    return value


def saved_rows(path):
    """The chats and the messages as they are in the file. A value that is NULL is left out."""
    with contextlib.closing(sqlite3.connect(path, timeout=20)) as db:
        db.row_factory, db.text_factory = sqlite3.Row, lambda text: text.decode("utf-8", "replace")
        found = {}
        for table in ("sessions", "messages"):
            rows = db.execute(f"SELECT * FROM {table} ORDER BY {'started_at, ' if table == 'sessions' else ''}rowid")
            found[table] = [{name: {"bytes": list(row[name])} if isinstance(row[name], bytes) else row[name]
                             for name in row.keys() if row[name] is not None} for row in rows]
        for row in found["sessions"]:
            # The other settings of the model are from another part.
            config = {name: value for name, value in json.loads(row.pop("model_config", "{}")).items() if name == "_reset_from"}
            row |= {"model_config": config} if config else {}
        resets = [dict(row) for row in db.execute("SELECT * FROM conversation_generations")]
        return found | ({"conversation_generations": resets} if resets else {})


async def play_a_chat(run, case, outage):
    client = await Client.connect(run)
    chat, asked, found = None, [], []
    generations = ("session_id", "message_count", "running", "revision", "execution_generation", "messages")

    def of_chat(answer):
        if "error" in answer:
            return answer["error"]
        info = {name: answer["info"].get(name) for name in ("source", "model", "provider", "cwd", "started_at", "usage")}
        return {name: answer[name] for name in generations} | {"info": info | {"usage": without_times(info["usage"])}}

    def without_times(usage):  # they are different in each run
        return {name: value for name, value in usage.items() if name not in ("avg_latency_s", "avg_tps")}

    async def start_again():
        nonlocal client
        await asyncio.to_thread(run.process.wait, PATIENCE)
        with run.output.open("a") as output, run.errors.open("a") as errors:
            run.process = run.start(["--sessions-only"], {}, output, errors)
        await asyncio.to_thread(run.wait_until_ready)
        client = await Client.connect(run)

    async def last_event():
        while (event := await client.next_event())["type"] != "message.complete":
            pass
        names = ("text", "outcome", "status", "usage", "failure_reason", "error_surface", "warning", "unsaved", "persisted_turn")
        event = {name: event["payload"][name] for name in names if event["payload"].get(name) is not None}
        return {"event": event | {"usage": without_times(event["usage"])} if "usage" in event else event}

    async def end_of(accepted):
        end = await last_event()
        receipt = await client.call("prompt.receipt", session_id=chat, admission_id=accepted["admission_id"], include_result=True)
        names = ("final_response", "completed", "failed", "interrupted", "error", "failure_reason", "history_offset",
                 "persisted_turn", "messages", "session_id", "_messages_are_turn_suffix")
        result = {name: receipt["result"].get(name) for name in names}
        result |= {name: receipt["result"][name] for name in ("storage_warning", "_turn_user_row") if name in receipt["result"]}
        return end | {name: receipt[name] for name in ("outcome", "execution_generation")} | {"result": result}

    async def submit(step, text):
        more = {name: step[name] for name in ("api_text", "finite") if name in step}
        text = json.loads(f'"{text}"') if step.get("escaped") else text
        asked.append(await client.call("prompt.submit", session_id=chat, input_id=str(len(asked) + 1), text=text, **more))
        return asked[-1]

    async def begin(step, text):
        requests = len(outage.chats) + step.get("requests", 1)
        client.events.clear()
        accepted = await submit(step, text)
        while len(outage.chats) < requests:
            await asyncio.sleep(0.05)
        while step.get("sees_text") and (await client.next_event())["type"] != "message.delta":
            pass
        while step.get("after_log", "") not in (run.home / "logs/agent.log").read_text():
            await asyncio.sleep(0.05)
        await asyncio.sleep(0.5)
        return accepted

    for step in case["do"]:
        kind, value = next(iter(step.items()))
        if kind == "create":
            answer = await client.call("session.create", **{"request_id": "1", "source": "cli"} | value)
            chat = answer.get("session_id", chat)
            found.append(of_chat(answer))
        elif kind == "resume":
            name = {"short": chat and chat[:22], "shorter": chat and chat[:21]}.get(value, value or chat)
            answer = await client.call("session.resume", session_id=name)
            chat = answer.get("session_id", chat)
            found.append(of_chat(answer))
        elif kind == "ask":
            accepted = await submit(step, value)
            found.append(await end_of(accepted) if "error" not in accepted else {"error": accepted["error"]})
        elif kind == "ask_both":
            for accepted in [await submit(step, text) for text in value]:
                found.append(await end_of(accepted))
        elif kind == "ask_beside":  # while the turn of another chat waits for the model
            requests = len(outage.chats) + 1
            other = await client.call("session.create", request_id="other", source="cli", cwd="/")
            await client.call("prompt.submit", session_id=other["session_id"], input_id="1", text=step["other"])
            while len(outage.chats) < requests:
                await asyncio.sleep(0.05)
            leases = run.home / "runtime" / "active_sessions.json"
            entries = json.loads(leases.read_text())["entries"]
            for entry in entries:
                entry["pid"] = entry["pid"] == run.process.pid
            found.append({"leases": entries, "mode": f"{leases.stat().st_mode & 0o777:o}"})
            found.append(await end_of(await submit(step, value)))
        elif kind == "stop":
            accepted = await begin(step, value)
            now = await client.call("session.resume", session_id=chat)
            found.append(of_chat(now))
            await client.call("session.interrupt", session_id=chat, execution_generation=now["execution_generation"])
            found.append(await end_of(accepted))
        elif kind == "end_in":
            await begin(step, value)
            run.process.send_signal(getattr(signal, step.get("signal", "SIGTERM")))
            found.append(await last_event())
            await start_again()
        elif kind == "reset":  # Hermes does this a moment after the end of the turn
            while (await client.call("session.resume", session_id=chat))["message_count"]:
                await asyncio.sleep(0.2)
        elif kind == "restart":
            run.process.send_signal(signal.SIGTERM)
            await start_again()
        elif kind == "settings":
            run.write_settings("config.yaml", CONFIG.replace(*value))
        elif kind == "profile":  # the profile that a command without `-p` uses
            run.write_settings("active_profile", value)
        elif kind == "sql":
            def change(statements=value.replace("CHAT", chat or ""), after=step.get("after_log")):
                while after and after not in (run.home / "logs/agent.log").read_text():
                    time.sleep(0.05)
                with contextlib.closing(sqlite3.connect(run.home / "state.db", timeout=20)) as db:
                    db.executescript(statements)
            if "in_seconds" in step or "after_log" in step:
                threading.Timer(step.get("in_seconds", 0), change).start()
            else:
                change()
        elif kind == "receipt":  # the warning that the receipt of an older question has now
            old = asked[value - 1]["admission_id"]
            receipt = await client.call("prompt.receipt", session_id=chat, admission_id=old, include_result=True)
            found.append(receipt["result"].get("storage_warning"))
        elif kind == "log":  # the first line with this text, without its time
            for _ in range(20):  # the log can come a moment after the answer
                lines = (run.home / "logs/agent.log").read_text().splitlines()
                if line := next((line[24:] for line in lines if value in line), None):
                    break
                await asyncio.sleep(0.2)
            found.append(line)
    return found


def in_chats(cases):
    """Plays whole chats, also over a restart, and returns what a client sees, the rows, and what the model gets."""
    WORK.mkdir(parents=True, exist_ok=True)

    def answer(case):
        outage = Outage(case)
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            config = CONFIG + f"agent: {json.dumps(case.get('agent', {}))}\n" + case.get("settings", "")
            started = time.time() - 1
            run = Run(Path(folder), {"config": config, "options": ["--sessions-only"], "port": outage.server.server_port})
            try:
                run.wait_until_ready()
                steps = asyncio.run(asyncio.wait_for(play_a_chat(run, case, outage), 300))
                run.process.send_signal(signal.SIGTERM)
                run.process.wait(PATIENCE)
                rows = saved_rows(run.home / "state.db")
            finally:
                end_all(folder)
            texts = [(str(run.home), "HERMES_HOME"), (str(run.user), "USER_HOME"), (f"127.0.0.1:{outage.server.server_port}", "ADDRESS")]
            found = {"steps": steps, "rows": rows, "requests": outage.chats}
            return {"name": case["name"]} | settled(found, (started,), {"texts": texts})

    return at_the_same_time(answer, cases)


# Hermes copies settings into the environment when it starts, so each value needs a program of its own.
READ_NUMBERS = """
import json, sys
sys.path.insert(0, sys.argv[1])
import hermes_logging
try:
    hermes_logging.setup_logging()
    log_size = next(log.maxBytes for log in hermes_logging._queued_file_handlers if log.baseFilename.endswith("/agent.log"))
except Exception as error:
    log_size = type(error).__name__
from agent.turn_recovery_autorecover import offline_wait_seconds
from gateway.config import load_gateway_config
from gateway.run import GatewayRunner, _float_env
from gateway.run_idle_exit import idle_exit_seconds
gateway = load_gateway_config()
print(json.dumps({
    "loop_watchdog": gateway.loop_watchdog, "loop_interval": gateway.loop_watchdog_probe_interval_s,
    "loop_timeout": gateway.loop_watchdog_probe_timeout_s, "loop_strikes": gateway.loop_watchdog_max_strikes,
    "idle_exit": idle_exit_seconds(None), "drain": GatewayRunner._load_restart_drain_timeout(),
    "restart_warning": GatewayRunner._load_restart_after_turn_timeout(), "silence": _float_env("HERMES_AGENT_TIMEOUT", 1800),
    "network_wait": offline_wait_seconds(), "log_size": log_size,
}))
"""


def in_numbers(cases):
    """Reads each value in the place of a time, of the size of the log, and of the settings for the watchdog of the loop. The
    times are in seconds."""
    def answer(case):
        value = case["name"]
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / "config.yaml").write_text(
                f"gateway: {{unmanaged_idle_exit_seconds: {value}, loop_watchdog: {value}, "
                f"loop_watchdog_probe_interval_s: {value}, loop_watchdog_probe_timeout_s: 20, "
                f"loop_watchdog_max_strikes: {value}}}\nloop_watchdog_probe_timeout_s: {value}\n"
                f"agent: {{restart_drain_timeout: {value}, restart_after_turn_timeout: {value}, gateway_timeout: {value}, "
                f"offline_wait_minutes: {value}}}\nlogging: {{max_size_mb: {value}}}\n"
            )
            own = {"PATH": os.environ["PATH"], "HOME": folder, "HERMES_HOME": folder}
            run = subprocess.run([sys.executable, "-c", READ_NUMBERS, HERMES], env=own, cwd=folder, capture_output=True, text=True)
            if run.returncode:
                raise RuntimeError(run.stderr)
            return {"name": value} | json.loads(run.stdout.splitlines()[-1])

    return at_the_same_time(answer, cases)


PARTS = {
    "gateways": in_gateways,
    "firsts": in_firsts,
    "readers": in_readers,
    "frames": in_frames,
    "stops": in_stops,
    "answers": in_answers,
    "settings": in_settings,
    "outages": in_outages,
    "chats": in_chats,
    "logs": in_logs,
    "rotations": in_rotations,
    "notes": in_notes,
    "records": in_records,
    "limits": in_limits,
    "numbers": in_numbers,
    "plugins": in_plugins,
    "hooks": in_plugins,
    "rights": in_plugins,
    "looks": in_looks,
    "minutes": in_minutes,
    "holds": in_holds,
}
# A shell that starts this script in the background lets it ignore Ctrl-C, and Hermes would inherit that.
signal.signal(signal.SIGINT, signal.default_int_handler)
cases = json.loads(Path(CASES).read_text())[PART]
print(json.dumps(PARTS[PART](cases), indent=2, ensure_ascii=False))
