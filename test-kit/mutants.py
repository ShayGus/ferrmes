#!/usr/bin/env python3
"""Run cargo-mutants once per feature with a hardcoded 15-minute total timeout.

Scope is decided when feature code is finished writing: only new code that saves
or deletes chats. Diff scope is always enforced via cargo-mutants' --in-diff
option, and wall-clock time is enforced via the system timeout command plus
Linux child-subreaper descendant cleanup.

Exit codes:
  0   Completed within 15 minutes; all viable mutants caught (or 0 in diff).
  2   Invalid arguments or missing prerequisites (before launch is recorded).
  3   Completed, but mutants were missed, timed out, or left untried.
  4   Build/baseline failure, unviable-only run, or unreadable results.
  5   Refused: this feature already launched cargo-mutants once on this computer.
  124 Hardcoded 15-minute timeout reached; all started processes killed.
"""

from __future__ import annotations

import argparse
import collections
import ctypes
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import pwd
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

# Hardcoded total wall-clock limit (setup + build + test + kill grace).
# No CLI flag, environment variable, or config option can raise this limit.
HARD_TIMEOUT_SECONDS = 900

# Maximum grace between SIGTERM and SIGKILL inside the total wall-clock budget.
MAX_KILL_GRACE_SECONDS = 5.0

# Linux prctl(PR_SET_CHILD_SUBREAPER, 1) so orphaned descendants reparent here.
PR_SET_CHILD_SUBREAPER = 36

FEATURE_ID_RE = re.compile(r"^[a-z0-9][a-z0-9._-]{0,127}$")

EXIT_PASSED = 0
EXIT_USAGE = 2
EXIT_FINDINGS = 3
EXIT_FAILED = 4
EXIT_REFUSED = 5
EXIT_TIMEOUT = 124


def _default_state_dir() -> Path:
    # Read passwd directly when possible so changing HOME/XDG_STATE_HOME in the
    # environment does not bypass once-per-feature tracking on this computer.
    try:
        home = Path(pwd.getpwuid(os.getuid()).pw_dir)
    except KeyError:
        home = Path.home()
    return home / ".local" / "state" / "ferrmes" / "mutants"


STATE_DIR = _default_state_dir()


class _Cancelled(BaseException):
    def __init__(self, signum: int) -> None:
        super().__init__(f"cancelled by signal {signum}")
        self.signum = signum


def _utc_now() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def normalize_feature_id(raw: str) -> str:
    value = raw.strip().lower()
    if not value or ".." in value or not FEATURE_ID_RE.match(value):
        raise ValueError(
            f"invalid feature id {raw!r}: use letters, digits, '.', '_' or '-' "
            "(1-128 chars, starting with a letter or digit, no '..')"
        )
    return value


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="test-kit/mutants.py",
        description=(
            "Run cargo-mutants once per feature with a hardcoded 15-minute total "
            "timeout. No flag or environment variable can raise the timeout or "
            "repeat a feature's launch."
        ),
    )
    parser.add_argument(
        "feature_id",
        help="Feature identifier (use the Beads ticket ID, e.g. ferrmes-7th.18).",
    )
    diff_group = parser.add_mutually_exclusive_group()
    diff_group.add_argument(
        "--base",
        help=(
            "Git base ref for diff scope (default: origin/main, else main). "
            "Uses git merge-base so only this feature's changes are included."
        ),
    )
    diff_group.add_argument(
        "--diff",
        help="Path to an existing unified diff file to pass to cargo-mutants --in-diff.",
    )
    parser.add_argument(
        "-f",
        "--file",
        dest="files",
        action="append",
        default=[],
        help=(
            "Glob/path of files to examine, relative to repository root "
            "(repeatable; passed to cargo-mutants --file)."
        ),
    )
    parser.add_argument(
        "-e",
        "--exclude",
        dest="excludes",
        action="append",
        default=[],
        help="Glob of files to exclude (repeatable; passed to cargo-mutants --exclude).",
    )
    parser.add_argument(
        "-F",
        "--re",
        dest="examine_re",
        action="append",
        default=[],
        help="Regex of mutations to examine (repeatable; passed to cargo-mutants --re).",
    )
    parser.add_argument(
        "-E",
        "--exclude-re",
        dest="exclude_re",
        action="append",
        default=[],
        help="Regex of mutations to exclude (repeatable; passed to cargo-mutants --exclude-re).",
    )
    parser.add_argument(
        "-p",
        "--package",
        dest="packages",
        action="append",
        default=[],
        help="Package to mutate (repeatable; passed to cargo-mutants --package).",
    )
    parser.add_argument(
        "--test-package",
        dest="test_packages",
        action="append",
        default=[],
        help="Package whose tests run (repeatable; passed to cargo-mutants --test-package).",
    )
    parser.add_argument(
        "--test-workspace",
        choices=("true", "false"),
        default=None,
        help="Whether to run all workspace tests (passed to cargo-mutants --test-workspace).",
    )
    parser.add_argument(
        "-j",
        "--jobs",
        type=int,
        default=None,
        help="Parallel build/test jobs for cargo-mutants (positive integer).",
    )
    parser.add_argument(
        "--features",
        default=None,
        help="Cargo features to activate (passed to cargo-mutants --features).",
    )
    parser.add_argument(
        "--no-default-features",
        action="store_true",
        help="Pass --no-default-features to cargo-mutants.",
    )
    parser.add_argument(
        "--all-features",
        action="store_true",
        help="Pass --all-features to cargo-mutants.",
    )
    return parser


def parse_cli(argv: list[str]) -> tuple[argparse.Namespace, list[str]]:
    if "--" in argv:
        split = argv.index("--")
        own_argv = argv[:split]
        cargo_test_args = argv[split + 1 :]
    else:
        own_argv = argv
        cargo_test_args = []
    parser = _build_parser()
    args = parser.parse_args(own_argv)
    if args.jobs is not None and args.jobs < 1:
        parser.error("--jobs must be a positive integer")
    return args, cargo_test_args


def _write_json_atomic(path: Path, payload: dict) -> None:
    tmp = path.with_name(f".{path.name}.tmp.{os.getpid()}")
    data = json.dumps(payload, indent=2, sort_keys=True) + "\n"
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp, path)
    except BaseException:
        try:
            tmp.unlink()
        except OSError:
            pass
        raise


def _read_saved_record(feature_dir: Path, wait_seconds: float = 1.0) -> dict | None:
    record_path = feature_dir / "record.json"
    deadline = time.monotonic() + wait_seconds
    while True:
        try:
            return json.loads(record_path.read_text(encoding="utf-8"))
        except (FileNotFoundError, json.JSONDecodeError):
            if time.monotonic() >= deadline:
                return None
            time.sleep(0.02)
        except OSError:
            return None


def format_record(record: dict) -> str:
    lines = [
        f"Feature: {record.get('feature_id', '(unknown)')}",
        f"Status: {record.get('status', '(unknown)')}",
        f"Started: {record.get('started_at', '(unknown)')}",
    ]
    if record.get("finished_at"):
        lines.append(f"Finished: {record['finished_at']}")
    if record.get("elapsed_seconds") is not None:
        lines.append(
            f"Elapsed: {record['elapsed_seconds']:.1f}s "
            f"(hard limit: {record.get('timeout_seconds', HARD_TIMEOUT_SECONDS)}s)"
        )
    if record.get("git_head"):
        branch = record.get("git_branch") or "(detached)"
        lines.append(f"Commit: {record['git_head']} ({branch})")
    if record.get("summary"):
        lines.append(record["summary"])
    by_fn = record.get("by_function") or []
    flagged = [
        item
        for item in by_fn
        if item.get("missed", 0)
        or item.get("mutant_timeout", 0)
        or item.get("not_tried", 0)
        or item.get("other", 0)
    ]
    if flagged:
        lines.append("Untested or missed by function:")
        for item in flagged:
            lines.append(
                f"  {item['missed']:3d} missed  "
                f"{item['mutant_timeout']:3d} timed_out  "
                f"{item['not_tried']:3d} not_tried  "
                f"{item['caught']:3d} caught  "
                f"{item['file']}  {item['function']}"
            )
    if record.get("error_excerpt"):
        lines.append("Error output:")
        for line in record["error_excerpt"].splitlines():
            lines.append(f"  {line}")
    if record.get("log_path"):
        lines.append(f"Log: {record['log_path']}")
    if record.get("mutants_out_path"):
        lines.append(f"Mutants output: {record['mutants_out_path']}")
    return "\n".join(lines)


def _print_refusal(feature_id: str, feature_dir: Path, stream=None) -> int:
    out = stream if stream is not None else sys.stderr
    record = _read_saved_record(feature_dir)
    print(
        f"REFUSED: cargo-mutants already launched once for feature '{feature_id}'. "
        "No option to repeat it.",
        file=out,
    )
    if record is None:
        print(
            f"Saved launch directory exists at {feature_dir}, but record.json could not be read.",
            file=out,
        )
    else:
        print("Saved result:", file=out)
        print(format_record(record), file=out)
    return EXIT_REFUSED


def _find_timeout_binary() -> str | None:
    for candidate in ("timeout", "gtimeout"):
        found = shutil.which(candidate)
        if not found:
            continue
        try:
            ver = subprocess.run(
                [found, "--version"],
                capture_output=True,
                text=True,
                timeout=5,
                check=False,
            )
        except OSError:
            continue
        first = (ver.stdout + ver.stderr).splitlines()[:1]
        if first and ("GNU coreutils" in first[0] or "uutils coreutils" in first[0]):
            return found
    return None


def _run_git(args: list[str], cwd: Path, timeout: float) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", *args],
        cwd=cwd,
        capture_output=True,
        text=True,
        timeout=max(0.1, timeout),
        check=False,
    )


def _find_cargo_root(start: Path) -> Path | None:
    for candidate in (start, *start.parents):
        if (candidate / "Cargo.toml").is_file():
            return candidate
    return None


def _resolve_repo_and_base(
    cwd: Path,
    base_arg: str | None,
    diff_arg: str | None,
    deadline: float,
) -> tuple[Path, str | None, str | None, str | None]:
    """Return (repo_root, resolved_base, git_head, git_branch) or raise ValueError."""
    remaining = max(0.1, deadline - time.monotonic())
    top = _run_git(["rev-parse", "--show-toplevel"], cwd, min(remaining, 10.0))
    in_git = top.returncode == 0
    if in_git:
        repo_root = Path(top.stdout.strip()).resolve()
        head_proc = _run_git(["rev-parse", "HEAD"], repo_root, min(remaining, 10.0))
        git_head = head_proc.stdout.strip() if head_proc.returncode == 0 else None
        branch_proc = _run_git(["branch", "--show-current"], repo_root, min(remaining, 10.0))
        git_branch = branch_proc.stdout.strip() if branch_proc.returncode == 0 else None
    else:
        if diff_arg is None:
            raise ValueError("not inside a git repository; pass --diff <file>")
        cargo_root = _find_cargo_root(cwd)
        if cargo_root is None:
            raise ValueError("no Cargo.toml found in current directory or its parents")
        repo_root = cargo_root.resolve()
        git_head = None
        git_branch = None

    if diff_arg is not None:
        return repo_root, None, git_head, git_branch

    if base_arg is not None:
        candidates = [base_arg]
    else:
        candidates = ["origin/main", "main"]

    resolved_base = None
    for ref in candidates:
        check = _run_git(["rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}"], repo_root, 10.0)
        if check.returncode == 0:
            resolved_base = ref
            break
    if resolved_base is None:
        if base_arg is not None:
            raise ValueError(f"git base ref {base_arg!r} not found")
        raise ValueError("neither 'origin/main' nor 'main' exists; pass --base <ref> or --diff <file>")

    mb = _run_git(["merge-base", resolved_base, "HEAD"], repo_root, 10.0)
    if mb.returncode != 0 or not mb.stdout.strip():
        raise ValueError(f"cannot compute git merge-base between {resolved_base!r} and HEAD")
    return repo_root, resolved_base, git_head, git_branch


def _load_diff_bytes(
    repo_root: Path,
    resolved_base: str | None,
    diff_path: Path | None,
    deadline: float,
) -> tuple[bytes, list[str]]:
    """Return (diff_bytes, warnings) or raise ValueError."""
    warnings: list[str] = []
    if diff_path is not None:
        if not diff_path.is_file():
            raise ValueError(f"diff file not found: {diff_path}")
        raw = diff_path.read_bytes()
        if not raw.strip():
            raise ValueError(f"diff file is empty: {diff_path}")
        return raw, warnings

    assert resolved_base is not None
    remaining = max(0.1, deadline - time.monotonic())
    mb = _run_git(["merge-base", resolved_base, "HEAD"], repo_root, min(remaining, 10.0))
    if mb.returncode != 0 or not mb.stdout.strip():
        raise ValueError(f"cannot compute git merge-base between {resolved_base!r} and HEAD")
    merge_base = mb.stdout.strip()

    untracked = _run_git(
        ["ls-files", "--others", "--exclude-standard", "--", "*.rs"],
        repo_root,
        min(remaining, 10.0),
    )
    if untracked.returncode == 0 and untracked.stdout.strip():
        files = untracked.stdout.strip().splitlines()
        warnings.append(
            "untracked .rs files are not included in git diff (stage or commit them first): "
            + ", ".join(files[:5])
            + (" ..." if len(files) > 5 else "")
        )

    remaining = max(0.1, deadline - time.monotonic())
    diff_proc = subprocess.run(
        [
            "git",
            "-c",
            "diff.noprefix=false",
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.external=",
            "diff",
            "--no-ext-diff",
            "--no-color",
            merge_base,
            "--",
            "*.rs",
        ],
        cwd=repo_root,
        capture_output=True,
        timeout=max(0.1, remaining),
        check=False,
    )
    if diff_proc.returncode != 0:
        err = diff_proc.stderr.decode("utf-8", errors="replace").strip()
        raise ValueError(f"git diff failed: {err}")
    if not diff_proc.stdout.strip():
        raise ValueError(
            f"no Rust (.rs) changes in git diff against merge-base of {resolved_base!r} "
            "(commit or stage new files, or pass --base / --diff)"
        )
    return diff_proc.stdout, warnings


def _enable_child_subreaper() -> bool:
    if not sys.platform.startswith("linux"):
        return False
    libc = ctypes.CDLL(None, use_errno=True)
    res = libc.prctl(PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0)
    if res != 0:
        err = ctypes.get_errno()
        raise OSError(err, f"prctl(PR_SET_CHILD_SUBREAPER) failed: {os.strerror(err)}")
    return True


def _reap_nonblocking() -> bool:
    """Reap all exited direct children. Returns True when kernel reports ECHILD."""
    while True:
        try:
            pid, _ = os.waitpid(-1, os.WNOHANG)
        except ChildProcessError:
            return True
        if pid == 0:
            return False


def _linux_descendants(root_pid: int) -> dict[int, int]:
    """Return {pid: pgid} for every non-zombie descendant of root_pid via /proc."""
    children_by_ppid: dict[int, list[int]] = collections.defaultdict(list)
    pgid_by_pid: dict[int, int] = {}
    state_by_pid: dict[int, str] = {}
    proc_root = Path("/proc")
    try:
        entries = list(proc_root.iterdir())
    except OSError:
        return {}
    for entry in entries:
        if not entry.name.isdigit():
            continue
        pid = int(entry.name)
        try:
            stat = (entry / "stat").read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        rparen = stat.rfind(")")
        if rparen == -1:
            continue
        fields = stat[rparen + 2 :].split()
        if len(fields) < 3:
            continue
        try:
            state = fields[0]
            ppid = int(fields[1])
            pgid = int(fields[2])
        except ValueError:
            continue
        children_by_ppid[ppid].append(pid)
        pgid_by_pid[pid] = pgid
        state_by_pid[pid] = state

    result: dict[int, int] = {}
    stack = list(children_by_ppid.get(root_pid, ()))
    seen: set[int] = {root_pid}
    while stack:
        pid = stack.pop()
        if pid in seen:
            continue
        seen.add(pid)
        if state_by_pid.get(pid) != "Z":
            result[pid] = pgid_by_pid.get(pid, -1)
        stack.extend(children_by_ppid.get(pid, ()))
    return result


def _signal_descendants(
    descendants: dict[int, int],
    sig: signal.Signals,
    my_pgid: int,
    my_sid: int,
) -> None:
    groups_signaled: set[int] = set()
    for pid, pgid in descendants.items():
        if pgid > 1 and pgid != my_pgid and pgid != my_sid and pgid not in groups_signaled:
            groups_signaled.add(pgid)
            try:
                os.killpg(pgid, sig)
            except (ProcessLookupError, PermissionError):
                pass
        try:
            os.kill(pid, sig)
        except (ProcessLookupError, PermissionError):
            pass


def cleanup_descendants(child_pid: int, *, graceful_seconds: float = 0.4) -> int:
    """Ensure every process started by this process has exited. Returns remaining count."""
    my_pid = os.getpid()
    my_pgid = os.getpgrp()
    try:
        my_sid = os.getsid(0)
    except OSError:
        my_sid = -1

    try:
        if child_pid > 1 and child_pid != my_pgid:
            os.killpg(child_pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError):
        pass

    if not sys.platform.startswith("linux"):
        end = time.monotonic() + max(0.0, graceful_seconds)
        while time.monotonic() < end:
            _reap_nonblocking()
            try:
                os.killpg(child_pid, 0)
            except ProcessLookupError:
                return 0
            time.sleep(0.02)
        try:
            os.killpg(child_pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
        kill_end = time.monotonic() + 5.0
        while time.monotonic() < kill_end:
            _reap_nonblocking()
            try:
                os.killpg(child_pid, 0)
            except ProcessLookupError:
                return 0
            time.sleep(0.02)
        return 1

    # Linux: subreaper + /proc descendant sweep guarantees even setsid/setpgid orphans exit.
    _reap_nonblocking()
    descendants = _linux_descendants(my_pid)
    if descendants and graceful_seconds > 0:
        _signal_descendants(descendants, signal.SIGTERM, my_pgid, my_sid)
        soft_end = time.monotonic() + graceful_seconds
        while time.monotonic() < soft_end:
            echild = _reap_nonblocking()
            descendants = _linux_descendants(my_pid)
            if not descendants and echild:
                return 0
            time.sleep(0.02)

    hard_end = time.monotonic() + 5.0
    while True:
        echild = _reap_nonblocking()
        descendants = _linux_descendants(my_pid)
        if not descendants and echild:
            return 0
        if descendants:
            _signal_descendants(descendants, signal.SIGKILL, my_pgid, my_sid)
        try:
            if child_pid > 1 and child_pid != my_pgid:
                os.killpg(child_pid, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
        if time.monotonic() >= hard_end:
            _reap_nonblocking()
            return len(_linux_descendants(my_pid))
        time.sleep(0.02)


def _mutant_key(mutant: dict) -> tuple:
    span = mutant.get("span") or {}
    start = span.get("start") or {}
    end = span.get("end") or {}
    return (
        mutant.get("file", ""),
        start.get("line", 0),
        start.get("column", 0),
        end.get("line", 0),
        end.get("column", 0),
        mutant.get("name", ""),
    )


def _mutant_where(mutant: dict) -> tuple[str, str]:
    fn_info = mutant.get("function") or {}
    return (
        mutant.get("file", "(unknown)"),
        fn_info.get("function_name", "(no function)"),
    )


def _tail_excerpt(log_path: Path, max_lines: int = 25, max_chars: int = 2500) -> str:
    try:
        text = log_path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""
    lines = text.splitlines()
    excerpt = "\n".join(lines[-max_lines:]).strip()
    if len(excerpt) > max_chars:
        excerpt = excerpt[-max_chars:]
    return excerpt


def analyze_results(
    mutants_out: Path,
    log_path: Path,
    *,
    cargo_mutants_exit: int | None,
    timed_out: bool,
    interrupted_signal: int | None,
    elapsed_seconds: float,
    remaining_processes: int,
) -> dict:
    """Analyze mutants.out + run status into a structured result dictionary."""
    counts = {
        "planned": None,
        "caught": 0,
        "missed": 0,
        "mutant_timeout": 0,
        "unviable": 0,
        "not_tried": 0,
        "other": 0,
    }
    baseline_status: str | None = None
    by_function: list[dict] = []
    parse_error: str | None = None

    mutants_json = mutants_out / "mutants.json"
    outcomes_json = mutants_out / "outcomes.json"
    has_out_dir = mutants_out.is_dir()

    planned_map: dict[tuple, tuple[str, str]] = {}
    if mutants_json.is_file():
        try:
            planned_list = json.loads(mutants_json.read_text(encoding="utf-8"))
            if not isinstance(planned_list, list):
                raise ValueError("mutants.json is not a JSON list")
            for mutant in planned_list:
                planned_map[_mutant_key(mutant)] = _mutant_where(mutant)
            counts["planned"] = len(planned_map)
        except (OSError, ValueError, TypeError, KeyError) as exc:
            parse_error = f"cannot parse mutants.json ({type(exc).__name__}: {exc})"

    outcome_by_key: dict[tuple, str] = {}
    if outcomes_json.is_file() and parse_error is None:
        try:
            outcomes_doc = json.loads(outcomes_json.read_text(encoding="utf-8"))
            rows = outcomes_doc["outcomes"]
            if not isinstance(rows, list):
                raise ValueError("outcomes.json outcomes is not a list")
            for row in rows:
                scenario = row["scenario"]
                summary = row["summary"]
                if scenario == "Baseline":
                    baseline_status = str(summary)
                    continue
                if isinstance(scenario, dict) and "Mutant" in scenario:
                    mutant = scenario["Mutant"]
                    key = _mutant_key(mutant)
                    if key not in planned_map:
                        planned_map[key] = _mutant_where(mutant)
                    outcome_by_key[key] = str(summary)
        except (OSError, ValueError, TypeError, KeyError) as exc:
            parse_error = f"cannot parse outcomes.json ({type(exc).__name__}: {exc})"

    if planned_map:
        counts["planned"] = len(planned_map)
        grouped: dict[tuple[str, str], collections.Counter] = collections.defaultdict(
            collections.Counter
        )
        for key, where in planned_map.items():
            outcome = outcome_by_key.get(key)
            if outcome is None:
                bucket = "not_tried"
            elif outcome == "CaughtMutant":
                bucket = "caught"
            elif outcome == "MissedMutant":
                bucket = "missed"
            elif outcome == "Timeout":
                bucket = "mutant_timeout"
            elif outcome == "Unviable":
                bucket = "unviable"
            else:
                bucket = "other"
            counts[bucket] += 1
            grouped[where][bucket] += 1
        for (file_path, fn_name), c in sorted(
            grouped.items(),
            key=lambda item: (
                -item[1]["missed"],
                -item[1]["mutant_timeout"],
                -item[1]["not_tried"],
                item[0],
            ),
        ):
            by_function.append(
                {
                    "file": file_path,
                    "function": fn_name,
                    "caught": c["caught"],
                    "missed": c["missed"],
                    "mutant_timeout": c["mutant_timeout"],
                    "unviable": c["unviable"],
                    "not_tried": c["not_tried"],
                    "other": c["other"],
                }
            )

    def _counts_phrase() -> str:
        if counts["planned"] is None:
            return "killed before mutants were listed (0 caught, 0 missed)"
        return (
            f"{counts['planned']} planned: {counts['caught']} caught, "
            f"{counts['missed']} missed, {counts['mutant_timeout']} timed out, "
            f"{counts['unviable']} unviable, {counts['not_tried']} not tried"
            + (f", {counts['other']} other" if counts["other"] else "")
        )

    log_text = ""
    try:
        log_text = log_path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        pass
    no_mutants_logged = any(
        marker in log_text
        for marker in ("No mutants to filter", "Found 0 mutants", "Diff file is empty")
    )

    error_excerpt = ""

    if interrupted_signal is not None:
        status = "interrupted"
        exit_code = 128 + interrupted_signal
        note = f" ({parse_error})" if parse_error else ""
        summary = (
            f"INTERRUPTED by signal {interrupted_signal} after {elapsed_seconds:.1f}s "
            f"({remaining_processes} child processes left). {_counts_phrase()}.{note}"
        )
    elif timed_out:
        status = "timed_out"
        exit_code = EXIT_TIMEOUT
        note = f" ({parse_error})" if parse_error else ""
        summary = (
            f"TIMED OUT at {HARD_TIMEOUT_SECONDS}s limit "
            f"(elapsed {elapsed_seconds:.1f}s; {remaining_processes} child processes left). "
            f"Result before timeout: {_counts_phrase()}.{note}"
        )
    elif parse_error is not None:
        status = "build_failed"
        exit_code = EXIT_FAILED
        summary = f"FAILED: {parse_error}."
        error_excerpt = _tail_excerpt(log_path)
    elif not has_out_dir:
        if cargo_mutants_exit == 0 and no_mutants_logged:
            status = "no_mutants"
            exit_code = EXIT_PASSED
            counts["planned"] = 0
            summary = "NO MUTANTS: 0 mutants matched the diff/scope; nothing to test."
        else:
            status = "build_failed"
            exit_code = EXIT_FAILED
            summary = (
                f"FAILED: cargo-mutants exited with code {cargo_mutants_exit} "
                "before producing mutants.out (build or parse failed)."
            )
            error_excerpt = _tail_excerpt(log_path)
    elif counts["planned"] == 0 and cargo_mutants_exit == 0 and baseline_status in (None, "Success"):
        status = "no_mutants"
        exit_code = EXIT_PASSED
        summary = "NO MUTANTS: 0 mutants matched the diff/scope; nothing to test."
    elif baseline_status != "Success":
        status = "build_failed"
        exit_code = EXIT_FAILED
        summary = (
            f"FAILED: baseline did not succeed (baseline={baseline_status!r}, "
            f"exit={cargo_mutants_exit}). {_counts_phrase()}."
        )
        error_excerpt = _tail_excerpt(log_path)
    elif (
        counts["missed"] > 0
        or counts["mutant_timeout"] > 0
        or counts["not_tried"] > 0
        or counts["other"] > 0
    ):
        status = "completed_with_findings"
        exit_code = EXIT_FINDINGS
        summary = f"NOT ALL NOTICED: {_counts_phrase()}."
    elif counts["caught"] == 0:
        status = "build_failed"
        exit_code = EXIT_FAILED
        summary = f"FAILED: no mutant was caught by tests ({_counts_phrase()})."
        error_excerpt = _tail_excerpt(log_path)
    elif cargo_mutants_exit != 0:
        status = "build_failed"
        exit_code = EXIT_FAILED
        summary = (
            f"FAILED: cargo-mutants exited with code {cargo_mutants_exit}. "
            f"{_counts_phrase()}."
        )
        error_excerpt = _tail_excerpt(log_path)
    else:
        status = "passed"
        exit_code = EXIT_PASSED
        summary = f"PASSED: {_counts_phrase()}."

    if remaining_processes != 0 and exit_code == EXIT_PASSED:
        status = "build_failed"
        exit_code = EXIT_FAILED
        summary = (
            f"FAILED: {remaining_processes} child process(es) remained after run. "
            f"{_counts_phrase()}."
        )

    return {
        "status": status,
        "exit_code": exit_code,
        "baseline_status": baseline_status,
        "counts": counts,
        "by_function": by_function,
        "summary": summary,
        "error_excerpt": error_excerpt,
    }


def _build_mutants_cmd(
    cargo_mutants_bin: str,
    args: argparse.Namespace,
    cargo_test_args: list[str],
    diff_file: Path,
    out_parent: Path,
) -> list[str]:
    cmd = [
        cargo_mutants_bin,
        "mutants",
        "--no-config",
        "--cap-lints=true",
        "--in-diff",
        str(diff_file),
        "--output",
        str(out_parent),
    ]
    for item in args.files:
        cmd.extend(["--file", item])
    for item in args.excludes:
        cmd.extend(["--exclude", item])
    for item in args.examine_re:
        cmd.extend(["--re", item])
    for item in args.exclude_re:
        cmd.extend(["--exclude-re", item])
    for item in args.packages:
        cmd.extend(["--package", item])
    for item in args.test_packages:
        cmd.extend(["--test-package", item])
    if args.test_workspace is not None:
        cmd.extend(["--test-workspace", args.test_workspace])
    if args.jobs is not None:
        cmd.extend(["--jobs", str(args.jobs)])
    if args.features is not None:
        cmd.extend(["--features", args.features])
    if args.no_default_features:
        cmd.append("--no-default-features")
    if args.all_features:
        cmd.append("--all-features")
    if cargo_test_args:
        cmd.append("--")
        cmd.extend(cargo_test_args)
    return cmd


def main(argv: list[str] | None = None) -> int:
    launch_monotonic = time.monotonic()
    deadline = launch_monotonic + HARD_TIMEOUT_SECONDS
    started_at = _utc_now()

    try:
        args, cargo_test_args = parse_cli(sys.argv[1:] if argv is None else argv)
    except SystemExit as exc:
        return int(exc.code) if isinstance(exc.code, int) else EXIT_USAGE

    try:
        feature_id = normalize_feature_id(args.feature_id)
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return EXIT_USAGE

    feature_dir = STATE_DIR / feature_id
    if feature_dir.exists():
        return _print_refusal(feature_id, feature_dir)

    timeout_bin = _find_timeout_binary()
    if timeout_bin is None:
        print("error: GNU/uutils 'timeout' command not found in PATH", file=sys.stderr)
        return EXIT_USAGE

    cargo_mutants_bin = shutil.which("cargo-mutants")
    if cargo_mutants_bin is None:
        print("error: 'cargo-mutants' not found in PATH", file=sys.stderr)
        return EXIT_USAGE

    cwd = Path.cwd()
    explicit_diff = Path(args.diff).resolve() if args.diff is not None else None
    try:
        repo_root, resolved_base, git_head, git_branch = _resolve_repo_and_base(
            cwd, args.base, args.diff, deadline
        )
        diff_bytes, warnings = _load_diff_bytes(repo_root, resolved_base, explicit_diff, deadline)
    except (ValueError, subprocess.TimeoutExpired) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return EXIT_USAGE

    for warn in warnings:
        print(f"warning: {warn}", file=sys.stderr)

    # Atomically claim this feature's single launch BEFORE starting the run.
    STATE_DIR.mkdir(parents=True, mode=0o700, exist_ok=True)
    try:
        os.mkdir(feature_dir, 0o700)
    except FileExistsError:
        return _print_refusal(feature_id, feature_dir)

    diff_file = feature_dir / "scope.diff"
    out_parent = feature_dir / "out"
    mutants_out = out_parent / "mutants.out"
    log_path = feature_dir / "run.log"
    record_path = feature_dir / "record.json"

    out_parent.mkdir(mode=0o700, exist_ok=True)
    diff_file.write_bytes(diff_bytes)

    mutants_cmd = _build_mutants_cmd(
        cargo_mutants_bin, args, cargo_test_args, diff_file, out_parent
    )

    record = {
        "schema_version": 1,
        "feature_id": feature_id,
        "status": "running",
        "exit_code": None,
        "started_at": started_at,
        "finished_at": None,
        "elapsed_seconds": None,
        "timeout_seconds": HARD_TIMEOUT_SECONDS,
        "timed_out": False,
        "pid": os.getpid(),
        "remaining_processes": None,
        "repo_root": str(repo_root),
        "git_head": git_head,
        "git_branch": git_branch,
        "base_ref": resolved_base,
        "scope": {
            "diff_source": str(explicit_diff) if explicit_diff is not None else "git-diff",
            "files": args.files,
            "excludes": args.excludes,
            "re": args.examine_re,
            "exclude_re": args.exclude_re,
            "packages": args.packages,
            "test_packages": args.test_packages,
            "test_workspace": args.test_workspace,
            "jobs": args.jobs,
            "features": args.features,
            "no_default_features": args.no_default_features,
            "all_features": args.all_features,
            "cargo_test_args": cargo_test_args,
        },
        "command": mutants_cmd,
        "cargo_mutants_exit_code": None,
        "baseline_status": None,
        "counts": None,
        "by_function": [],
        "summary": "Run in progress.",
        "log_path": str(log_path),
        "mutants_out_path": str(mutants_out),
        "error_excerpt": "",
    }
    _write_json_atomic(record_path, record)

    _enable_child_subreaper()

    scratch_tmp = Path(tempfile.mkdtemp(prefix=f"ferrmes-mutants-{feature_id}-"))
    child_env = os.environ.copy()
    child_env["TMPDIR"] = str(scratch_tmp)
    child_env.setdefault("CARGO_PROFILE_DEV_DEBUG", "0")
    child_env.pop("CARGO_MUTANTS_OUTPUT", None)

    prev_int = signal.getsignal(signal.SIGINT)
    prev_term = signal.getsignal(signal.SIGTERM)

    def _on_signal(signum: int, _frame) -> None:
        raise _Cancelled(signum)

    signal.signal(signal.SIGINT, _on_signal)
    signal.signal(signal.SIGTERM, _on_signal)

    proc: subprocess.Popen[bytes] | None = None
    cargo_mutants_exit: int | None = None
    timed_out = False
    interrupted_signal: int | None = None
    remaining_processes = 0

    try:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            timed_out = True
            log_path.write_text("Timed out before cargo-mutants started.\n", encoding="utf-8")
        else:
            kill_grace = min(MAX_KILL_GRACE_SECONDS, max(0.2, remaining / 4.0))
            soft_limit = max(0.05, remaining - kill_grace)
            timeout_cmd = [
                timeout_bin,
                "--verbose",
                "--kill-after",
                f"{kill_grace:.3f}s",
                f"{soft_limit:.3f}s",
                *mutants_cmd,
            ]
            with open(log_path, "wb") as log_handle:
                proc = subprocess.Popen(
                    timeout_cmd,
                    cwd=repo_root,
                    env=child_env,
                    stdin=subprocess.DEVNULL,
                    stdout=log_handle,
                    stderr=subprocess.STDOUT,
                    start_new_session=True,
                )
                try:
                    cargo_mutants_exit = proc.wait(timeout=remaining + 5.0)
                except subprocess.TimeoutExpired:
                    timed_out = True
            if not timed_out and cargo_mutants_exit is not None:
                if cargo_mutants_exit == EXIT_TIMEOUT:
                    timed_out = True
                elif cargo_mutants_exit in (137, -signal.SIGKILL):
                    log_text = log_path.read_text(encoding="utf-8", errors="replace")
                    if "timeout: sending signal" in log_text or time.monotonic() >= deadline - 0.5:
                        timed_out = True
    except _Cancelled as cancel:
        interrupted_signal = cancel.signum
    finally:
        if proc is not None:
            graceful = 0.0 if timed_out else 0.4
            remaining_processes = cleanup_descendants(proc.pid, graceful_seconds=graceful)
            if proc.poll() is None:
                try:
                    proc.wait(timeout=1.0)
                except subprocess.TimeoutExpired:
                    pass
        if remaining_processes == 0:
            shutil.rmtree(scratch_tmp, ignore_errors=True)
        signal.signal(signal.SIGINT, prev_int)
        signal.signal(signal.SIGTERM, prev_term)

    elapsed = time.monotonic() - launch_monotonic
    analysis = analyze_results(
        mutants_out,
        log_path,
        cargo_mutants_exit=cargo_mutants_exit,
        timed_out=timed_out,
        interrupted_signal=interrupted_signal,
        elapsed_seconds=elapsed,
        remaining_processes=remaining_processes,
    )

    record.update(
        {
            "status": analysis["status"],
            "exit_code": analysis["exit_code"],
            "finished_at": _utc_now(),
            "elapsed_seconds": round(elapsed, 3),
            "timed_out": timed_out,
            "remaining_processes": remaining_processes,
            "cargo_mutants_exit_code": cargo_mutants_exit,
            "baseline_status": analysis["baseline_status"],
            "counts": analysis["counts"],
            "by_function": analysis["by_function"],
            "summary": analysis["summary"],
            "error_excerpt": analysis["error_excerpt"],
        }
    )
    _write_json_atomic(record_path, record)

    print(format_record(record))
    return int(analysis["exit_code"])


if __name__ == "__main__":
    raise SystemExit(main())
