"""Exercise cleanup without installing Hermes or contacting a service."""

from contextlib import redirect_stderr
import io
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch


with patch.object(sys, "path", [str(Path(__file__).resolve().parents[1]), *sys.path]):
    import channel_process
    import whatsapp_cli_oracle as oracle


# This fake CLI leaves a child holding stdout. The child acknowledges TERM
# only if its profile still exists. The test owns both files and processes.
CLI = """
import os, signal, sys, time
from pathlib import Path

home = Path(os.environ["HOME"])
assert os.getpgid(0) == os.getpid() == os.getsid(0)
assert os.environ["TMPDIR"] == str(home)
assert os.environ["HERMES_DISABLE_LAZY_INSTALLS"] == "1"
profile = Path(os.environ["HERMES_HOME"])
profile.mkdir()
read, write = os.pipe()
if os.fork() == 0:
    def finish(*_):
        Path("stopped").write_text(str(profile.is_dir()))
        os._exit(0)
    os.close(read)
    if "--ignore-term" in sys.argv:
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        Path("group").write_text(str(os.getpgrp()))
    else:
        signal.signal(signal.SIGTERM, finish)
    os.write(write, b"1")
    os.close(write)
    time.sleep(15)
    os._exit(1)
os.close(write)
assert os.read(read, 1) == b"1"
os.close(read)
if "--hang" in sys.argv:
    Path("ready").touch()
    time.sleep(15)
print("ok")
"""


class CliCleanup(unittest.TestCase):
    def setUp(self):
        channel_process.SCRATCH.mkdir(parents=True, mode=0o700, exist_ok=True)
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory(dir=channel_process.SCRATCH)))
        package = self.root / "hermes_cli"
        package.mkdir()
        (package / "__init__.py").touch()
        (package / "main.py").write_text(CLI, encoding="utf-8")
        self.scratch = self.root / "scratch"
        self.enterContext(patch.object(channel_process, "SCRATCH", self.scratch))

    def check_cleanup(self):
        self.assertEqual((self.root / "stopped").read_text(), "True")
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_descendant_exits_before_profile_removal(self):
        answer = oracle.record(self.root, ["whatsapp"])
        self.assertEqual(answer, {"args": ["whatsapp"], "exit": 0, "stdout": "ok\n", "stderr": ""})
        self.check_cleanup()

    def test_detached_installer_cannot_outlive_the_group(self):
        (self.root / "hermes_cli/main.py").write_text("""
import subprocess, sys
try:
    subprocess.run([sys.executable, "-c", "pass"], start_new_session=True, check=True)
except PermissionError:
    print("blocked")
""", encoding="utf-8")
        answer = oracle.record(self.root, ["whatsapp"])
        self.assertEqual(answer["stdout"], "blocked\n")
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_timeout_stops_whole_group(self):
        with self.assertRaises(subprocess.TimeoutExpired):
            oracle.record(self.root, ["whatsapp", "--hang"], timeout=2)
        self.check_cleanup()

    def test_cancelling_recorder_stops_hermes_and_child(self):
        # Cancel a separate recorder only after its grandchild can acknowledge
        # termination. The test runner never installs a process signal handler.
        driver = """
import signal, sys
from pathlib import Path
sys.path.insert(0, sys.argv[1])
import channel_process, whatsapp_cli_oracle
channel_process.SCRATCH = Path(sys.argv[2])
signal.signal(signal.SIGTERM, channel_process.terminated)
whatsapp_cli_oracle.record(Path.cwd(), ["whatsapp", "--hang"])
"""
        with subprocess.Popen(
            [sys.executable, "-B", "-c", driver, str(Path(oracle.__file__).parent), str(self.scratch)],
            cwd=self.root, env={"PATH": os.environ["PATH"], "TMPDIR": str(self.root)},
            start_new_session=True,
        ) as recorder:
            try:
                deadline = time.monotonic() + 5
                while not (self.root / "ready").exists():
                    self.assertIsNone(recorder.poll())
                    self.assertLess(time.monotonic(), deadline)
                    time.sleep(0.01)
            finally:
                recorder.terminate()
            self.assertEqual(recorder.wait(timeout=8), 128 + signal.SIGTERM)
        self.check_cleanup()

    def test_failed_spawn_removes_only_its_empty_home(self):
        with self.assertRaises(FileNotFoundError):
            oracle.record(self.root / "missing", ["whatsapp"])
        self.assertEqual(list(self.scratch.iterdir()), [])
        self.assertTrue((self.root / "hermes_cli" / "main.py").exists())

    def test_stdout_and_stderr_preserve_crlf_and_bare_cr(self):
        code = r'import os; os.write(1, b"one\r\ntwo\r"); os.write(2, b"error\r\n")'
        with channel_process.Recording("channel-test-") as session:
            result = session.run(self.root, ["-c", code], timeout=5)
        self.assertEqual(result, (0, "one\r\ntwo\r", "error\r\n"))
        self.assertEqual(list(self.scratch.iterdir()), [])

    def test_unconfirmed_group_exit_preserves_home(self):
        # Exercise the error path with an already exited leader and no child.
        error = io.StringIO()
        with (patch.object(channel_process, "stop_group", side_effect=RuntimeError("still alive")),
              redirect_stderr(error), self.assertRaisesRegex(RuntimeError, "still alive"),
              channel_process.Recording("whatsapp-cli-") as session):
            session.run(self.root, ["-c", "pass"], timeout=5)
        self.assertTrue(session.home.is_dir())
        self.assertIn(str(session.home), error.getvalue())

    def test_child_ignoring_term_is_gone_before_cleanup(self):
        remove = channel_process.shutil.rmtree
        observed = []

        def inspect(directory):
            if Path(directory).parent == self.scratch:
                group = int((self.root / "group").read_text())
                with self.assertRaises(ProcessLookupError):
                    os.killpg(group, 0)
                observed.append(Path(directory, "profile").is_dir())
            remove(directory)

        with patch.object(channel_process.shutil, "rmtree", inspect):
            oracle.record(self.root, ["whatsapp", "--ignore-term"])
        self.assertEqual(observed, [True])
        self.assertEqual(list(self.scratch.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
