# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""The hooks of the gateway: a folder in `<home>/hooks` with HOOK.yaml and handler.py. `hooks.rs` calls these functions.

As in Hermes, they run in the main thread of Python, on one asyncio loop that lives as long as the gateway. A handler can
leave a task there that goes on after it.
"""

import asyncio
import concurrent.futures
import importlib.util
import json
import logging
import signal
import socket
import sys
import threading
from collections.abc import Callable, Coroutine
from contextlib import suppress
from pathlib import Path
from types import ModuleType

from ferrmes_library import HOME
from hermes_constants import get_hermes_home, hermes_home_key
from hermes_yaml import safe_load


def _skip(name: object, reason: str) -> None:
    """Hermes: gateway/hooks.py."""
    print(f"[hooks] Skipping {name}: {reason}", flush=True)


def _import_user_code(path: Path, module_name: str) -> ModuleType | None:
    """Hermes: hermes_cli/plugin_isolation.py."""
    spec = importlib.util.spec_from_file_location(module_name, path)
    if spec is None or spec.loader is None:
        return None
    module = importlib.util.module_from_spec(spec)
    # A dataclass and a type note of the handler look for their module here while it still loads.
    sys.modules[module_name] = module
    try:
        spec.loader.exec_module(module)
    except Exception:
        sys.modules.pop(module_name, None)
        raise
    return module


def _load_hook_dir(hook_dir: Path) -> tuple[object, object, Callable] | None:
    """The name, the events and the function of a hook. Without a result, the output has the reason.

    Hermes: gateway/hooks.py.
    """
    manifest_path, handler_path = hook_dir / "HOOK.yaml", hook_dir / "handler.py"
    if not manifest_path.exists() or not handler_path.exists():
        return None
    manifest = safe_load(manifest_path.read_text(encoding="utf-8-sig"))
    if not manifest or not isinstance(manifest, dict):
        return _skip(hook_dir.name, "invalid HOOK.yaml")
    hook_name = manifest.get("name", hook_dir.name)
    events = manifest.get("events", [])
    if not events:
        return _skip(hook_name, "no events declared")
    module = _import_user_code(handler_path, f"hermes_hook_{hook_name}")
    if module is None:
        return _skip(hook_name, "could not load handler.py")
    handle_fn = getattr(module, "handle", None)
    if handle_fn is None:
        return _skip(hook_name, "no 'handle' function found")
    return hook_name, events, handle_fn


class HookRegistry:
    """The hooks of one home. Hermes: gateway/hooks.py."""

    def __init__(self):
        self.handlers: dict[object, list[Callable]] = {}
        self.count = 0

    def discover_and_load(self) -> None:
        hooks_dir = get_hermes_home() / "hooks"
        if not hooks_dir.exists():
            return
        for hook_dir in sorted(hooks_dir.iterdir()):
            if not hook_dir.is_dir():
                continue
            try:
                loaded = _load_hook_dir(hook_dir)
            except Exception as e:
                print(f"[hooks] Error loading hook {hook_dir.name}: {e}", flush=True)
                continue
            if loaded is None:
                continue
            hook_name, events, handle_fn = loaded
            # Not in the `try`: in Hermes, events that are no list end the gateway.
            for event in events:
                self.handlers.setdefault(event, []).append(handle_fn)
            self.count += 1
            print(f"[hooks] Loaded hook '{hook_name}' for events: {events}", flush=True)

    def _resolve_handlers(self, event_type: str) -> list[Callable]:
        """First the exact name, then `<base>:*`. The base alone, such as `agent`, does not get `agent:start`."""
        handlers = list(self.handlers.get(event_type, []))
        if ":" in event_type:
            handlers.extend(self.handlers.get(f"{event_type.split(':')[0]}:*", []))
        return handlers

    async def emit(self, event_type: str, context: dict) -> None:
        await self.emit_collect(event_type, context)

    async def emit_collect(self, event_type: str, context: dict) -> list[object]:
        results: list[object] = []
        for fn in self._resolve_handlers(event_type):
            try:
                result = fn(event_type, context)
                if asyncio.iscoroutine(result):
                    result = await result
                if result is not None:
                    results.append(result)
            except Exception as e:
                print(f"[hooks] Error in handler for '{event_type}': {e}", flush=True)
        return results


# The hooks of each home. A home gets its entry with its first event. Only the thread of the loop uses it.
_BY_HOME: dict[str, HookRegistry] = {}


def _active() -> HookRegistry:
    """The hooks of the profile that the call is for. Hermes: ProfileHookRegistries in gateway/hooks.py."""
    key = hermes_home_key(get_hermes_home())
    registry = _BY_HOME.get(key)
    if registry is None:
        registry = HookRegistry()
        registry.discover_and_load()
        _BY_HOME[key] = registry
    return registry


async def _load() -> int:
    return _active().count


async def _emit(event_type: str, context: dict) -> bool:
    await _active().emit(event_type, context)
    return True


async def _emit_collect(event_type: str, context: dict) -> list[object]:
    return await _active().emit_collect(event_type, context)


# Made before the loop runs, because a call can come from another thread at any time.
_RUNNER = asyncio.Runner()
_LOOP = _RUNNER.get_loop()
_ASKED_TO_END = asyncio.Event()
_BEGAN, _ENDED = threading.Event(), threading.Event()
_CLOSING = threading.Event()
_CALLS: set[asyncio.Task] = set()


class _GateSelector:
    """Observes when the event loop is idle in select() versus running hook code.

    Hermes serves clients and signals on this same event loop, so while a hook callback
    or task blocks the loop without awaiting, clients and signals wait for the next turn.
    """

    def __init__(self, inner: object, on_state: Callable[[int], None]):
        self._inner = inner
        self._on_state = on_state

    def select(self, timeout: float | None = None):
        if timeout != 0:
            self._on_state(0)
        try:
            return self._inner.select(timeout)
        finally:
            self._on_state(1)

    def __getattr__(self, name: str) -> object:
        return getattr(self._inner, name)


def run(
    on_signal: Callable[[int], None],
    on_state: Callable[[int], None] | None = None,
) -> tuple[int, bool] | None:
    """Runs the loop until `end`, or until a handler or one of its tasks ends the program. Then it gives the exit code,
    and whether it was a KeyboardInterrupt. Only the main thread of Python can call it.

    `on_state`, when given, receives 0 when the loop enters an idle wait, 1 when it leaves it to run callbacks, and 2
    when the loop has closed.

    Hermes: run_gateway in hermes_cli/gateway.py, for the exit codes.
    """
    _BEGAN.set()
    if on_state is not None:
        on_state(1)
        _LOOP._selector = _GateSelector(_LOOP._selector, on_state)
    try:
        with _RUNNER:
            try:
                _RUNNER.run(_wait_for_the_end(on_signal))
            finally:
                _CLOSING.set()
    except (KeyboardInterrupt, SystemExit) as error:
        return exit_of(error)
    finally:
        _ENDED.set()
        if on_state is not None:
            on_state(2)
    return None


def take_turn(callback: Callable[[], None]) -> None:
    """Runs `callback` on the hook loop's next turn, or at once when the loop is not running."""
    if not _BEGAN.is_set() or _ENDED.is_set() or _LOOP.is_closed():
        callback()
        return
    try:
        _LOOP.call_soon_threadsafe(callback)
    except RuntimeError:
        callback()


def exit_of(error: BaseException) -> tuple[int, bool] | None:
    """The exit code of a program that this error ends, and whether it is a KeyboardInterrupt. None: it is an error like
    all others, and Python prints it. A number that `os._exit` of Hermes cannot take is such an error too."""
    if isinstance(error, KeyboardInterrupt):
        return 0, True
    if not isinstance(error, SystemExit):
        return None
    code = 0 if error.code is None else error.code if isinstance(error.code, int) else 1
    if not -2**31 <= code < 2**31:
        failure = OverflowError("Python int too large to convert to C int")
        failure.__context__ = error
        raise failure
    return code & 0xFF, False


async def _wait_for_the_end(on_signal: Callable[[int], None]) -> None:
    # `signal.signal` in a handler takes the signal away from Rust. Python then writes its number here, the loop wakes up
    # and runs the function of the handler, and Rust hears of the signal too.
    ours, of_python = socket.socketpair()
    with ours, of_python:
        ours.setblocking(False)
        of_python.setblocking(False)
        signal.set_wakeup_fd(of_python.fileno(), warn_on_full_buffer=False)

        def tell() -> None:
            with suppress(BlockingIOError):
                for number in ours.recv(4096):
                    on_signal(number)

        _LOOP.add_reader(ours, tell)
        try:
            await _ASKED_TO_END.wait()
            while _CALLS:
                await asyncio.wait(_CALLS)
        finally:
            _LOOP.remove_reader(ours)
            signal.set_wakeup_fd(-1)


def end_with(error: BaseException) -> None:
    """Ends the program as this KeyboardInterrupt or SystemExit does in a task of the loop."""
    with suppress(RuntimeError):  # a handler has ended the loop already
        _LOOP.call_soon_threadsafe(_raise, error)


def _raise(error: BaseException) -> None:
    raise error


def fail_connection(error: BaseException, number: int) -> None:
    """Does what asyncio does with an error in the task of a connection. `number` is the one of its socket."""
    if isinstance(error, asyncio.CancelledError):
        return
    logging.getLogger("asyncio").error(
        "Unhandled exception in client_connected_cb\ntransport: <_SelectorSocketTransport closed fd=%d>", number,
        exc_info=error)
    if isinstance(error, KeyboardInterrupt | SystemExit):
        end_with(error)


def end() -> None:
    """Waits for the calls that run now, and stops the other tasks of the handlers. No call begins after this one."""
    if not _BEGAN.is_set():
        return
    with suppress(RuntimeError):  # a handler has ended the loop already
        _LOOP.call_soon_threadsafe(_ASKED_TO_END.set)
    _ENDED.wait()


def _call(home: str, function: Callable[..., Coroutine], *arguments: object) -> object:
    """Runs the function on the loop for this home, from another thread. Gives None when the loop ends."""

    async def work() -> object:
        if _ASKED_TO_END.is_set() or _CLOSING.is_set():
            return None
        HOME.set(home)
        task = asyncio.current_task()
        _CALLS.add(task)
        try:
            return await function(*arguments)
        except asyncio.CancelledError as error:
            if _CLOSING.is_set():
                raise
            # A handler waited for a task of its own that somebody cancelled. In Hermes, this ends the gateway. As the
            # error of this task, it would only say that the call is cancelled.
            failures.append(error)
            return None
        finally:
            _CALLS.discard(task)

    failures: list[asyncio.CancelledError] = []
    call = work()
    try:
        result = asyncio.run_coroutine_threadsafe(call, _LOOP).result()
        if failures:
            raise failures[0]
        return result
    except concurrent.futures.CancelledError:
        return None
    except RuntimeError:
        if not _LOOP.is_closed():
            raise
        call.close()
        return None


def check_hooks_path(home: str) -> None:
    """Validate the hooks path when home initialization would find a file there."""
    from hermes_cli.config_home import HomeInitializationError, _ensure_directory

    path = Path(home)
    token = HOME.set(home)
    try:
        _ensure_directory(path / "hooks", create=True, secure=True, home=path)
    except HomeInitializationError as error:
        # Hermes: config_load_issue and print_config_warnings. The CLI prints this before the gateway banner.
        print("\033[33m⚠ Config issues detected in config.yaml:\033[0m\n"
              f"  \033[31m✗\033[0m ferrmes storage is unavailable: {error}\n"
              "  \033[2mRun 'hermes doctor' for fix suggestions.\033[0m\n", file=sys.stderr, flush=True)
        raise
    finally:
        HOME.reset(token)


def load(home: str) -> int | None:
    """Loads the hooks of the home, unless they are there. Gives their number."""
    try:
        return _call(home, _load)
    except NotADirectoryError as error:
        # The gateway in Hermes loads on the main loop. Its traceback has no executor or bridge frames.
        trace = error.__traceback__
        while trace is not None and trace.tb_frame.f_code != _active.__code__:
            trace = trace.tb_next
        if trace is not None:
            error.__traceback__ = trace
        raise


def emit(home: str, event_type: str, context: str) -> bool:
    """`context` is JSON. All handlers of an event get the same object, as in Hermes."""
    return bool(_call(home, _emit, event_type, json.loads(context)))


def emit_collect(home: str, event_type: str, context: str) -> str:
    """`context` is JSON. Returns JSON array of dict/JSON-serializable handler results."""
    results = _call(home, _emit_collect, event_type, json.loads(context))
    if not isinstance(results, list):
        return "[]"
    serializable = []
    for item in results:
        if isinstance(item, dict):
            try:
                json.dumps(item)
                serializable.append(item)
            except (TypeError, ValueError):
                pass
    return json.dumps(serializable)
