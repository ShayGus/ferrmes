"""Things that copied code does beside the answer of a call. Hermes v1.0.8 passes the same checks.

    effects.py import     the files of the packages `agent` and `hermes_cli` do their work at the import
    effects.py scratch    the clean-up of the scratch folder runs in a process of its own
"""

import importlib
import os
import sys
import tempfile
import time
from collections.abc import Callable
from pathlib import Path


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

    sys.stdout.reconfigure(encoding="ascii")
    importlib.import_module("hermes_cli.colors")
    assert sys.stdout.encoding == "utf-8"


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


if __name__ == "__main__":
    {"import": at_the_import, "scratch": scratch}[sys.argv[1]]()
