"""The layer between the original Hermes tests and the Rust code: it turns the Python code under test off.

While it is on, Python code in the files of `SCOPE` does not run. Each call to it goes to the Rust program (see
`hkit_bridge.py`). Rust answers the call, or says that the function is not ported, and then the call fails.
`hkit_pytest.py` turns the layer on for each test, and `hkit_switch.py` for the Python programs that a test starts.

Python still runs:
- while a module is imported: constants, tables, class definitions, and records that only hold data,
- in the automatic fixtures and hooks of the conftest.py files of Hermes, and in `tests/_fixtures`. They clean up
  between two tests, and they guard the computer against the tests.
"""
import ast
import functools
import inspect
import sys
# Some tests replace functions of the standard library. These names keep the real ones.
from io import open
from signal import SIGRTMAX, pthread_kill, signal
from threading import Timer, main_thread

from hkit_bridge import BRIDGE, NotPorted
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


everything = False  # whether all code of Hermes counts, not only `SCOPE`
timer = Timer(0, None)
ported = []  # for each function that Rust has: the function, its Python code, and the code that calls Rust


def install():
    MONITOR.use_tool_id(TOOL, "hkit")
    MONITOR.register_callback(TOOL, EVENT.PY_START, on_start)
    MONITOR.register_callback(TOOL, EVENT.PY_RETURN, on_import)
    MONITOR.set_events(TOOL, EVENT.PY_START)
    signal(STOP, on_stop)
    BRIDGE.ported()  # starts the Rust program now, because some tests forbid network calls later


def remove():
    MONITOR.free_tool_id(TOOL)


def turn_on(log):
    """`log` gets one line for each call, also from the programs that the test starts."""
    global everything
    with open(log) as file:
        all_code = file.readline() == "all code\n"
    if everything != all_code:
        everything = all_code
        MONITOR.restart_events()
    BRIDGE.log = log
    for function, _, rust in ported:
        function.__code__ = rust


def turn_off():
    timer.cancel()
    BRIDGE.log = None
    for function, python, _ in ported:
        function.__code__ = python


def on_start(code, _):
    path = source_path(code.co_filename)
    if not path.startswith(ROOT) or path.startswith(NEVER):
        return MONITOR.DISABLE
    if code.co_name == "<module>":
        MONITOR.set_local_events(TOOL, code, EVENT.PY_RETURN)
        return MONITOR.DISABLE
    if not everything and not path.startswith(SCOPE):
        return MONITOR.DISABLE
    if BRIDGE.log is None or is_definition(code) or is_preparation(sys._getframe(1)):
        return None
    name = f"{module_of(code)}:{code.co_qualname.replace('.<locals>', '')}"
    BRIDGE.ask(name, {})  # Rust does not have it, or the function would have a new body
    stop_soon(name)
    raise NotPorted(name, pytrace=False)


def on_import(code, _offset, _value):
    """Finds the functions of the new module that Rust has. While the layer is on, they only call Rust."""
    content = sys._getframe(1).f_globals
    for name in BRIDGE.ported():
        module, _, path = name.partition(":")
        if module == module_of(code):
            first, *rest = path.split(".")
            target = functools.reduce(getattr, rest, content[first])
            # A classmethod is bound here. Its underlying function owns the code
            # and its signature still includes the class passed by Python.
            function = inspect.unwrap(target.__func__ if inspect.ismethod(target) else target)
            ported.append((function, function.__code__, new_body(function, name)))
            if BRIDGE.log:
                function.__code__ = ported[-1][2]


def new_body(function, name):
    signature = inspect.signature(function)
    plain = [p.replace(default=p.empty, annotation=p.empty) for p in signature.parameters.values()]
    start = "async def" if inspect.iscoroutinefunction(function) else "def"
    source = f"""
{start} body{signature.replace(parameters=plain, return_annotation=signature.empty)}:
    args = locals()
    from hkit_layer import call_rust
    return call_rust({name!r}, args)
"""
    names = {}
    exec(compile(source, "<hkit>", "exec"), names)
    return names["body"].__code__


def call_rust(name, args):
    try:
        return BRIDGE.call(name, args, by_test=not is_preparation(sys._getframe(2)))
    except NotPorted:  # Rust has the function, but not for these arguments
        stop_soon(name)
        raise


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
