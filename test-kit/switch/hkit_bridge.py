"""Sends the calls of a Hermes test to the Rust program, with the code that the running gateway uses too.

The Rust side is `src/gateway/bridge.rs`. Its first line is `{"table": {...}}`: the Hermes functions that Rust has. Then
both sides send the lines that `crates/base/src/rules/rules.py` describes.
"""
import grp
import os
import pwd
import socket
import subprocess
import sys
import tempfile
import threading
from _thread import start_new_thread  # Hermes tests count the threads, and this one does not count
# Some tests replace functions of the standard library. These names keep the real ones.
from io import open
from json import dumps, load, loads
from os import getpid
from subprocess import Popen

import ferrmes_rules
from _pytest.outcomes import Failed

with open(os.path.join(sys.prefix, "hkit.json")) as file:
    CONF = load(file)


class NotPorted(Failed):
    """Rust does not have this function. Like a failed check of pytest, `except Exception` does not hide it."""


class Bridge:
    """The Rust program for one test process. It starts with the first call and ends with the process."""

    def __init__(self):
        # Python can collect garbage while this thread has the lock, and `weakref.finalize` can then call Rust.
        self.lock, self.pid, self.connection, self.rules = threading.RLock(), None, None, None
        self.accounts = tempfile.TemporaryDirectory(prefix="hka.")
        self.log = None  # the file that gets the name of each function that is called, see `write_log`

    def start(self, rules_class):
        """Starts the program, and gives its functions to the class."""
        self.rules = ferrmes_rules.RULES = rules_class({}, self.send)
        with self.lock:
            self._start()

    def send(self, message):
        line = (dumps(message) + "\n").encode()
        with self.lock:
            self._start()
            self.connection.sendall(line)

    def write_log(self, sign, name):
        """`+` is a call that Rust answered, and `-` a call of a function that Rust does not have. `=` is a call that
        Python answered, because Rust does not have the function for these arguments."""
        if self.log:
            with open(self.log, "a") as file:
                file.write(f"{sign}{name}\n")

    def _start(self):
        if self.pid == getpid():  # a fork needs a program of its own
            return
        with tempfile.TemporaryDirectory(prefix="hkb.", dir="/tmp") as folder, socket.socket(socket.AF_UNIX) as listener:
            path = os.path.join(folder, "s")
            listener.bind(path)
            listener.listen(1)
            listener.settimeout(30)
            env = {"HKIT_BRIDGE": path, "HKIT_ACCOUNTS": self.accounts.name, "PATH": f"{CONF['kit']}/switch/bin:/usr/bin:/bin"}
            env |= {name: os.environ[name] for name in ("HKIT_HELPERS",) if name in os.environ}  # see rules.py
            Popen(CONF["bridge"], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, start_new_session=True)
            connection, _ = listener.accept()
        connection.settimeout(None)
        answers = connection.makefile("r", encoding="utf-8")
        self.connection, self.pid = connection, getpid()
        first = loads(answers.readline())
        self.rules.table = first["table"]
        self.rules.trust(first["secret"])
        start_new_thread(self._read, (connection,))

    def _read(self, connection):
        try:
            self.rules.receive_all(connection)
        finally:
            self.pid = None  # the next call starts it again
            problem = {"$": "builtins:RuntimeError", "args": ["the Rust program ended"]}
            for number in list(self.rules.calls):
                self.rules.receive({"id": number, "error": problem, "set": {}})


NEEDS_ACCOUNTS = {"hermes_cli.gateway_runtime_discovery:home_mode_unsafe"}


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
