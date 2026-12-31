# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""The variables of the environment. Hermes sets them before it imports its other modules and before its log is open: some
modules read a variable at their import, and the warnings are on stderr only.

`ferrmes_library` has to be imported before.
"""

import io
import logging
import os
import posix
import signal
import sys
import threading
from collections.abc import Callable
from contextlib import contextmanager, redirect_stderr
from pathlib import Path

from hermes_cli.env_loader import (
    _SPAWN_CREDENTIAL_KEYS, _dotenv_assignments, _home_runs_elsewhere, _resolve_dotenv_assignments,
    _sanitize_loaded_credentials)
from hermes_cli.managed_scope import get_managed_dir
from hermes_constants import get_hermes_home, is_launch_only_env_key

# They choose the way to a model, so a home with a `.env` takes them only from there. Hermes: _PROFILE_MANAGED_ENV_KEYS in
# hermes_cli/env_loader.py, with the names of `profile_env` in hermes_cli/left_core_migration/rows.py.
OF_THE_HOME = frozenset("""
    COPILOT_ACP_BASE_URL COPILOT_CLI_PATH HERMES_ACP_AUTH_METHOD HERMES_ACP_AUTO_APPROVE HERMES_COPILOT_ACP_ARGS
    HERMES_COPILOT_ACP_COMMAND
""".split())


# The name and the value of a variable. None removes it.
Change = Callable[[bytes, bytes | None], None]


def prepare(home: str | None, change: Change) -> None:
    """`home` is the new value of HERMES_HOME, when the command line names a profile. `change` waits for the threads of Rust
    that read a variable."""
    # `os.environ` calls the functions in `os`.
    os.putenv = posix.putenv = with_change(posix.putenv, 2, change)
    os.unsetenv = posix.unsetenv = with_change(posix.unsetenv, 1, change)
    if home is not None:
        os.environ["HERMES_HOME"] = home


@contextmanager
def default_sigint():
    """Let Python's KeyboardInterrupt handler run during package recovery, then hand SIGINT back to the host.

    Importing `signal` in the main thread installs `default_int_handler` when the parent left SIGINT at SIG_DFL,
    while respecting SIG_IGN (such as background `&`). Resetting to SIG_DFL afterward prevents `asyncio.Runner`
    from taking SIGINT away from Tokio's gateway signal handler later.
    """
    is_main = threading.current_thread() is threading.main_thread()
    had_default = is_main and signal.getsignal(signal.SIGINT) == signal.SIG_DFL
    if had_default:
        signal.signal(signal.SIGINT, signal.default_int_handler)
    try:
        yield
    finally:
        if is_main and signal.getsignal(signal.SIGINT) is signal.default_int_handler:
            signal.signal(signal.SIGINT, signal.SIG_DFL)


def start_packages(root: Path) -> None:
    import ferrmes_dependency_runtime

    with default_sigint():
        ferrmes_dependency_runtime.start(root)


def with_change(in_python: Callable, count: int, change: Change) -> Callable:
    """`in_python` with `change` in place of `setenv` or `unsetenv` of C."""

    def function(*given: object) -> None:
        try:
            texts = [os.fsencode(one) for one in given]
        except Exception:
            texts = []
        if len(texts) != count or not texts[0] or b"=" in texts[0] or b"\0" in b"".join(texts):
            return in_python(*given)  # It changes nothing and raises the error.
        sys.audit(f"os.{in_python.__name__}", *texts)
        return change(texts[0], *texts[1:] or [None])

    function.__name__ = in_python.__name__
    return function


def load_dotenv() -> None:
    """Puts the variables of `.env` into the environment, where plugins, hooks and their programs look for keys. The
    process has one environment, so it gets only those of the home that it started with.

    Hermes: load_hermes_dotenv in hermes_cli/env_loader.py.
    """
    home, of_the_administrator = get_hermes_home(), get_managed_dir()
    if not _home_runs_elsewhere(home):
        if (home / ".env").exists():
            for name in OF_THE_HOME - publish_dotenv(home / ".env"):
                os.environ.pop(name, None)
        if not os.environ.get("OP_SERVICE_ACCOUNT_TOKEN"):
            publish_dotenv(home / ".op.env", override=False)
    if of_the_administrator is not None:
        publish_dotenv(of_the_administrator / ".env")


def publish_dotenv(path: Path, override: bool = True) -> set[str]:
    """Returns the names in the file. Hermes: _load_dotenv_with_fallback in hermes_cli/env_loader.py."""
    if not path.exists():
        return set()
    values = _resolve_dotenv_assignments(_dotenv_assignments(path), os.environ, override=override)
    for name, value in values.items():
        if value is None or not override and name in os.environ:
            continue
        if is_launch_only_env_key(name):
            logging.getLogger("hermes_cli.env_loader").warning(
                "dotenv %s: ignoring launch-only key %s — only the launch environment may set it", path, name)
        elif name not in _SPAWN_CREDENTIAL_KEYS or not os.environ.get(name):
            os.environ[name] = value
    # The library is a copy of Hermes, and its warning names the command of Hermes.
    with redirect_stderr(io.StringIO()) as warnings:
        _sanitize_loaded_credentials()
    sys.stderr.write(warnings.getvalue().replace("`hermes setup`", "`ferrmes setup`"))
    return set(values)
