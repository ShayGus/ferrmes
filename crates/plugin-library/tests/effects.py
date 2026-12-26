"""Things that copied code does beside the answer of a call. Hermes v1.0.8 passes the same checks.

    effects.py import     the files of the packages `agent` and `hermes_cli` do their work at the import
    effects.py scratch    the clean-up of the scratch folder runs in a process of its own
    effects.py home       an empty home of a profile is no home
"""

import importlib
import os
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path
from typing import TextIO


class OldStream:
    """A stream that Python cannot change in place."""

    encoding = "latin-1"

    def __init__(self, file: TextIO):
        self.fileno = file.fileno


def at_the_import() -> None:
    importlib.import_module("agent.retry_utils")
    assert "jiter.jiter" in sys.modules
    preload = importlib.import_module("agent.jiter_preload")
    assert preload._JITER_PRELOADED is True

    preload._JITER_PRELOADED = False
    sys.modules["jiter.jiter"] = None  # now its import fails
    assert preload.preload_jiter_native_extension() is False
    assert preload._JITER_PRELOADED is False
    assert isinstance(preload._JITER_PRELOAD_ERROR, ModuleNotFoundError)

    streams, variables = (sys.stdout, sys.stderr), dict(os.environ)
    for stream in streams:
        stream.reconfigure(encoding="latin-1")
    package = importlib.import_module("hermes_cli")
    assert package._stdio_repaired is True
    assert package._ensure_utf8() is False  # now both are good
    assert (sys.stdout, sys.stderr) == streams
    assert [stream.encoding for stream in streams] == ["utf-8"] * 2
    assert dict(os.environ) == variables

    with open("text", "w", encoding="latin-1") as file:
        sys.stdout, sys.stderr = old = OldStream(file), OldStream(file)
        repaired = package._ensure_utf8()
        new = sys.stdout, sys.stderr
        sys.stdout, sys.stderr = streams
        assert repaired is True and not set(new) & set(old)
        for stream in new:
            stream.write("\u2624")
            stream.flush()
    assert Path("text").read_bytes() == "\u2624\u2624".encode()


def wait_until(is_done: Callable[[], bool], what: str) -> None:
    end = time.monotonic() + 60
    while not is_done():
        assert time.monotonic() < end, what
        time.sleep(0.05)


def scratch() -> None:
    import psutil
    from hermes_constants import get_scratch_dir, prune_scratch_dir_if_due

    # While the program starts, it gives the other process away. Later it waits for it. No ended process stays.
    for running_service in (False, True):
        folder = get_scratch_dir(Path(tempfile.mkdtemp(dir=".")).resolve(), prune=False)
        old, new = folder / "old", folder / "new"
        for entry in (old, new):
            entry.mkdir()
            (entry / "text").touch()
        for path in (old / "text", old):
            os.utime(path, (time.time() - 30 * 3600,) * 2)
        assert prune_scratch_dir_if_due(folder, running_service=running_service)
        wait_until(lambda: not old.exists(), "the old folder is still there")
        wait_until(lambda: not psutil.Process().children(), "an ended process is still there")
        assert new.exists()
        assert not prune_scratch_dir_if_due(folder, running_service=running_service)  # one time in an hour


def empty_home() -> None:
    try:
        from ferrmes_library import HOME
        set_home = HOME.set
    except ModuleNotFoundError:
        from hermes_constants import set_hermes_home_override as set_home
    from agent.secret_scope import override_names_routed_home
    from hermes_cli.profiles import current_profile_name
    from hermes_constants import get_hermes_home_override

    os.environ["HERMES_PROFILE_NAME"] = "worker"
    set_home("")
    assert get_hermes_home_override() is None
    assert current_profile_name() == "worker"
    assert not override_names_routed_home()


if __name__ == "__main__":
    {"import": at_the_import, "scratch": scratch, "home": empty_home}[sys.argv[1]]()
