# The script for the answers of Hermes and the test of ferrmes put this text after `life.py`, before the code of each plugin
# in `calls.json`. A step in that file can call a function that is here.
import asyncio
import contextvars
import datetime
import functools
import os
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor


def plain(value):
    """JSON for an answer of a plugin."""
    if value is None or isinstance(value, bool | int | float | str):
        return value if value == value else "nan"
    if isinstance(value, dict):
        return {str(name): plain(one) for name, one in value.items()}
    if isinstance(value, list | tuple):
        return [plain(one) for one in value]
    return f"{type(value).__name__}: {value}"


# The functions for the `ctx` of a plugin.


def give_ctx(ctx):
    """Puts the `ctx` in an event. A step with this event can use it later, also for another home."""
    ctx.register_hook("pre_gateway_dispatch", lambda event: setattr(event, ctx.manifest.name, ctx))


def use(plugin, name, *arguments, event):
    value = getattr(vars(event)[plugin], name)
    return value(*arguments) if callable(value) else value


def inventory(plugin, event):
    return [[one.key, one.name, one.version, one.kind, one.enabled] for one in use(plugin, "inventory", event=event).plugins]


def set_a_value_of_python(plugin, key, event):
    values = {"tuple": (1, "a"), "path": Path("x"), "class": Path, "same": [["a"]] * 2,
              "nan": float("nan"), "date": datetime.date(2026, 1, 2)}
    use(plugin, "set_config", key, values[key], event=event)
    return use(plugin, "get_config", key, event=event)


def change_what_it_got(plugin, key, event):
    """A plugin reads a list, changes it, and does not write it. The next one that reads it gets the same list."""
    value = use(plugin, "get_config", key, event=event)
    value.append("changed")
    return use(plugin, "get_config", key, event=event)


def save_from_eight_threads(plugin, name, event):
    save = vars(event)[plugin].set_config
    with ThreadPoolExecutor(8) as pool:
        for one in [pool.submit(contextvars.copy_context().run, save, f"{name}.n{number}", number) for number in range(24)]:
            one.result()
    return sorted(use(plugin, "get_config", name, event=event).items())


def save_from_two_processes(plugin, name, event):
    """Two processes have only the lock of the file between them, and no lock in the memory."""
    code = """
import sys
plugin, name, start, *sys.path = sys.argv[1:]
from hermes_cli.plugins_state import save_plugin_setting
for number in range(int(start), int(start) + 20):
    save_plugin_setting(plugin, (name, f"n{number}"), number)
"""
    variables = os.environ | {"HERMES_HOME": str(get_hermes_home())}
    processes = [subprocess.Popen([sys.executable, "-c", code, plugin, name, start, *sys.path], env=variables)
                 for start in ("0", "20")]
    assert [process.wait() for process in processes] == [0, 0]
    return sorted(use(plugin, "get_config", name, event=event).items())


# The functions for hooks.


def load_again():
    from hermes_cli.plugins import discover_plugins

    discover_plugins(force=True)


def functions_of(hook):
    from hermes_cli.plugins import iter_hook_callbacks

    return [getattr(function, "__name__", str(function)) for function in iter_hook_callbacks(hook)]


def limit():
    from hermes_cli.plugins import _resolve_hook_callback_timeout

    return str(_resolve_hook_callback_timeout())


def call_from_here(hook):
    """The function can compare its thread with the one of the caller."""
    from hermes_cli.plugins import invoke_hook

    return invoke_hook(hook, caller=threading.get_ident())


def call_inside_a_loop(hook, seconds=None):
    """`seconds` is how long the caller waits for a function with `async def`."""
    from hermes_cli import plugins_dispatch
    from hermes_cli.plugins import invoke_hook

    async def main():
        return invoke_hook(hook)

    before = plugins_dispatch._PLUGIN_COMMAND_AWAIT_TIMEOUT_SECS
    plugins_dispatch._PLUGIN_COMMAND_AWAIT_TIMEOUT_SECS = seconds or before
    try:
        return asyncio.run(main())
    finally:
        plugins_dispatch._PLUGIN_COMMAND_AWAIT_TIMEOUT_SECS = before


def calls_at_the_same_time(hook, *calls):
    """Each call begins when the function of the one before runs, or when that call has ended. Then the functions go on."""
    from hermes_cli.plugins import _delivery_manager, invoke_hook

    running, answers = _delivery_manager()._hook_running_callbacks, [None] * len(calls)

    def call(number, values):
        answers[number] = invoke_hook(hook, **values)

    threads = []
    for number, values in enumerate(calls):
        before = len(running)
        threads.append(threading.Thread(target=contextvars.copy_context().run, args=(call, number, values)))
        threads[-1].start()
        until(lambda: len(running) > before or not threads[-1].is_alive())
    (get_hermes_home() / "go").touch()
    for thread in threads:
        thread.join()
    (get_hermes_home() / "go").unlink()
    return answers


def call_without_threads(hook):
    """The system has no thread for the function."""
    from hermes_cli.plugins import invoke_hook

    def start(thread):
        raise RuntimeError("can't start new thread")

    before, threading.Thread.start = threading.Thread.start, start
    try:
        return invoke_hook(hook)
    finally:
        threading.Thread.start = before


def call_that_ends_with_the_time(hook):
    """The function ends after the time is over, and before the loader notes that."""
    from hermes_cli import plugins_dispatch
    from hermes_cli.plugins import invoke_hook

    class Event(threading.Event):
        def wait(self, timeout=None):
            super().wait(30)
            return False

    class Threading:
        def __getattr__(self, name):
            return Event if name == "Event" else getattr(threading, name)

    plugins_dispatch.threading = Threading()
    try:
        return invoke_hook(hook)
    finally:
        plugins_dispatch.threading = threading


def pause_after_a_timeout(seconds):
    from hermes_cli.plugins import _delivery_manager

    _delivery_manager()._hook_timeout_suppression_seconds = seconds


def wait_for_go():
    until((get_hermes_home() / "go").exists)


def let_all_go_on():
    """Lets the functions go on that took too long, and waits until the loader knows that they ended."""
    from hermes_cli.plugins import _delivery_manager

    (get_hermes_home() / "go").touch()
    until(lambda: not _delivery_manager()._hook_running_callbacks)
    (get_hermes_home() / "go").unlink()


def until(is_so):
    end = time.monotonic() + 30
    while not is_so():
        assert time.monotonic() < end, "it took too long"
        time.sleep(0.005)


# The functions for middleware.


def change_a_request(request, **context):
    from hermes_cli.middleware import apply_llm_request_middleware

    result = apply_llm_request_middleware(request, **context)
    return vars(result) | {"is the same": result.payload is request, "the first": request}


def change_arguments(args, **context):
    from hermes_cli.middleware import middleware_payload
    from hermes_cli.plugins import invoke_middleware

    values = middleware_payload(tool_name="read_file", args=args, original_args=args, **context)
    return {"answers": invoke_middleware("tool_request", _payload_key="args", **values), "the first": args}


def call_middleware(kind, **values):
    from hermes_cli.plugins import invoke_middleware

    return invoke_middleware(kind, **values)


def run_a_tool(args, answer="the answer", error=None, **context):
    from hermes_cli.middleware import run_tool_execution_middleware

    def tool(given):
        say("the tool", given)
        if error:
            raise ValueError(error)
        return answer

    return run_tool_execution_middleware("read_file", args, tool, **context)


def call_inside_a_call(hook, invoke_hook=None, **values):
    """The tool behind the middleware calls a hook of the same turn. The test of ferrmes does it from Rust."""
    from hermes_cli import plugins
    from hermes_cli.middleware import run_tool_execution_middleware

    invoke_hook = invoke_hook or plugins.invoke_hook
    return run_tool_execution_middleware("read_file", {}, lambda given: invoke_hook(hook, **values))


