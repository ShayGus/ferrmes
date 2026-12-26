"""Run each Hermes reference command in an offline, disk-backed home."""
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time


SCRATCH = Path(__file__).resolve().parents[1] / "target" / "channel-kit" / "tmp"


def wait_for_group(process, seconds):
    """Wait for the process group to vanish, reaping its leader as we go."""
    deadline = time.monotonic() + seconds
    while True:
        process.poll()
        try:
            os.killpg(process.pid, 0)
        except ProcessLookupError:
            return True
        if time.monotonic() >= deadline:
            return False
        time.sleep(0.01)


def stop_group(process):
    """Stop descendants even when the CLI has already exited."""
    try:
        os.killpg(process.pid, signal.SIGTERM)
        if not wait_for_group(process, 1):
            os.killpg(process.pid, signal.SIGKILL)
            if not wait_for_group(process, 5):
                raise RuntimeError(f"Hermes process group {process.pid} did not exit")
    except ProcessLookupError:
        pass
    finally:
        process.wait()


def terminated(signum, _frame):
    # Run the same finally/cleanup path on a cancelled recording.
    raise SystemExit(128 + signum)


class Recording:
    """Own a command's home until the last member of its process group exits."""

    def __init__(self, prefix):
        self.prefix = prefix
        self.keep = False

    def __enter__(self):
        SCRATCH.mkdir(parents=True, mode=0o700, exist_ok=True)
        self.home = Path(tempfile.mkdtemp(prefix=self.prefix, dir=SCRATCH))
        return self

    def __exit__(self, *_):
        if not self.keep:
            shutil.rmtree(self.home)

    def run(self, cwd, args, *, timeout, extra=None):
        # Hermes can give the plugin installer its own session. Disable that
        # path before Python starts, even when the caller has it enabled.
        env = {
            "PATH": os.environ["PATH"], "COLUMNS": "80", "LANG": "C.UTF-8",
            **(extra or {}),
            "HOME": str(self.home), "HERMES_HOME": str(self.home / "profile"),
            "TMPDIR": str(self.home), "HERMES_DISABLE_LAZY_INSTALLS": "1",
            "UV_OFFLINE": "1", "PIP_NO_INDEX": "1",
        }
        # Files let us wait for the CLI independently of a background process
        # that inherited stdout or stderr.
        with (tempfile.TemporaryFile(mode="w+", encoding="utf-8", newline="", dir=self.home) as out,
              tempfile.TemporaryFile(mode="w+", encoding="utf-8", newline="", dir=self.home) as err,
              subprocess.Popen(
                  [sys.executable, "-B", *args], cwd=cwd, env=env,
                  stdin=subprocess.DEVNULL, stdout=out, stderr=err,
                  start_new_session=True,
              ) as process):
            try:
                status = process.wait(timeout=timeout)
            finally:
                try:
                    stop_group(process)
                except BaseException:
                    self.keep = True
                    print(f"Kept {self.home} after failure to stop Hermes", file=sys.stderr)
                    raise
            out.seek(0)
            err.seek(0)
            return status, out.read(), err.read()
