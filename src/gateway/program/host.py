"""Runs the program of the installed Hermes as the Python side of ferrmes.

ferrmes is the process that the rest of the computer knows: it has the name, the number and the exit code of the
gateway, and it gets the signals. This program is behind it. It runs the unchanged `hermes gateway run`, and it changes
two things in each module of Hermes right after its import:

- The functions that Rust has get a new body that asks Rust, see `rules/rules.py`. A module that is not the one of
  Hermes v1.0.8 stays as it is, so an update of Hermes takes work away from Rust, but it does not break the gateway.
- The modules that tell other programs who the gateway is get the number of the process of ferrmes.

The two processes are one gateway. When ferrmes dies, this program dies too. When this program ends, ferrmes ends with
the same exit code.
"""
import contextlib
import hashlib
import json
import logging
import os
import sys
import threading
import types
from functools import partial

import ferrmes_rules

# These modules write the number of the gateway into files and answers, compare it with the one in a file, or send a
# signal to it. All other modules mean the process with the agents and the tools, for example when they look at its
# memory or at its children, so they keep the number of this one.
WITH_THE_PID_OF_THE_GATEWAY = {
    "gateway.action_handoff",
    "gateway.control_socket",
    "gateway.host_attach",
    "gateway.host_rendezvous",
    "gateway.lifecycle_ledger",
    "gateway.platforms.api_server",
    "gateway.restart_when_idle",
    "gateway.run",
    "gateway.run_active_work_verb",
    "gateway.run_bootstrap",
    "gateway.run_shutdown",
    "gateway.runtime_ownership",
    "gateway.shutdown_forensics",
    "gateway.shutdown_watchdog",
    "gateway.status",
    "gateway.status_report.payload",
    "gateway.status_scoped_locks",
    "gateway.systemd_scope",
    "hermes_cli.gateway",
    "hermes_cli.gateway_restart_env",
    "hermes_cli.gateway_runtime",
    "hermes_cli.gateway_runtime_replace",
    "hermes_cli.web_routers.status",
    "hermes_cli.web_server",
    "hermes_startup_watchdog",
}


class GatewayOs(types.ModuleType):
    """The module `os`, but the process is ferrmes."""

    def __init__(self, pid, parent):
        super().__init__("os")
        here = os.getpid()
        # A child that a `fork` makes is a process of its own.
        self.getpid = lambda: pid if os.getpid() == here else os.getpid()
        self.getppid = lambda: parent if os.getpid() == here else os.getppid()

    def __getattr__(self, name):
        return getattr(os, name)


class Changes:
    """Changes the modules of Hermes at their import. It is a finder of `sys.meta_path`."""

    def __init__(self, rules, gateway_os, sums):
        self.rules, self.os, self.sums, self.warned = rules, gateway_os, sums, False
        self.with_rules = {name.partition(":")[0] for name in rules.table}
        self.others = {
            "gateway.host_rendezvous": self._birth_of_the_gateway,
            "gateway.session_runtime_workers": self._work_of_the_gateway,
        }
        self.modules = self.with_rules | WITH_THE_PID_OF_THE_GATEWAY | self.others.keys()

    def install(self):
        for name in self.modules & sys.modules.keys():
            self.change(sys.modules[name])
        sys.meta_path.insert(0, self)

    def find_spec(self, name, path=None, target=None):
        if name not in self.modules and not name.startswith("hermes_plugins."):
            return None
        finders = (finder for finder in sys.meta_path if finder is not self)
        spec = next(filter(None, (finder.find_spec(name, path, target) for finder in finders)), None)
        if spec is not None:
            spec.loader.exec_module = partial(self._run, spec.loader.exec_module)
        return spec

    def _run(self, exec_module, module):
        exec_module(module)
        self.change(module)

    def change(self, module):
        name = ferrmes_rules.plain_name(vars(module))
        if name in self.with_rules and self._is_known(name, module):
            self.rules.install(name, vars(module))
        if name in WITH_THE_PID_OF_THE_GATEWAY and "os" in vars(module):
            module.os = self.os
        if name in self.others:
            self.others[name](module)

    def _is_known(self, name, module):
        with open(module.__spec__.origin, "rb") as file:
            if hashlib.sha256(file.read()).hexdigest()[:16] == self.sums[name]:
                return True
        log = logging.getLogger("ferrmes")
        if not self.warned:
            log.warning("This Hermes is not v1.0.8. Python does the work of each module that is different.")
        self.warned = True
        log.info("%s is different from Hermes v1.0.8", name)
        return False

    def _birth_of_the_gateway(self, module):
        birth = module.process_create_time
        module.process_create_time = lambda pid=None: birth(self.os.getpid() if pid is None else pid)

    def _work_of_the_gateway(self, module):
        work_units, here = module.uncounted_runtime_work_units, os.getpid()

        def with_the_pid_of_the_gateway(runner):
            units = work_units(runner)
            for unit in units:
                if unit.get("pid") == here:
                    unit["pid"] = self.os.getpid()
            return units

        module.uncounted_runtime_work_units = with_the_pid_of_the_gateway


def main(pipe, lines, *, pid, parent, table, sums, start, channels):
    """`table` has the functions of Rust, `sums` has a check sum for each module of Hermes v1.0.8, and `start` is the
    Python code that runs the `hermes` command. `channels` are the numbers of the connections for `Channel`."""
    os.environ.pop("FERRMES_GATEWAY", None)  # a gateway that this one starts can be ferrmes again
    nothing = os.open(os.devnull, os.O_RDONLY)
    os.dup2(nothing, 0)
    os.close(nothing)
    # Python can collect garbage while this thread has the lock, and `weakref.finalize` can then call Rust.
    lock = threading.RLock()

    def send(message):
        line = (json.dumps(message) + "\n").encode()
        with lock:
            pipe.sendall(line)

    def receive():
        rules.receiver = threading.get_ident()
        with contextlib.suppress(ConnectionError):  # the end of a program that did not read everything
            for line in lines:
                rules.receive(json.loads(line))
        os._exit(1)  # ferrmes is dead, and a gateway that dies has no time for more

    rules = ferrmes_rules.RULES = ferrmes_rules.Rules(table, send, channels)
    gateway_os = GatewayOs(pid, parent)
    ferrmes_rules.getpid = gateway_os.getpid
    # A child that a `fork` makes has no thread that receives, so it does everything in Python.
    os.register_at_fork(after_in_child=rules.leave)
    threading.Thread(target=receive, name="ferrmes", daemon=True).start()
    Changes(rules, gateway_os, sums).install()
    exec(start, {"__name__": "__main__"})
