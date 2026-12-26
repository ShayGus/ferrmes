"""Sends the calls of a Hermes test to the Rust program: one line of JSON for each call, and one line back.

The Rust side is `src/gateway/bridge.rs`. First it sends the names of the Hermes functions that it has. Then:

request   {"name": "tui_gateway.ws:_sanitize_ws_text", "args": {"text": "hello"}}
answer    {"ok": <value>}   or   {"error": {"$": "builtins:OSError", "args": ["text"]}}   or   "not_ported"

The values have the format of `hkit_wire.py`, but a text with half of a surrogate pair stays plain JSON.
"""
import grp
import os
import pwd
import socket
import subprocess
import sys
import tempfile
import threading
from email.message import Message
# Some tests replace functions of the standard library. These names keep the real ones.
from io import open
from json import dumps, load, loads
from os import getpid

from _pytest.outcomes import Failed
from hkit_wire import Codec

with open(os.path.join(sys.prefix, "hkit.json")) as file:
    CONF = load(file)


class NotPorted(Failed):
    """Rust does not have this function. Like a failed check of pytest, `except Exception` does not hide it."""


class Values(Codec):
    def __init__(self):
        super().__init__(make_ref=lambda v: {"$ref": id(v)})

    def _load(self):
        self._name(object)  # the name of a class has its module here, so there is nothing to look up

    def enc(self, v):
        return v if type(v) is str else super().enc(v)


class Bridge:
    """The Rust program for one test process. It starts with the first call and ends with the process."""

    def __init__(self):
        self.lock, self.codec, self.pid, self.lines, self.names = threading.Lock(), Values(), None, None, frozenset()
        self.accounts = tempfile.TemporaryDirectory(prefix="hka.")
        self.log = None  # the file that gets the name of each function that is called, and "+" if Rust has it

    def ask(self, name, args, by_test=True):
        """The answer of Rust as it came. `by_test` is false if only the Hermes test setup made the call."""
        with self.lock:
            self._start()
            self.lines.write(dumps({"name": name, "args": args}) + "\n")
            self.lines.flush()
            line = self.lines.readline()
            if not line:
                self.pid = None  # the next call starts it again
                raise RuntimeError(f"the Rust program ended during {name}")
        answer = loads(line)
        if self.log and by_test:
            with open(self.log, "a") as file:
                file.write(f"{'-' if answer == 'not_ported' else '+'}{name}\n")
        return answer

    def ported(self):
        with self.lock:
            self._start()
            return self.names

    def call(self, name, args, by_test):
        """The answer of Rust as a Python value. An error of the Hermes function is raised."""
        if name in NEEDS_ACCOUNTS:
            write_accounts(self.accounts.name, args["node"])
        if name == "plugins.platforms.email.adapter:_verify_sender_authentication" and isinstance(args["msg"], Message):
            # Preserve order, original field names and duplicates. The Rust
            # adapter selects the fields, exactly as for a fetched message.
            args = {**args, "msg": [[key, value] for key, value in args["msg"].raw_items()]}
        args = {key: self.codec.enc(value) for key, value in args.items()}
        if name in LOCK_LABELS:
            args["$HOME"] = os.environ.get("HOME")
            args["$HERMES_DATA_DIR_SUFFIX"] = os.environ.get("HERMES_DATA_DIR_SUFFIX", "")
        answer = self.ask(name, {**args, "$HERMES_HOME": os.environ.get("HERMES_HOME")}, by_test)
        if answer == "not_ported":
            raise NotPorted(name, pytrace=False)
        if "error" in answer:
            raise self.codec.dec_error(answer["error"])
        return self.codec.dec(answer["ok"])

    def has_definition(self, name, value):
        """Whether Rust has this definition with the same value."""
        answer = self.ask(name, {})
        return answer != "not_ported" and self.codec.dec(answer["ok"]) == value

    def _start(self):
        if self.pid == getpid():  # a fork needs a program of its own
            return
        with tempfile.TemporaryDirectory(prefix="hkb.", dir="/tmp") as folder, socket.socket(socket.AF_UNIX) as listener:
            path = os.path.join(folder, "s")
            listener.bind(path)
            listener.listen(1)
            listener.settimeout(30)
            env = {"HKIT_BRIDGE": path, "HKIT_ACCOUNTS": self.accounts.name, "PATH": f"{CONF['kit']}/switch/bin:/usr/bin:/bin"}
            subprocess.Popen(CONF["bridge"], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                             start_new_session=True)
            connection, _ = listener.accept()
        connection.settimeout(None)
        self.lines, self.pid = connection.makefile("rw", encoding="utf-8"), getpid()
        self.names = frozenset(loads(self.lines.readline()))


NEEDS_ACCOUNTS = {"hermes_cli.gateway_runtime_discovery:home_mode_unsafe"}
LOCK_LABELS = {
    "gateway.status:_profile_label_for_home",
    "gateway.status:scoped_lock_owner_label",
    "gateway.status_scoped_locks:scoped_lock_conflict",
}


def write_accounts(folder, node):
    """Writes the accounts for `bin/getent`. The functions of `pwd` and `grp` can be those that a test put there."""
    for name, read in {f"passwd{node.st_uid}": lambda: [pwd.getpwuid(node.st_uid)],
                       f"group{node.st_gid}": lambda: [grp.getgrgid(node.st_gid)], "passwd": pwd.getpwall}.items():
        path = os.path.join(folder, name)
        try:
            lines = [":".join(",".join(f) if type(f) is list else str(f) for f in record) for record in read()]
        except (KeyError, OSError):
            if os.path.exists(path):
                os.remove(path)  # then `getent` fails too
            continue
        with open(path, "w") as file:
            file.writelines(line + "\n" for line in lines)


BRIDGE = Bridge()
