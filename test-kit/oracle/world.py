"""A gateway in a new home, with a model server that follows a script, and a client that keeps what the gateway says."""
import atexit
import base64
import contextlib
import functools
import json
import os
import re
import shlex
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from datetime import UTC, datetime, timedelta
from http.server import ThreadingHTTPServer
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "sessions"))
from fake_llm import FakeLLM, text  # noqa: E402, F401

PATIENCE = 90
HERMES = Path(__file__).resolve().parent.parent / "venv/bin"  # the installed Hermes
# With this variable, ferrmes also uses the functions that it leaves to Python for speed.
ALL_FUNCTIONS = {name: os.environ[name] for name in ("FERRMES_ALL_FUNCTIONS", "FERRMES_LIVE", "FERRMES_LOG", "FERRMES_PARTS", "RUST_MIN_STACK") if name in os.environ}
CASES, LOCK = {}, threading.Lock()


@functools.cache
def swapped(ferrmes, by_installer=False):
    """Makes a second Hermes with the packages of the first one, and lets ferrmes be its gateway. Returns its folder."""
    folder = Path(tempfile.mkdtemp(prefix="hko.")).resolve()
    atexit.register(shutil.rmtree, folder, ignore_errors=True)
    subprocess.run([HERMES / "python3", "-m", "venv", "--without-pip", folder], check=True)
    paths = [subprocess.check_output([bin / "python3", "-c", "import sysconfig; print(sysconfig.get_path('purelib'))"],
                                     text=True).strip() for bin in (HERMES, folder / "bin")]
    Path(paths[1], "hermes.pth").write_text(f"import site; site.addsitedir({paths[0]!r})\n")
    if by_installer:
        hermes = from_installer(folder / "bin/python3") / "hermes"
    else:
        hermes = folder / "bin/hermes"
        hermes.write_text(f"#!{folder}/bin/python3\n{(HERMES / 'hermes').read_text().partition(chr(10))[2]}")
        hermes.chmod(0o755)
    # Without the folder of a home, Hermes would look for its Python in the home of the person.
    subprocess.run([ferrmes, "swap", "on"], env={"PATH": f"{hermes.parent}:{os.environ['PATH']}", "HOME": str(folder)},
                   check=True, stdout=subprocess.DEVNULL)
    return hermes.parent


def from_installer(python):
    """Makes the `hermes` command as the installer of Hermes writes it: a shell script that starts Python with a long
    text. Returns its folder."""
    folder = Path(tempfile.mkdtemp(prefix="hko.")).resolve()
    atexit.register(shutil.rmtree, folder, ignore_errors=True)
    code = "from hermes_cli import _launchers as it; from pathlib import Path; " \
           "print(it._launcher_script('hermes', Path(it.__file__).parents[1], None))"
    script = subprocess.check_output([HERMES / "python3", "-c", code], text=True)
    (folder / "hermes").write_text(f'#!/bin/sh\nexec {shlex.join([str(python), "-I", "-c", script])} "$@"\n')
    (folder / "hermes").chmod(0o755)
    return folder


ThreadingHTTPServer.handle_error = lambda *_: None  # a gateway that stops closes its connections


class Model(FakeLLM):
    """Answers a question with the reply that the script has for it. A reply with `hold` waits for `release()`,
    and one with `stalls` waits before its end."""

    def __init__(self, replies):
        super().__init__([])
        self.answers, self.held, self.asked, self.bodies = replies, threading.Event(), [], []

    def reply(self, body):
        users = [m["content"] for m in body["messages"] if m["role"] == "user"]
        question = next((q for q in self.answers if users and q in str(users[-1])), None)
        if question is None or "response_format" in body:  # a side job of Hermes, such as a title for the chat
            return {"text": "Side answer", "n": 0}
        self.asked.append(question)
        self.bodies.append(body)
        answer = self.answers[question]
        if type(answer) is list:
            answer = answer[min(self.asked.count(question), len(answer)) - 1]
        if answer.get("hold"):
            self.held.wait(PATIENCE)
        pause = (lambda: self.held.wait(PATIENCE)) if answer.get("stalls") else None
        return {**answer, "n": len(self.asked), "pause": pause}

    def release(self):
        self.held.set()


class Gone(Exception):
    """The gateway closed the connection. The code is the one of the WebSocket, or None."""


class Client:
    """One WebSocket connection. It has only what these tests need, so that the check needs no packages."""

    def __init__(self, origin, ticket):
        host, port = origin.removeprefix("http://").split(":")
        self.socket = socket.create_connection((host, int(port)), timeout=PATIENCE)
        key = base64.b64encode(os.urandom(16)).decode()
        self.socket.sendall((
            f"GET /api/ws HTTP/1.1\r\nHost: {host}:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n"
            f"Sec-WebSocket-Protocol: hermes-gateway-v1, hermes-gateway-ticket.{ticket}\r\n\r\n").encode())
        self.stream = self.socket.makefile("rb")
        self.status = int(self.stream.readline().split()[1])
        while self.stream.readline().strip():
            pass
        self.last, self.events = 0, []
        if self.status == 101:
            assert self.event("gateway.ready")

    def _frame(self):
        text = b""
        while True:
            head = self.stream.read(2)
            if len(head) < 2:
                raise Gone(None)
            size = head[1] & 127
            if size > 125:
                size = int.from_bytes(self.stream.read(2 if size == 126 else 8))
            data, kind = self.stream.read(size), head[0] & 15
            if kind == 8:
                raise Gone(int.from_bytes(data[:2]) or None)
            if kind == 9:
                self._send(data, 10)
            elif kind in (0, 1):
                text += data
                if head[0] & 128:
                    return json.loads(text)

    def _send(self, data, kind=1):
        size = bytes([len(data) | 128]) if len(data) < 126 else (
            b"\xfe" + len(data).to_bytes(2) if len(data) < 65536 else b"\xff" + len(data).to_bytes(8))
        self.socket.sendall(bytes([kind | 128]) + size + b"\0\0\0\0" + data)  # a mask of zeros changes nothing

    def raw(self, text):
        """Sends a text and returns the next answer that is not an event."""
        self._send(text.encode())
        while (frame := self._frame()).get("method") == "event":
            self.events.append(frame["params"])
        return frame

    def call(self, method, **params):
        self.last += 1
        answer = self.raw(json.dumps({"jsonrpc": "2.0", "id": self.last, "method": method, "params": params}))
        assert answer["id"] == self.last, answer
        return answer.get("result") if "error" not in answer else {"error": answer["error"]}

    def code_after(self, method, **params):
        """Sends a request that ends the connection. Returns the code of the WebSocket."""
        try:
            return self.call(method, **params)
        except Gone as end:
            return end.args[0]

    def event(self, kind):
        """The next event of this type. The events before it stay in `events`."""
        for place, event in enumerate(self.events):
            if event["type"] == kind:
                return self.events.pop(place)
        end = time.monotonic() + PATIENCE
        while time.monotonic() < end:  # a gateway sends a ping now and then, so a wait of the socket has no end
            event = self._frame()["params"]
            if event["type"] == kind:
                return event
            self.events.append(event)
        raise TimeoutError(f"no {kind}")

    def rest(self):
        """Reads until the gateway closes the connection. Returns the code."""
        try:
            while True:
                self._frame()
        except Gone as end:
            return end.args[0]

    def chat(self, name="chat"):
        made = self.call("session.create", request_id=name, source="cli")
        assert "session_id" in made, made
        return made["session_id"]

    def ask(self, chat, text, **more):
        return self.call("prompt.submit", session_id=chat, input_id=f"i-{text}", text=text, **more)

    def close(self):
        with contextlib.suppress(OSError):
            self.socket.shutdown(socket.SHUT_RDWR)
        self.stream.close()
        self.socket.close()


class World:
    """The gateway under test. `command` is the `hermes` command, or ferrmes for a Hermes that has it as its gateway."""

    def __init__(self, command, replies=(), config="", options=(), env=(), home_mode=0o700, by_installer=False):
        self.top = tempfile.TemporaryDirectory(prefix="hko.", ignore_cleanup_errors=True)
        self.home = Path(self.top.name).resolve() / "home"
        self.home.mkdir()
        self.home.chmod(home_mode)
        self.model = Model(dict(replies))
        self.config(config)
        self.options, self.more_env, self.process = list(options), dict(env), None
        self.bin = from_installer(HERMES / "python3") if by_installer else HERMES
        self.ferrmes = None
        if command != [str(HERMES / "hermes")]:
            self.ferrmes, = command
            with LOCK:
                self.bin = swapped(self.ferrmes, by_installer)

    def config(self, more, home=None):
        ((home or self.home) / "config.yaml").write_text(
            f"model:\n  provider: custom\n  base_url: {self.model.url}\n  default: fake\n  api_key: key-1\n"
            f"  context_length: 200000\n{more}")

    def start(self, wait=True):
        self.log = open(f"{self.top.name}/log", "ab")
        self.process = self.run_again()
        if wait:
            self.ready()
        return self

    def ready(self, old=None):
        """Waits for a gateway that is not the old one. Returns its number."""
        def pid():
            who = self.ask("identify")
            return who["pid"] if who.get("state") == "ready" and who["pid"] != old else None
        pid = self.until(pid)
        assert not self.ferrmes or os.path.samefile(f"/proc/{pid}/exe", self.ferrmes), "Hermes runs its own gateway"
        return pid

    def env(self):
        return {"PATH": f"{self.bin}:{os.environ['PATH']}", "HOME": self.top.name, "HERMES_HOME": str(self.home), "TZ": "UTC",
                "LANG": "C.UTF-8", "TMPDIR": self.top.name, "HERMES_DISABLE_LAZY_INSTALLS": "1", **ALL_FUNCTIONS, **self.more_env}

    def run_again(self):
        """Starts one more gateway for this home."""
        return self.begin("gateway", "run", "--quiet", *self.options)

    def begin(self, *arguments):
        """Starts a command of the installed Hermes that does not end, or that takes some time."""
        return subprocess.Popen([self.bin / "hermes", *arguments], cwd=self.top.name, env=self.env(),
                                stdin=subprocess.DEVNULL, stdout=self.log, stderr=self.log, start_new_session=True)

    def hermes(self, *arguments):
        """Runs a command of the installed Hermes. Returns its exit code and what it prints."""
        done = subprocess.run([self.bin / "hermes", *arguments], cwd=self.top.name, env=self.env(), text=True,
                              stdin=subprocess.DEVNULL, capture_output=True, timeout=PATIENCE)
        return [done.returncode, done.stdout, done.stderr]

    def until(self, check, seconds=PATIENCE):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            with contextlib.suppress(OSError, ValueError, KeyError):
                if found := check():
                    return found
            assert self.process is None or self.process.poll() is None or check(), \
                f"the gateway ended with {self.process.returncode}: {self.logged()}"
            time.sleep(0.02)
        raise AssertionError(f"this did not come: {self.logged()}")

    def logged(self):
        return Path(f"{self.top.name}/log").read_text()[-2000:]

    def raw(self, data):
        """Sends bytes to the control socket and returns the bytes of the answer."""
        path = self.home / "gateway.sock"
        with socket.socket(socket.AF_UNIX) as connection:
            connection.settimeout(PATIENCE)
            connection.connect(str(path))
            with contextlib.suppress(BrokenPipeError):
                connection.sendall(data)
            got = b""
            with contextlib.suppress(ConnectionResetError):
                while part := connection.recv(65536):
                    got += part
            return got

    def control(self, verb, params=None, **more):
        request = {"protocol": 1, "verb": verb, **({"params": params} if params is not None else {}), **more}
        return json.loads(self.raw(json.dumps(request).encode() + b"\n"))

    def ask(self, verb, params=None):
        """The result of a verb, or the whole answer if it is a problem."""
        answer = self.control(verb, params)
        return answer["result"] if answer.get("ok") else answer

    def ticket(self):
        who = self.ask("identify")
        return self.ask("session-ticket", {"profile_id": who["served_profiles"][0]["profile_id"],
                                           "instance_id": who["instance_id"], "purpose": "interactive"})

    def connect(self):
        return Client(self.ask("identify")["api_origin"], self.ticket()["ticket"])

    def state(self):
        return json.loads((self.home / "gateway_state.json").read_text())

    def start_time(self, pid=None):
        return int(Path(f"/proc/{pid or self.process.pid}/stat").read_text().rsplit(")", 1)[1].split()[19])

    def birth(self):
        """The time when the gateway began, in seconds from 1970."""
        boot = next(int(line.split()[1]) for line in open("/proc/stat") if line.startswith("btime"))
        return self.start_time() / os.sysconf("SC_CLK_TCK") + boot

    def marker(self, name, age=0, **fields):
        """Writes the file that another program leaves to say what its signal means."""
        record = {"target_pid": self.process.pid, "target_start_time": self.start_time(), "stopper_pid": os.getpid(),
                  "written_at": (datetime.now(UTC) - timedelta(seconds=age)).isoformat(), **fields}
        new = self.home / f"{name}.new"
        new.write_text(json.dumps(record))
        new.replace(self.home / name)

    def jobs(self):
        """The timed jobs."""
        return json.loads((self.home / "cron/jobs.json").read_text())["jobs"]

    def make_due(self, name):
        """The job with this name should have run some seconds ago. No gateway may run."""
        file = self.home / "cron/jobs.json"
        content = json.loads(file.read_text())
        for job in content["jobs"]:
            if job["name"] == name:
                job["next_run_at"] = (datetime.now(UTC) - timedelta(seconds=10)).isoformat()
        file.write_text(json.dumps(content))

    def signal(self, name):
        self.process.send_signal(getattr(signal, name))

    def ended(self, seconds=PATIENCE):
        """What the gateway leaves behind."""
        code = self.process.wait(seconds)
        files = [name for name in FILES if (self.home / name).exists()]
        state = self.state()
        return {"exit code": code, "files": files,
                **{key: state.get(key) for key in ("gateway_state", "exit_reason", "restart_requested", "active_agents")}}

    def clean(self, value):
        """The value without the parts that are new in each run."""
        if type(value) is dict:
            return {key: f"<{type(item).__name__}>" if key in NEW_IN_EACH_RUN and item is not None else self.clean(item)
                    for key, item in value.items()}
        if type(value) in (list, tuple):
            return [self.clean(item) for item in value]
        if type(value) is str:
            value = value.replace(str(self.home), "<home>").replace(str(self.home.parent), "<folder>")
            value = re.sub(rf"\buid:{os.getuid()}\b", "uid:0", value)  # the saved results are from user 0
            for new, name in ((r"[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}", "<uuid>"), (r"[0-9a-f]{16,}", "<hex>"), (r"[0-9.]+(?=s elapsed)", "<time>"), (r"(?<=127\.0\.0\.1:)[0-9]+", "<port>")):
                value = re.sub(new, name, value)
            return value
        return value

    def end_helpers(self):
        """Hermes starts helpers in sessions of their own, and they would fill the disk after the case."""
        for environ in Path("/proc").glob("[0-9]*/environ"):
            with contextlib.suppress(OSError):  # it ended, or it belongs to another person
                if f"HERMES_HOME={self.home}\0".encode() in environ.read_bytes():
                    os.kill(int(environ.parent.name), signal.SIGKILL)

    def close(self):
        self.model.release()
        if self.process:
            self.process.kill()
            self.process.wait()
        self.end_helpers()
        self.log.close()
        self.model.close()
        self.top.cleanup()


FILES = ("gateway.lock", "gateway.pid", "gateway.sock", "gateway.sock.path", ".clean_shutdown",
         ".gateway-planned-stop.json", ".gateway-takeover.json", ".restart_pending.json", "state/gateway.heartbeat")
NEW_IN_EACH_RUN = {"pid", "answering_pid", "start_time", "updated_at", "answered_at", "monotonic", "pidns", "argv",
                   "instance_id", "api_origin", "code_sha", "ticket", "mem", "oom", "elapsed_s", "idle_s",
                   "started_at", "exited_at", "create_time", "ts", "prior_pid", "prior_started_at", "prior_start_time",
                   "last_heartbeat_at", "last_heartbeat_mem", "timestamp", "created_at"}
