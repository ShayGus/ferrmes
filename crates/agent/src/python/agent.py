"""The agent program: the agent, the tools and the plugins of the installed Hermes, for the gateway in Rust.

ferrmes starts it with the Python of Hermes when something needs it, see `launch.rs`. The gateway is in Rust. So no
object of the gateway is here, and these things of its modules are different right after their import:

- The functions of `ask` need something that only the running gateway knows. They ask Rust. All other functions, such as
  one that reads a file, stay as they are, because an answer from here comes sooner.
- The objects of `state`, such as the list of the chat apps, are stand-ins for the ones of Rust.
- The modules that tell other programs who the gateway is get the number of the process of ferrmes.

ferrmes is the process that others know, and it has the exit code. When it dies, this program dies too.
"""
import asyncio
import contextlib
import functools
import importlib.machinery
import importlib.util
import inspect
import json
import logging
import os
import pathlib
import shutil
import sys
import threading
import types
from functools import partial

from ferrmes_line import Line, follow

# These modules write the number of the gateway into files and answers, compare it with the one in a file, or send a
# signal to it. All other modules mean the process with the agents and the tools, for example when they look at its
# memory or at its children, so they keep the number of this one.
WITH_THE_PID_OF_THE_GATEWAY = {
    "gateway.action_handoff",
    "gateway.host_attach",
    "gateway.host_rendezvous",
    "gateway.lifecycle_ledger",
    "gateway.restart_when_idle",
    "gateway.runtime_ownership",
    "gateway.shutdown_forensics",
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


DASHBOARDS = []  # an event loop holds its tasks only weakly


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


class AdapterOfRust(types.ModuleType):
    """The module of a chat app of Hermes. The app is in Rust, so everything in this module asks there, and the libraries
    of the app stay out of this process. It is also the loader of the module."""

    def __init__(self, line, name, real):
        super().__init__(name)
        self._ferrmes = line, real

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        line, real = self._ferrmes
        return line.object(f"{real}:{name}")

    def create_module(self, _):
        return self

    def exec_module(self, _):
        pass


class Changes:
    """Changes the modules of Hermes at their import. It is a finder of `sys.meta_path`."""

    def __init__(self, line, gateway_os, ask, state):
        self.line, self.os = line, gateway_os
        self.ask, self.state = in_modules(ask), in_modules(state)
        self.others = {
            "gateway.host_rendezvous": self._birth_of_the_gateway,
            "gateway.session_context": self._is_a_gateway,
            "agent.onboarding_record": self._end_of_onboarding,
            "tools.connectors.operation": self._change_of_a_connection,
        }
        self.modules = self.ask.keys() | self.state.keys() | WITH_THE_PID_OF_THE_GATEWAY | self.others.keys()

    def install(self):
        for name in self.modules & sys.modules.keys():
            self.change(sys.modules[name])
        sys.meta_path.insert(0, self)

    def find_spec(self, name, path=None, target=None):
        if name not in self.modules:
            return self.adapter(name, path) if name.endswith((".adapter", ".register")) and path else None
        finders = (finder for finder in sys.meta_path if finder is not self)
        spec = next(filter(None, (finder.find_spec(name, path, target) for finder in finders)), None)
        if spec is not None:
            spec.loader.exec_module = partial(self._run, spec.loader.exec_module)
        return spec

    def adapter(self, name, path):
        """The adapter of a chat app, when the app comes with Hermes. The name of its package can be another one."""
        app = pathlib.Path(next(iter(path)))
        if app.parent != pathlib.Path(importlib.util.find_spec("gateway").origin).parents[1] / "plugins/platforms":
            return None
        real = f"plugins.platforms.{app.name}.{name.rpartition('.')[2]}"
        return importlib.machinery.ModuleSpec(name, AdapterOfRust(self.line, name, real))

    def _run(self, exec_module, module):
        exec_module(module)
        self.change(module)

    def change(self, module):
        name, content = module.__name__, vars(module)
        for path in self.ask.get(name, ()):
            owner, _, last = path.rpartition(".")
            owner = follow(content, owner) if owner else module
            setattr(owner, last, self._asks(f"{name}:{path}", inspect.getattr_static(owner, last)))
        for path in self.state.get(name, ()):
            setattr(module, path, self.line.object(f"{name}:{path}"))
        if name in WITH_THE_PID_OF_THE_GATEWAY and "os" in content:
            module.os = self.os
        if name in self.others:
            self.others[name](module)

    def _asks(self, name, old):
        """A function with the same name and the same arguments that asks Rust."""
        if isinstance(old, (staticmethod, classmethod, property)):
            inner = old.fget if isinstance(old, property) else old.__func__
            return type(old)(self._asks(name, inner))
        line = self.line
        if inspect.iscoroutinefunction(old):
            async def function(*args, **named):
                return await line.call_async(name, args, named)
        else:
            def function(*args, **named):
                return line.call(name, args, named)
        return functools.update_wrapper(function, old)

    def _birth_of_the_gateway(self, module):
        birth = module.process_create_time
        module.process_create_time = lambda pid=None: birth(self.os.getpid() if pid is None else pid)

    # The gateway does these three at its start.

    @staticmethod
    def _is_a_gateway(module):
        module.engage_session_context()

    def _end_of_onboarding(self, module):
        name = "tui_gateway.server:_broadcast_global_event"
        module.on_ended(lambda ended: self.line.call(name, ("onboarding.ended", ended), {}))

    def _change_of_a_connection(self, module):
        operation, name = module.ConnectionOperation, "tui_gateway.methods_connectors:_connection_update"
        operation.on_change = staticmethod(lambda *args, **named: self.line.call(name, args, named))
        operation._update_hook_installed = True


def in_modules(names):
    """The names after the colon, for each module."""
    modules = {}
    for name in names:
        module, _, path = name.partition(":")
        modules.setdefault(module, []).append(path)
    return modules


class GatewayRun(types.ModuleType):
    """`gateway.run`, which has the whole gateway of Hermes behind it. The start of the `hermes` command and the plugins
    need only these functions of it. The real module comes when somebody asks for something else."""

    def __init__(self, start, runner):
        super().__init__("gateway.run")
        self.__path__ = []
        self.start_gateway, self._gateway_runner_ref = start, runner
        self._exit_after_graceful_shutdown = end_program

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        del sys.modules["gateway.run"]
        import gateway.run as real
        real.start_gateway, real._exit_after_graceful_shutdown = self.start_gateway, end_program
        return getattr(real, name)


def own_plugins():
    """The plugins that a person added. They can have hooks, commands and chat apps for the gateway."""
    from hermes_cli.plugins import discover_plugins, get_plugin_manager
    discover_plugins()
    return [name for name, plugin in get_plugin_manager()._plugins.items()
            if plugin.enabled and plugin.manifest.source != "bundled"]


def end_program(code):
    """Does what `_exit_after_graceful_shutdown` of Hermes does outside of the gateway. Rust does the other steps."""
    def stop_shell_hooks():
        from terminal_backends.environment_foreground import stop_shell_hook_runs
        stop_shell_hook_runs(fence=True)

    def end_metrics():
        from hermes_cli.observability.shared_metrics_process import flush_before_hard_exit, stamp_exit
        stamp_exit("clean")
        flush_before_hard_exit()

    def write_cpu_profile():
        from hermes_cli.cpu_profile import write_cpu_profile
        write_cpu_profile()

    def write_logs():
        from hermes_logging import drain_log_queue
        drain_log_queue(timeout=1.0)

    for step in (sys.stdout.flush, sys.stderr.flush, stop_shell_hooks, end_metrics, write_cpu_profile, write_logs):
        with contextlib.suppress(Exception):
            step()
    os._exit(code)


def loaded_module(name):
    """`sys.modules.get(name)`, for the gateway."""
    return sys.modules.get(name)


def forget_turn():
    """Clears what the agent keeps for the running thread. A thread of Rust that takes the next turn asks for it."""
    from gateway.turn_thread_reset import reset_reused_thread_state
    reset_reused_thread_state()


async def serve_dashboard(path):
    """Serves the app of `hermes_cli.web_server` on this Unix socket until the end of the program, for ferrmes, which has
    the listener that others reach. The folder of the socket must be private, and it goes when ferrmes ends. ferrmes says in the header
    `x-ferrmes-scope` who asks: `{"client": [host, port], "server": [host, port], "scheme": "http"}`. The gateway has
    started the app before (`GatewayDashboardMount.ensure`)."""
    import uvicorn
    from hermes_cli.web_server import app
    from hermes_cli.web_server_boundary import _DESKTOP_ATTACHMENT_WS_MAX_BYTES
    from hermes_cli.web_server_lifecycle import _uvicorn_console_logging

    async def for_the_client(scope, receive, send):
        about = [value for name, value in scope["headers"] if name == b"x-ferrmes-scope"]
        parts = {name: tuple(value) if type(value) is list else value for name, value in json.loads(about[-1]).items()}
        if scope["type"] == "websocket":
            parts["scheme"] = parts["scheme"].replace("http", "ws")
        headers = [header for header in scope["headers"] if header[0] != b"x-ferrmes-scope"]
        await app({**scope, **parts, "headers": headers}, receive, send)

    _uvicorn_console_logging()  # as Hermes: errors of the app go to the console, not to the log files
    # The listener of ferrmes does the pings and the compression, and the gateway starts and ends the app.
    config = uvicorn.Config(for_the_client, uds=path, log_config=None, log_level="warning", access_log=False,
                            proxy_headers=False, lifespan="off", ws_ping_interval=None, ws_per_message_deflate=False,
                            ws_max_size=_DESKTOP_ATTACHMENT_WS_MAX_BYTES)
    config.load()
    server = uvicorn.Server(config)
    server.lifespan = config.lifespan_class(config)
    await server.startup()  # not `serve`, because that also takes the signals of the process
    task = asyncio.create_task(server.main_loop())
    DASHBOARDS.append((path, server, task))


def main(connection, *, pid, parent, ask, state, variables, marks, start=None):
    """`pid` and `parent` belong to ferrmes. `ask`, `state`, `variables` and `marks` are lists of names, see `names.rs`.
    `start` is the code that runs the `hermes` command. Without it, only the event loop runs."""
    os.environ.pop("FERRMES_GATEWAY", None)  # a gateway that this one starts can be ferrmes again
    nothing = os.open(os.devnull, os.O_RDONLY)
    os.dup2(nothing, 0)
    os.close(nothing)
    line = Line(connection, variables, marks, forget_turn)

    def receive():
        line.receive_all()
        for path, *_ in DASHBOARDS:
            shutil.rmtree(os.path.dirname(path), ignore_errors=True)
        os._exit(1)  # ferrmes is dead, and a gateway that dies has no time for more

    async def start_gateway(*args, **named):
        line.begin(asyncio.get_running_loop())
        home = str(pathlib.Path(sys.modules["gateway"].__file__).parents[1])
        if not await line.call_async("ferrmes:takes", (home,), {"path": sys.path, "executable": sys.executable}):
            os._exit(0)  # this Hermes is not v1.0.8, and ferrmes starts it again with its own gateway
        start = "gateway.run_bootstrap:start_gateway"
        if plugins := own_plugins():
            logging.getLogger("ferrmes").info("Python starts together with the gateway, because of these plugins: %s", ", ".join(plugins))
            return await line.call_async(start, args, named)
        # A chat app can have hooks here, and the next program must have them. So it loads the apps again.
        from hermes_cli.plugins import _known_plugin_managers
        for manager in _known_plugin_managers():
            manager.unload()
        from hermes_logging import drain_log_queue
        drain_log_queue()
        await line.call_async(start, args, named, alone=True)  # ferrmes ends this program now

    async def serve():
        line.begin(asyncio.get_running_loop())
        line.send({"ready": True})  # ferrmes writes nothing before the first line from here
        await asyncio.get_running_loop().create_future()  # the end of ferrmes ends it

    os.register_at_fork(after_in_child=line.leave)
    threading.Thread(target=line.let_go, name="ferrmes-dropped", daemon=True).start()
    threading.Thread(target=receive, name="ferrmes", daemon=True).start()
    Changes(line, GatewayOs(pid, parent), ask, state).install()
    if start is None:
        asyncio.run(serve())
    else:
        import gateway
        gateway.run = sys.modules["gateway.run"] = GatewayRun(
            start_gateway, lambda: line.call("gateway.run:_gateway_runner_ref", (), {}))
        exec(start, {"__name__": "__main__"})
