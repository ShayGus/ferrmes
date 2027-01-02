"""Tests for test-kit/mutants.py and .cargo/mutants.toml."""

from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import textwrap
import time
import unittest
from unittest.mock import patch


REPO_ROOT = Path(__file__).resolve().parents[2]
KIT = Path(__file__).resolve().parents[1]
SCRIPT = KIT / "mutants.py"

with patch.object(sys, "path", [str(KIT), *sys.path]):
    import mutants


def _write_executable(path: Path, body: str) -> None:
    path.write_text(body, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def _init_git_repo(root: Path, lib_body: str = "pub fn a(x: i32) -> i32 { x + 1 }\n") -> None:
    (root / "src").mkdir(parents=True, exist_ok=True)
    (root / "Cargo.toml").write_text(
        '[package]\nname = "demo"\nversion = "0.1.0"\nedition = "2024"\n',
        encoding="utf-8",
    )
    (root / "src" / "lib.rs").write_text(lib_body, encoding="utf-8")
    for cmd in (
        ["git", "init", "-q", "-b", "main"],
        ["git", "config", "user.email", "test@example.com"],
        ["git", "config", "user.name", "Test"],
        ["git", "add", "."],
        ["git", "commit", "-q", "-m", "base"],
    ):
        subprocess.run(cmd, cwd=root, check=True, capture_output=True)


def _run_driver(
    *,
    cwd: Path,
    state_dir: Path,
    argv: list[str],
    fake_bin_dir: Path | None = None,
    timeout_override: int | None = None,
    extra_env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Run test-kit/mutants.py in a fresh child Python process."""
    env = os.environ.copy()
    if fake_bin_dir is not None:
        env["PATH"] = f"{fake_bin_dir}{os.pathsep}{env.get('PATH', '')}"
    if extra_env:
        env.update(extra_env)

    driver = textwrap.dedent(
        """
        import pathlib, sys
        sys.path.insert(0, sys.argv[1])
        import mutants
        mutants.STATE_DIR = pathlib.Path(sys.argv[2])
        if sys.argv[3] != "":
            mutants.HARD_TIMEOUT_SECONDS = int(sys.argv[3])
        raise SystemExit(mutants.main(sys.argv[4:]))
        """
    )
    override_str = "" if timeout_override is None else str(timeout_override)
    return subprocess.run(
        [sys.executable, "-B", "-c", driver, str(KIT), str(state_dir), override_str, *argv],
        cwd=cwd,
        env=env,
        capture_output=True,
        text=True,
        timeout=30,
        check=False,
    )


class MutantsLauncherTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(self.enterContext(tempfile.TemporaryDirectory(prefix="mutants-test-")))
        self.state_dir = self.tmp / "state"
        self.fake_bin = self.tmp / "bin"
        self.fake_bin.mkdir()
        self.repo = self.tmp / "repo"
        self.repo.mkdir()
        _init_git_repo(self.repo)
        (self.repo / "src" / "lib.rs").write_text(
            "pub fn a(x: i32) -> i32 { x + 1 }\npub fn save_chat(x: i32) -> i32 { x + 2 }\n",
            encoding="utf-8",
        )

    def test_hardcoded_timeout_cannot_be_raised_by_flag_or_env(self) -> None:
        self.assertEqual(mutants.HARD_TIMEOUT_SECONDS, 900)

        # Unknown timeout/repeat flags are rejected before creating a launch record.
        for bad_args in (
            ["feat-1", "--timeout", "3600"],
            ["feat-1", "-t", "3600"],
            ["feat-1", "--repeat"],
            ["feat-1", "--force"],
            ["feat-1", "--in-place"],
            ["feat-1", "--no-config"],
            ["feat-1", "--output", "/tmp/x"],
        ):
            res = _run_driver(cwd=self.repo, state_dir=self.state_dir, argv=bad_args)
            self.assertEqual(res.returncode, mutants.EXIT_USAGE, bad_args)
            self.assertFalse((self.state_dir / "feat-1").exists(), bad_args)

        # Environment variables cannot raise the hardcoded timeout.
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                """\
                #!/usr/bin/env python3
                import json, pathlib, sys
                out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]) / "mutants.out"
                out.mkdir(parents=True, exist_ok=True)
                m = {"name": "src/lib.rs:2:1: replace save_chat", "file": "src/lib.rs",
                     "function": {"function_name": "save_chat"},
                     "span": {"start": {"line": 2, "column": 1}, "end": {"line": 2, "column": 5}}}
                (out / "mutants.json").write_text(json.dumps([m]))
                (out / "outcomes.json").write_text(json.dumps({"outcomes": [
                    {"scenario": "Baseline", "summary": "Success"},
                    {"scenario": {"Mutant": m}, "summary": "CaughtMutant"},
                ]}))
                """
            ),
        )
        res = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-env"],
            fake_bin_dir=self.fake_bin,
            extra_env={
                "TIMEOUT": "99999",
                "MUTANTS_TIMEOUT": "99999",
                "CARGO_MUTANTS_TIMEOUT": "99999",
                "FERRMES_MUTANTS_TIMEOUT": "99999",
            },
        )
        self.assertEqual(res.returncode, mutants.EXIT_PASSED, res.stdout + res.stderr)
        rec = json.loads((self.state_dir / "feat-env" / "record.json").read_text())
        self.assertEqual(rec["timeout_seconds"], 900)

        # Changing HOME / XDG_STATE_HOME does not change the computer-wide default state dir.
        with patch.dict(os.environ, {"HOME": "/tmp/fake-home", "XDG_STATE_HOME": "/tmp/fake-xdg"}):
            state_dir = mutants._default_state_dir()
        self.assertNotEqual(state_dir, Path("/tmp/fake-home/.local/state/ferrmes/mutants"))
        self.assertNotEqual(state_dir, Path("/tmp/fake-xdg/ferrmes/mutants"))

    def test_timeout_kills_whole_tree_including_setsid_sigterm_ignorer_and_never_reports_all_noticed(
        self,
    ) -> None:
        pids_file = self.tmp / "spawned_pids.txt"
        marker_in_tmp = self.tmp / "seen_tmpdir.txt"
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                f"""\
                #!/usr/bin/env python3
                import json, os, pathlib, signal, subprocess, sys, time

                # Record TMPDIR so the test verifies scratch cleanup after kill.
                tmpdir = pathlib.Path(os.environ["TMPDIR"])
                (tmpdir / "leaked-build-dir").mkdir(exist_ok=True)
                (tmpdir / "leaked-build-dir" / "big.bin").write_text("x")
                pathlib.Path({str(marker_in_tmp)!r}).write_text(str(tmpdir))

                # Write partial mutants.out: 3 planned, 1 caught, 2 not tried.
                out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]) / "mutants.out"
                out.mkdir(parents=True, exist_ok=True)
                mutants_list = [
                    {{"name": f"src/lib.rs:2:{{i}}: m{{i}}", "file": "src/lib.rs",
                      "function": {{"function_name": "save_chat"}},
                      "span": {{"start": {{"line": 2, "column": i}}, "end": {{"line": 2, "column": i + 1}}}}}}
                    for i in (1, 2, 3)
                ]
                (out / "mutants.json").write_text(json.dumps(mutants_list))
                (out / "outcomes.json").write_text(json.dumps({{"outcomes": [
                    {{"scenario": "Baseline", "summary": "Success"}},
                    {{"scenario": {{"Mutant": mutants_list[0]}}, "summary": "CaughtMutant"}},
                ]}}))

                # Ignore SIGTERM and spawn a detached grandchild that ALSO ignores SIGTERM
                # in its own new session (setsid), mimicking an escaped build/test tree.
                signal.signal(signal.SIGTERM, signal.SIG_IGN)
                grandchild = subprocess.Popen(
                    [sys.executable, "-c",
                     "import signal, time; signal.signal(signal.SIGTERM, signal.SIG_IGN); time.sleep(60)"],
                    start_new_session=True,
                )
                child = subprocess.Popen(
                    [sys.executable, "-c", "import time; time.sleep(60)"],
                )
                pathlib.Path({str(pids_file)!r}).write_text(
                    f"{{os.getpid()}}\\n{{child.pid}}\\n{{grandchild.pid}}\\n"
                )
                time.sleep(60)
                """
            ),
        )

        started = time.monotonic()
        res = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-timeout"],
            fake_bin_dir=self.fake_bin,
            timeout_override=2,
        )
        elapsed = time.monotonic() - started

        self.assertEqual(res.returncode, mutants.EXIT_TIMEOUT, res.stdout + res.stderr)
        self.assertLess(elapsed, 6.0)
        self.assertIn("TIMED OUT", res.stdout)
        self.assertIn("1 caught, 0 missed, 0 timed out, 0 unviable, 2 not tried", res.stdout)
        self.assertNotIn("PASSED", res.stdout)

        # Prove every started process (parent, child, detached setsid grandchild) is gone.
        pids = [int(line) for line in pids_file.read_text().splitlines() if line.strip()]
        self.assertEqual(len(pids), 3)
        for pid in pids:
            with self.assertRaises(ProcessLookupError, msg=f"PID {pid} still alive!"):
                os.kill(pid, 0)

        # Prove private scratch TMPDIR was cleaned up after kill.
        seen_tmpdir = Path(marker_in_tmp.read_text().strip())
        self.assertFalse(seen_tmpdir.exists())

        rec = json.loads((self.state_dir / "feat-timeout" / "record.json").read_text())
        self.assertEqual(rec["status"], "timed_out")
        self.assertTrue(rec["timed_out"])
        self.assertEqual(rec["remaining_processes"], 0)
        self.assertEqual(rec["counts"]["caught"], 1)
        self.assertEqual(rec["counts"]["not_tried"], 2)

        # Second launch for same feature (even in a different worktree and uppercase ID) refuses.
        wt = self.tmp / "worktree2"
        subprocess.run(
            ["git", "worktree", "add", "-q", "-b", "repair", str(wt), "main"],
            cwd=self.repo,
            check=True,
            capture_output=True,
        )
        second = _run_driver(
            cwd=wt,
            state_dir=self.state_dir,
            argv=["FEAT-TIMEOUT"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(second.returncode, mutants.EXIT_REFUSED, second.stdout + second.stderr)
        self.assertIn("REFUSED", second.stderr)
        self.assertIn("timed_out", second.stderr)
        self.assertIn("2 not tried", second.stderr)

    def test_launch_recorded_before_start_and_refuses_concurrent_or_after_commit(self) -> None:
        started_flag = self.tmp / "started.flag"
        release_flag = self.tmp / "release.flag"
        record_seen_during_run = self.tmp / "seen_record.json"
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                f"""\
                #!/usr/bin/env python3
                import json, pathlib, sys, time
                rec_path = pathlib.Path({str(self.state_dir / 'feat-once' / 'record.json')!r})
                pathlib.Path({str(record_seen_during_run)!r}).write_text(rec_path.read_text())
                pathlib.Path({str(started_flag)!r}).touch()
                deadline = time.monotonic() + 10
                while not pathlib.Path({str(release_flag)!r}).exists() and time.monotonic() < deadline:
                    time.sleep(0.02)
                out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]) / "mutants.out"
                out.mkdir(parents=True, exist_ok=True)
                m = {{"name": "src/lib.rs:2:1: m1", "file": "src/lib.rs",
                      "function": {{"function_name": "save_chat"}},
                      "span": {{"start": {{"line": 2, "column": 1}}, "end": {{"line": 2, "column": 2}}}}}}
                (out / "mutants.json").write_text(json.dumps([m]))
                (out / "outcomes.json").write_text(json.dumps({{"outcomes": [
                    {{"scenario": "Baseline", "summary": "Success"}},
                    {{"scenario": {{"Mutant": m}}, "summary": "CaughtMutant"}},
                ]}}))
                """
            ),
        )

        driver = textwrap.dedent(
            """
            import pathlib, sys
            sys.path.insert(0, sys.argv[1])
            import mutants
            mutants.STATE_DIR = pathlib.Path(sys.argv[2])
            raise SystemExit(mutants.main(sys.argv[3:]))
            """
        )
        env = os.environ.copy()
        env["PATH"] = f"{self.fake_bin}{os.pathsep}{env.get('PATH', '')}"
        first = subprocess.Popen(
            [sys.executable, "-B", "-c", driver, str(KIT), str(self.state_dir), "feat-once"],
            cwd=self.repo,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            wait_end = time.monotonic() + 5
            while not started_flag.exists() and time.monotonic() < wait_end:
                self.assertIsNone(first.poll())
                time.sleep(0.02)
            self.assertTrue(started_flag.exists())

            # Record was written BEFORE cargo-mutants started.
            seen = json.loads(record_seen_during_run.read_text())
            self.assertEqual(seen["status"], "running")

            # Concurrent second launch refuses immediately while first is still running.
            concurrent = _run_driver(
                cwd=self.repo,
                state_dir=self.state_dir,
                argv=["feat-once"],
                fake_bin_dir=self.fake_bin,
            )
            self.assertEqual(concurrent.returncode, mutants.EXIT_REFUSED)
            self.assertIn("running", concurrent.stderr)
        finally:
            release_flag.touch()
            out1, err1 = first.communicate(timeout=10)

        self.assertEqual(first.returncode, mutants.EXIT_PASSED, out1 + err1)

        # Make a new commit on the repo; second launch STILL refuses and shows saved result.
        subprocess.run(["git", "add", "."], cwd=self.repo, check=True)
        subprocess.run(["git", "commit", "-q", "-m", "repair"], cwd=self.repo, check=True)
        after_commit = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-once"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(after_commit.returncode, mutants.EXIT_REFUSED)
        self.assertIn("PASSED", after_commit.stderr)

    def test_build_failure_recorded_and_second_launch_refused(self) -> None:
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                """\
                #!/usr/bin/env python3
                import json, pathlib, sys
                out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]) / "mutants.out"
                out.mkdir(parents=True, exist_ok=True)
                m = {"name": "src/lib.rs:2:1: m1", "file": "src/lib.rs",
                     "function": {"function_name": "save_chat"},
                     "span": {"start": {"line": 2, "column": 1}, "end": {"line": 2, "column": 2}}}
                (out / "mutants.json").write_text(json.dumps([m]))
                (out / "outcomes.json").write_text(json.dumps({"outcomes": [
                    {"scenario": "Baseline", "summary": "Failure"},
                ]}))
                print("error[E0308]: mismatched types", file=sys.stderr)
                sys.exit(4)
                """
            ),
        )
        first = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-build-fail"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(first.returncode, mutants.EXIT_FAILED, first.stdout + first.stderr)
        self.assertIn("FAILED", first.stdout)
        self.assertIn("mismatched types", first.stdout)

        # Second launch refuses and shows the saved build failure.
        second = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-build-fail"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(second.returncode, mutants.EXIT_REFUSED)
        self.assertIn("build_failed", second.stderr)
        self.assertIn("mismatched types", second.stderr)

    def test_individual_mutant_timeout_is_never_reported_as_all_noticed(self) -> None:
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                """\
                #!/usr/bin/env python3
                import json, pathlib, sys
                out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]) / "mutants.out"
                out.mkdir(parents=True, exist_ok=True)
                m = {"name": "src/lib.rs:2:1: m1", "file": "src/lib.rs",
                     "function": {"function_name": "save_chat"},
                     "span": {"start": {"line": 2, "column": 1}, "end": {"line": 2, "column": 2}}}
                (out / "mutants.json").write_text(json.dumps([m]))
                (out / "outcomes.json").write_text(json.dumps({"outcomes": [
                    {"scenario": "Baseline", "summary": "Success"},
                    {"scenario": {"Mutant": m}, "summary": "Timeout"},
                ]}))
                sys.exit(3)
                """
            ),
        )
        res = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-mutant-timeout"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(res.returncode, mutants.EXIT_FINDINGS, res.stdout + res.stderr)
        self.assertIn("NOT ALL NOTICED", res.stdout)
        self.assertIn("1 timed out", res.stdout)
        self.assertNotIn("PASSED", res.stdout)

    def test_scope_forwarding_and_stacked_branch_base(self) -> None:
        # Commit prereq branch on top of main, then add feature change on top of prereq.
        subprocess.run(["git", "checkout", "-q", "-b", "prereq"], cwd=self.repo, check=True)
        subprocess.run(["git", "add", "."], cwd=self.repo, check=True)
        subprocess.run(["git", "commit", "-q", "-m", "prereq"], cwd=self.repo, check=True)

        subprocess.run(["git", "checkout", "-q", "-b", "feat"], cwd=self.repo, check=True)
        (self.repo / "src" / "lib.rs").write_text(
            "pub fn a(x: i32) -> i32 { x + 1 }\n"
            "pub fn save_chat(x: i32) -> i32 { x + 2 }\n"
            "pub fn delete_chat(x: i32) -> i32 { x - 1 }\n",
            encoding="utf-8",
        )
        captured_argv = self.tmp / "captured_argv.json"
        captured_diff = self.tmp / "captured.diff"
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                f"""\
                #!/usr/bin/env python3
                import json, pathlib, sys
                pathlib.Path({str(captured_argv)!r}).write_text(json.dumps(sys.argv[1:]))
                diff_arg = pathlib.Path(sys.argv[sys.argv.index("--in-diff") + 1])
                pathlib.Path({str(captured_diff)!r}).write_text(diff_arg.read_text())
                out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]) / "mutants.out"
                out.mkdir(parents=True, exist_ok=True)
                m = {{"name": "src/lib.rs:3:1: m1", "file": "src/lib.rs",
                      "function": {{"function_name": "delete_chat"}},
                      "span": {{"start": {{"line": 3, "column": 1}}, "end": {{"line": 3, "column": 2}}}}}}
                (out / "mutants.json").write_text(json.dumps([m]))
                (out / "outcomes.json").write_text(json.dumps({{"outcomes": [
                    {{"scenario": "Baseline", "summary": "Success"}},
                    {{"scenario": {{"Mutant": m}}, "summary": "CaughtMutant"}},
                ]}}))
                """
            ),
        )
        res = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=[
                "feat-stacked",
                "--base",
                "prereq",
                "--file",
                "src/lib.rs",
                "--re",
                "delete_chat",
                "--",
                "--nocapture",
            ],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(res.returncode, mutants.EXIT_PASSED, res.stdout + res.stderr)
        argv = json.loads(captured_argv.read_text())
        self.assertEqual(argv[:3], ["mutants", "--no-config", "--cap-lints=true"])
        self.assertIn("--in-diff", argv)
        self.assertIn("--file", argv)
        self.assertIn("src/lib.rs", argv)
        self.assertIn("--re", argv)
        self.assertIn("delete_chat", argv)
        self.assertEqual(argv[-2:], ["--", "--nocapture"])

        # Stacked diff against prereq includes only delete_chat, not prereq's save_chat addition.
        diff_text = captured_diff.read_text()
        self.assertIn("+pub fn delete_chat", diff_text)
        self.assertNotIn("+pub fn save_chat", diff_text)

    def test_direct_cargo_mutants_blocked_by_repo_config(self) -> None:
        if shutil.which("cargo-mutants") is None:
            self.skipTest("cargo-mutants not installed")
        for run_dir in (REPO_ROOT, REPO_ROOT / "crates" / "storage"):
            res = subprocess.run(
                ["cargo", "mutants", "--list"],
                cwd=run_dir,
                capture_output=True,
                text=True,
                timeout=15,
                check=False,
            )
            self.assertNotEqual(res.returncode, 0, run_dir)
            self.assertIn("test-kit/mutants.py", res.stdout + res.stderr, run_dir)

    def test_timeout_before_mutants_listed_never_reports_all_noticed(self) -> None:
        _write_executable(
            self.fake_bin / "cargo-mutants",
            "#!/usr/bin/env python3\nimport time\ntime.sleep(30)\n",
        )
        res = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-timeout-early"],
            fake_bin_dir=self.fake_bin,
            timeout_override=1,
        )
        self.assertEqual(res.returncode, mutants.EXIT_TIMEOUT, res.stdout + res.stderr)
        self.assertIn("TIMED OUT", res.stdout)
        self.assertIn("killed before mutants were listed", res.stdout)
        self.assertNotIn("PASSED", res.stdout)

        second = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-timeout-early"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(second.returncode, mutants.EXIT_REFUSED)
        self.assertIn("timed_out", second.stderr)

    def test_unviable_only_and_missed_and_zero_mutants(self) -> None:
        # Unviable-only is never reported as passed.
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                """\
                #!/usr/bin/env python3
                import json, pathlib, sys
                out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]) / "mutants.out"
                out.mkdir(parents=True, exist_ok=True)
                m = {"name": "src/lib.rs:2:1: m1", "file": "src/lib.rs",
                     "function": {"function_name": "save_chat"},
                     "span": {"start": {"line": 2, "column": 1}, "end": {"line": 2, "column": 2}}}
                (out / "mutants.json").write_text(json.dumps([m]))
                (out / "outcomes.json").write_text(json.dumps({"outcomes": [
                    {"scenario": "Baseline", "summary": "Success"},
                    {"scenario": {"Mutant": m}, "summary": "Unviable"},
                ]}))
                """
            ),
        )
        unviable = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-unviable"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(unviable.returncode, mutants.EXIT_FAILED, unviable.stdout + unviable.stderr)
        self.assertIn("FAILED", unviable.stdout)
        self.assertNotIn("PASSED", unviable.stdout)

        # Missed mutants return EXIT_FINDINGS and list the function.
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                """\
                #!/usr/bin/env python3
                import json, pathlib, sys
                out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]) / "mutants.out"
                out.mkdir(parents=True, exist_ok=True)
                m = {"name": "src/lib.rs:2:1: m1", "file": "src/lib.rs",
                     "function": {"function_name": "save_chat"},
                     "span": {"start": {"line": 2, "column": 1}, "end": {"line": 2, "column": 2}}}
                (out / "mutants.json").write_text(json.dumps([m]))
                (out / "outcomes.json").write_text(json.dumps({"outcomes": [
                    {"scenario": "Baseline", "summary": "Success"},
                    {"scenario": {"Mutant": m}, "summary": "MissedMutant"},
                ]}))
                sys.exit(2)
                """
            ),
        )
        missed = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-missed"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(missed.returncode, mutants.EXIT_FINDINGS, missed.stdout + missed.stderr)
        self.assertIn("1 missed", missed.stdout)
        self.assertIn("save_chat", missed.stdout)

        # Zero mutants matched a non-empty diff: explicit NO MUTANTS, still recorded once.
        _write_executable(
            self.fake_bin / "cargo-mutants",
            "#!/usr/bin/env python3\nprint(' INFO No mutants to filter')\n",
        )
        zero = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-zero"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(zero.returncode, mutants.EXIT_PASSED, zero.stdout + zero.stderr)
        self.assertIn("NO MUTANTS", zero.stdout)
        zero_again = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-zero"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(zero_again.returncode, mutants.EXIT_REFUSED)

    def test_sigterm_kills_descendants_and_records_interrupted(self) -> None:
        pids_file = self.tmp / "sigterm_pids.txt"
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                f"""\
                #!/usr/bin/env python3
                import os, pathlib, signal, subprocess, sys, time
                signal.signal(signal.SIGTERM, signal.SIG_IGN)
                gc = subprocess.Popen(
                    [sys.executable, "-c",
                     "import signal, time; signal.signal(signal.SIGTERM, signal.SIG_IGN); time.sleep(60)"],
                    start_new_session=True,
                )
                pathlib.Path({str(pids_file)!r}).write_text(f"{{os.getpid()}}\\n{{gc.pid}}\\n")
                time.sleep(60)
                """
            ),
        )
        driver = textwrap.dedent(
            """
            import pathlib, sys
            sys.path.insert(0, sys.argv[1])
            import mutants
            mutants.STATE_DIR = pathlib.Path(sys.argv[2])
            raise SystemExit(mutants.main(sys.argv[3:]))
            """
        )
        env = os.environ.copy()
        env["PATH"] = f"{self.fake_bin}{os.pathsep}{env.get('PATH', '')}"
        proc = subprocess.Popen(
            [sys.executable, "-B", "-c", driver, str(KIT), str(self.state_dir), "feat-sigterm"],
            cwd=self.repo,
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        try:
            deadline = time.monotonic() + 5
            while not pids_file.exists() and time.monotonic() < deadline:
                self.assertIsNone(proc.poll())
                time.sleep(0.02)
            self.assertTrue(pids_file.exists())
            proc.terminate()
            out, err = proc.communicate(timeout=10)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()

        self.assertEqual(proc.returncode, 143, out + err)
        for pid in (int(line) for line in pids_file.read_text().splitlines() if line.strip()):
            with self.assertRaises(ProcessLookupError, msg=f"PID {pid} still alive!"):
                os.kill(pid, 0)

        rec = json.loads((self.state_dir / "feat-sigterm" / "record.json").read_text())
        self.assertEqual(rec["status"], "interrupted")
        self.assertEqual(rec["remaining_processes"], 0)

        second = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-sigterm"],
            fake_bin_dir=self.fake_bin,
        )
        self.assertEqual(second.returncode, mutants.EXIT_REFUSED)

    def test_real_cargo_mutants_build_failure_and_refused_second_launch(self) -> None:
        if shutil.which("cargo-mutants") is None:
            self.skipTest("cargo-mutants not installed")
        (self.repo / "src" / "lib.rs").write_text(
            "pub fn a(x: i32) -> i32 { let bad: &str = x; bad.len() as i32 }\n",
            encoding="utf-8",
        )
        first = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-real-build-fail"],
        )
        self.assertEqual(first.returncode, mutants.EXIT_FAILED, first.stdout + first.stderr)
        self.assertIn("FAILED", first.stdout)

        second = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-real-build-fail"],
        )
        self.assertEqual(second.returncode, mutants.EXIT_REFUSED)
        self.assertIn("REFUSED", second.stderr)
        self.assertIn("build_failed", second.stderr)

    def test_real_cargo_mutants_diff_scoped_pass_and_refused_second_launch(self) -> None:
        if shutil.which("cargo-mutants") is None:
            self.skipTest("cargo-mutants not installed")
        (self.repo / "src" / "other.rs").write_text(
            "pub fn unrelated(x: i32) -> i32 { x * 3 }\n",
            encoding="utf-8",
        )
        subprocess.run(["git", "add", "src/other.rs"], cwd=self.repo, check=True)
        (self.repo / "src" / "lib.rs").write_text(
            "pub mod other;\n"
            "pub fn a(x: i32) -> i32 { x + 1 }\n"
            "pub fn save_chat(x: i32) -> i32 { x + 2 }\n"
            "#[cfg(test)]\n"
            "mod tests {\n"
            "    #[test] fn checks_save_chat() {\n"
            "        assert_eq!(super::save_chat(1), 3);\n"
            "        assert_eq!(super::save_chat(2), 4);\n"
            "    }\n"
            "}\n",
            encoding="utf-8",
        )
        first = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-real-pass", "--file", "src/lib.rs", "--re", "save_chat"],
        )
        self.assertEqual(first.returncode, mutants.EXIT_PASSED, first.stdout + first.stderr)
        self.assertIn("PASSED", first.stdout)
        rec = json.loads((self.state_dir / "feat-real-pass" / "record.json").read_text())
        self.assertGreater(rec["counts"]["caught"], 0)
        self.assertEqual(rec["counts"]["missed"], 0)
        # Only save_chat in src/lib.rs was mutated, not old `a` or new `src/other.rs`.
        self.assertEqual({item["function"] for item in rec["by_function"]}, {"save_chat"})
        self.assertEqual({item["file"] for item in rec["by_function"]}, {"src/lib.rs"})

        second = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-real-pass", "--file", "src/lib.rs", "--re", "save_chat"],
        )
        self.assertEqual(second.returncode, mutants.EXIT_REFUSED)
        self.assertIn("PASSED", second.stderr)

    def test_timeout_with_truncated_outcomes_json_still_reports_timeout(self) -> None:
        _write_executable(
            self.fake_bin / "cargo-mutants",
            textwrap.dedent(
                """\
                #!/usr/bin/env python3
                import json, pathlib, sys, time
                out = pathlib.Path(sys.argv[sys.argv.index("--output") + 1]) / "mutants.out"
                out.mkdir(parents=True, exist_ok=True)
                m = {"name": "src/lib.rs:2:1: m1", "file": "src/lib.rs",
                     "function": {"function_name": "save_chat"},
                     "span": {"start": {"line": 2, "column": 1}, "end": {"line": 2, "column": 2}}}
                (out / "mutants.json").write_text(json.dumps([m]))
                (out / "outcomes.json").write_text("{truncated")
                time.sleep(30)
                """
            ),
        )
        res = _run_driver(
            cwd=self.repo,
            state_dir=self.state_dir,
            argv=["feat-timeout-trunc"],
            fake_bin_dir=self.fake_bin,
            timeout_override=1,
        )
        self.assertEqual(res.returncode, mutants.EXIT_TIMEOUT, res.stdout + res.stderr)
        self.assertIn("TIMED OUT", res.stdout)
        self.assertIn("cannot parse outcomes.json", res.stdout)
        self.assertIn("1 not tried", res.stdout)
        self.assertNotIn("PASSED", res.stdout)


if __name__ == "__main__":
    unittest.main()
