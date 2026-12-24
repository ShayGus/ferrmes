"""The layer between the original Hermes tests and the Rust code: it turns the Python code under test off.

While it is on, Python code in the files of `SCOPE` does not run. Each call to it goes to the Rust program (see
`hkit_bridge.py`). Rust answers the call, or says that the function is not ported, and then the call fails.
`hkit_pytest.py` turns the layer on for each test, and `hkit_switch.py` for the Python programs that a test starts.

With `HKIT_MIXED=1` the functions that Rust does not have stay in Python, as in the running gateway. Then a test shows
that the Rust functions do the same as the Python ones, but not that the whole part is ported.

Python still runs:
- while a module is imported: constants, tables, class definitions, and records that only hold data,
- in the automatic fixtures and hooks of the conftest.py files of Hermes, and in `tests/_fixtures`. They clean up
  between two tests, and they guard the computer against the tests.
"""
import ast
import functools
import sys
# Some tests replace functions of the standard library. These names keep the real ones.
from io import open
from signal import SIGRTMAX, pthread_kill, signal
from threading import Timer, main_thread
from unittest.mock import NonCallableMock

from ferrmes_rules import Rules
import hkit_replaced
from hkit_bridge import BRIDGE, NEEDS_ACCOUNTS, NotPorted, write_accounts
from hkit_source import ROOT, source_path

SCOPE = tuple(ROOT + part for part in (
    "gateway/", "tui_gateway/", "plugins/platforms/", "hermes_startup_watchdog.py", "process_identity.py",
    "hermes_cli/gateway", "hermes_cli/subcommands/gateway.py", "hermes_cli/web_server_gateway.py",
    "persistence", "hermes_state", "session_", "storage_", "sqlite_support.py", "lineage_adoption.py"))
NEVER = (ROOT + "tests/", ROOT + "hermes_bootstrap.py")  # the second one prepares each Python process
MONITOR, EVENT = sys.monitoring, sys.monitoring.events
TOOL = 4
STOP = SIGRTMAX  # Hermes and its tests do not use it
IMPORT = "<frozen importlib._bootstrap>"
GUARDS = ROOT + "tests/_fixtures/"


mode = ""  # the first line of the log: "", "all code" to count all code of Hermes, or "mixed"
timer = Timer(0, None)
ported = {}  # for each function that Rust has: its Python code, and the code that calls Rust


def install():
    MONITOR.use_tool_id(TOOL, "hkit")
    MONITOR.register_callback(TOOL, EVENT.PY_START, on_start)
    MONITOR.register_callback(TOOL, EVENT.PY_RETURN, on_import)
    MONITOR.set_events(TOOL, EVENT.PY_START)
    signal(STOP, on_stop)
    BRIDGE.start(TestRules)  # now, because some tests forbid network calls later


def remove():
    MONITOR.free_tool_id(TOOL)


def turn_on(log):
    """`log` gets one line for each call, also from the programs that the test starts."""
    global mode
    with open(log) as file:
        new = file.readline().removesuffix("\n")
    if mode != new:
        mode = new
        MONITOR.restart_events()
    for name, (function, *_) in [*BRIDGE.rules.python.items()]:  # another thread can import a file now
        if BRIDGE.rules.table[name]["alone"]:
            hkit_replaced.parts(function)  # now, because the test can change them
    BRIDGE.log = log
    for function, (_, rust) in [*ported.items()]:
        function.__code__ = rust


def turn_off():
    timer.cancel()
    BRIDGE.log = None
    for function, (python, _) in [*ported.items()]:
        function.__code__ = python


def on_start(code, _):
    path = source_path(code.co_filename)
    if not path.startswith(ROOT) or path.startswith(NEVER):
        return MONITOR.DISABLE
    if code.co_name == "<module>":
        MONITOR.set_local_events(TOOL, code, EVENT.PY_RETURN)
        return MONITOR.DISABLE
    if mode == "mixed" or mode != "all code" and not path.startswith(SCOPE):
        return MONITOR.DISABLE
    if BRIDGE.log is None or is_definition(code) or is_preparation(sys._getframe(1)):
        return None
    name = f"{module_of(code)}:{code.co_qualname.replace('.<locals>', '')}"
    BRIDGE.write_log("-", name)  # Rust does not have it, or the function would have a new body
    stop_soon(name)
    raise NotPorted(name, pytrace=False)


def on_import(code, _offset, _value):
    """Finds the functions of the new module that Rust has. While the layer is on, they only call Rust."""
    content = sys._getframe(1).f_globals
    if module_of(code) == "tui_gateway.method_ctx":
        follow_copies(content)
    new = BRIDGE.rules.install(module_of(code), content)
    ported.update((function, (python, rust)) for function, python, rust in new)
    hkit_replaced.originals.update((function, python) for function, python, _ in new)
    if module := sys.modules.get(module_of(code)):
        hkit_replaced.remember(module)
    if not BRIDGE.log:
        for function, python, _ in new:
            function.__code__ = python


def follow_copies(content):
    """The older terminal server uses copies of the functions of its other files, and makes them while the layer is off.
    Without this function, a copy would keep its Python code in each test."""
    rebind = content["rebind"]

    @functools.wraps(rebind)
    def and_remember(function, *args, **named):
        copy = rebind(function, *args, **named)
        if codes := ported.get(function):
            ported[copy] = codes
            hkit_replaced.originals[copy] = codes[0]
        return copy

    content["rebind"] = and_remember


class TestRules(Rules):
    def install(self, module, content):
        """A test can have a mock in place of a library, or take it away. A class of Hermes that comes from it is no class then,
        or it is not there."""
        names = self.of_modules.get(module, ())
        first = lambda name: name.partition(":")[2].partition(".")[0]
        is_away = content.get("DISCORD_AVAILABLE", True) is False
        here = [name for name in names if not isinstance(content.get(first(name)), NonCallableMock) and not (is_away and first(name) not in content)]
        self.of_modules[module] = here
        try:
            return super().install(module, content)
        finally:
            self.of_modules[module] = names

    def ask(self, name, args, home):
        return self.not_in_rust(name, args, home) if self.is_replaced(name) else super().ask(name, args, home)

    async def ask_async(self, name, args, home):
        return await (self.not_in_rust(name, args, home) if self.is_replaced(name) else super().ask_async(name, args, home))

    async def ask_in_step(self, name, args, home):
        return await (self.not_in_rust(name, args, home) if self.is_replaced(name) else super().ask_in_step(name, args, home))

    def steps(self, name, args, home):
        return self.not_in_rust(name, args, home) if self.is_replaced(name) else super().steps(name, args, home)

    def async_steps(self, name, args, home):
        return self.not_in_rust(name, args, home) if self.is_replaced(name) else super().async_steps(name, args, home)

    def is_replaced(self, name):
        """Whether the test put something else in the place of a part of this function. Rust does not see that."""
        if not self.table[name]["alone"]:
            return False
        module = name.partition(":")[0]
        needs = {module * need.startswith(":") + need.removesuffix("()") for need in self.table[name]["needs"]}
        if not hkit_replaced.is_replaced(self.python[name][0], needs):
            return False
        if not is_preparation(sys._getframe(1)):
            BRIDGE.write_log("=" if mode == "mixed" else "-", name)
        return True

    def _start(self, name, args, values, way):
        if name in NEEDS_ACCOUNTS:
            write_accounts(BRIDGE.accounts.name, args["node"])
        return super()._start(name, args, values, way)

    def _end(self, name, args, values, message):
        if not is_preparation(sys._getframe(1)):
            BRIDGE.write_log(("=" if mode == "mixed" else "-") if "python" in message else "+", name)
        return super()._end(name, args, values, message)

    def not_in_rust(self, name, args, home):
        if mode == "mixed":
            return super().not_in_rust(name, args, home)
        stop_soon(name)
        raise NotPorted(name, pytrace=False)

    def has_definition(self, name, value):
        """Whether Rust has this definition with the same value."""
        if name not in self.table:
            BRIDGE.write_log("-", name)
            return False
        return self.ask(name, {}, {}) == value


def stop_soon(name, seconds=1):
    """The test has failed. Some tests hide the error and then wait without end, so stop the test after a second."""
    global timer
    timer.cancel()
    main = main_thread().ident
    timer = Timer(seconds, lambda: pthread_kill(main, STOP))
    timer.daemon, timer.name = True, name
    timer.start()


def on_stop(_signal, frame):
    if BRIDGE.log is None:
        return
    stop_soon(timer.name, 5)  # the test can clean up first
    runner = sys.modules.get("_pytest.runner")  # a program that the test started does not have it
    while runner and frame and frame.f_code is not runner.CallInfo.from_call.__func__.__code__:
        frame = frame.f_back
    if frame:  # else pytest itself runs now, and not a part of the test
        raise NotPorted(timer.name, pytrace=False)


def is_definition(code):
    """The body of a class (the only code without a namespace of its own), an annotation, or a lazy import."""
    return not code.co_flags & 0x02 or code.co_name == "__annotate__" or code.co_qualname == "__getattr__"


def is_preparation(frame):
    """Whether the call comes from an import, or from the parts of the Hermes test setup that run for each test."""
    while frame:
        path = source_path(frame.f_code.co_filename)
        if frame.f_code.co_filename == IMPORT or path.startswith(GUARDS) \
                or path.endswith("/conftest.py") and frame.f_code.co_name in automatic(path):
            return True
        frame = frame.f_back
    return False


@functools.cache
def automatic(path):
    """The names of the automatic fixtures and of the hooks in a conftest.py."""
    with open(path) as file:
        nodes = [n for n in ast.walk(ast.parse(file.read())) if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef))]
    return {node.name for node in nodes if node.name.startswith("pytest_")
            or any("autouse=True" in ast.unparse(line) for line in node.decorator_list)}


def module_of(code):
    return source_path(code.co_filename).removeprefix(ROOT).removesuffix(".py").removesuffix("/__init__").replace("/", ".")
