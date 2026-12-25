"""Asks the gateway of Hermes v1.0.8 what is right for the gateway of ferrmes.

    gateway_oracle.py HERMES CASES gateways [PART OF A NAME]    does the cases of a JSON file with real gateways
    gateway_oracle.py HERMES CASES notes                        reads the notes of the JSON file as a gateway does

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md). Each
case starts one gateway in a new home, does its steps, and waits until the gateway ends.
"""

import contextlib
import json
import os
import re
import signal
import socket
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from datetime import UTC, datetime, timedelta
from pathlib import Path

HERMES, CASES, PART, *ARGUMENTS = sys.argv[1:]
COMMAND = [str(Path(sys.executable).with_name("hermes")), "--profile", "default", "gateway", "run"]
# The first start of Hermes in a new home takes long. More of them at the same time do not end sooner.
AT_THE_SAME_TIME = 4
PATIENCE = 120
# Each home gets thousands of files. A small /tmp in memory cannot hold them.
WORK = Path.home() / ".cache" / "ferrmes-gateway-oracle"
CONFIG = """\
model: {provider: custom, base_url: "http://127.0.0.1:9/v1", default: small, api_key: secret-1, context_length: 131072}
"""
FILES = ("gateway.lock", "gateway.pid", "gateway_state.json")
NOTES = (".gateway-planned-stop.json", ".gateway-takeover.json")


def start_time(pid):
    return int(Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[19])


class NotReady(Exception):
    def __init__(self, exit_code, output):
        super().__init__(f"not ready, exit code {exit_code}\n{output}")
        self.exit_code = exit_code


class Run:
    """One gateway in its own home. No setting of the person who runs this reaches it."""

    def __init__(self, folder, case):
        self.user, self.home = folder / "user", folder / "home"
        self.case, self.output = case, folder / "output"
        self.user.mkdir()
        self.home.mkdir()
        (self.home / "config.yaml").write_text(CONFIG)
        if mode := case.get("state_mode"):
            (self.home / "gateway_state.json").write_text("{}")
            (self.home / "gateway_state.json").chmod(int(mode, 8))
        if text := case.get("dotenv"):
            (self.home / ".env").write_text(text)
        if case.get("managed"):
            (self.home / ".managed").touch()
            for name in ("cron", "sessions", "logs", "memories"):
                (self.home / name).mkdir()
        self.home.chmod(int(case.get("home_mode", "700"), 8))
        self.shown = self.home
        if case.get("home_link"):
            self.shown = folder / "link"
            self.shown.symlink_to(self.home)
        with self.output.open("w") as output:
            self.process = self.start(case.get("options", []), {}, output)

    def start(self, options, env, output):
        env = {"PATH": f"{Path(COMMAND[0]).parent}:/usr/bin:/bin", "HOME": str(self.user), "TMPDIR": str(self.user),
               "HERMES_HOME": str(self.shown), "LANG": "C.UTF-8", "HERMES_DISABLE_LAZY_INSTALLS": "1",
               **self.case.get("env", {}), **env}
        return subprocess.Popen([*COMMAND, *options], env=env, stdin=subprocess.DEVNULL, stdout=output,
                                stderr=subprocess.DEVNULL, umask=int(self.case.get("umask", "022"), 8))

    def control(self, verb, **params):
        """Sends one request to the control socket. Returns nothing if the gateway does not listen yet."""
        pointer = self.home / "gateway.sock.path"
        try:
            path = pointer.read_text() if pointer.exists() else str(self.home / "gateway.sock")
            with socket.socket(socket.AF_UNIX) as client:
                client.settimeout(10)
                client.connect(path)
                client.sendall(json.dumps({"protocol": 1, "verb": verb, "params": params}).encode() + b"\n")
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

    def do(self, step):
        match step:
            case {"signal": name}:
                self.process.send_signal(getattr(signal, f"SIG{name}"))
                time.sleep(0.02)
            case {"note": name}:
                self.write_note(name)
            case {"chmod": mode}:
                self.home.chmod(int(mode, 8))
            case {"ticket": _}:
                identity = self.control("identify")["result"]
                answer = self.control("session-ticket", profile_id=identity["served_profiles"][0]["profile_id"],
                                      instance_id=identity["instance_id"], purpose="interactive")
                return {"ticket": answer["ok"], "error": answer.get("error")}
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
        state = json.loads((run.home / "gateway_state.json").read_text())
        return {
            "name": case["name"], "modes": modes, "steps": steps, "exit_code": exit_code,
            "state": {name: state[name] for name in ("gateway_state", "exit_reason", "restart_requested")},
            "state_mode": f"{(run.home / 'gateway_state.json').stat().st_mode & 0o777:o}",
            "left": [name for name in (*FILES, *NOTES) if (run.home / name).exists()],
        }


def in_gateways(cases):
    WORK.mkdir(parents=True, exist_ok=True)
    if ARGUMENTS:
        cases = [case for case in cases if ARGUMENTS[0] in case["name"]]
    with ThreadPoolExecutor(AT_THE_SAME_TIME) as pool:
        answers = [(case["name"], pool.submit(answer, case)) for case in cases]
    failed = [f"{name}: {found.exception()}" for name, found in answers if found.exception()]
    print("\n".join(failed), file=sys.stderr)
    return [found.result() for _, found in answers if not found.exception()]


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


cases = json.loads(Path(CASES).read_text())[PART]
print(json.dumps({"gateways": in_gateways, "notes": in_notes}[PART](cases), indent=2, ensure_ascii=False))
