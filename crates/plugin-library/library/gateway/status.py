# Copied from Hermes Agent v1.0.8, file gateway/status.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Gateway runtime status helpers: PID/lock/marker files under ``{HERMES_HOME}`` (one set per
home/profile) that tell whether the gateway daemon is running."""

import contextlib
import json
import logging
import math
import os
import re
import signal
import sys
from dataclasses import dataclass
from datetime import datetime, UTC
from pathlib import Path
from typing import Any, NamedTuple, Optional
from hermes_dir_acl import make_user_dir
from gateway.status_inline_source import command_line_runs_inline_source, inline_bootstrap_argv, inline_source_flag_index
from hermes_constants import _get_platform_default_hermes_home, get_hermes_home, get_process_hermes_home, profile_layout_name
from hermes_cli._subprocess_compat import pid_exists_stdlib, process_start_time_stdlib
from gateway.status_lock_dir import unusable_lock_dir, unusable_lock_dir_recovered
from gateway.status_taskkill import taskkill_tree
from utils import atomic_json_write

_RUNTIME_STATUS_FILE = "gateway_state.json"
_LOCKS_DIRNAME = "gateway-locks"
_IS_WINDOWS = sys.platform == "win32"
logger = logging.getLogger(__name__)


class StormInfo(NamedTuple):
    """Respawn-storm check result: start count, window, and backoff to sleep."""

    count: int
    window_s: float
    backoff_s: float


def record_start_and_check_storm(
    max_starts: int = 5, window_s: float = 120.0, *, backoff_cap_s: float = 300.0
) -> Optional[StormInfo]:
    """Record this start; :class:`StormInfo` when > ``max_starts`` landed in ``window_s``.
    Best-effort: a broken ``gateway-starts.log`` ledger is logged and swallowed, never fatal."""
    try:
        path = get_hermes_home() / "gateway-starts.log"
        make_user_dir(path.parent, parents=True, exist_ok=True)
        now = datetime.now(UTC).timestamp()
        existing: list[float] = []
        if path.exists():
            for line in path.read_text(encoding="utf-8-sig").splitlines():
                line = line.strip()
                if not line:
                    continue
                try:
                    existing.append(float(line))
                except ValueError:
                    pass  # corrupt/truncated ledger line — skip, never fatal
        existing.append(now)
        recent = [ts for ts in existing if now - ts <= window_s]
        # Ring-buffer the persisted file so it stays bounded.
        to_write = existing[-max(max_starts * 4, 40):]
        tmp = path.with_suffix(".tmp")
        tmp.write_text("\n".join(repr(ts) for ts in to_write) + "\n", encoding="utf-8")
        os.replace(tmp, path)
        if len(recent) <= max_starts:
            return None
        backoff = min(backoff_cap_s, 5.0 * (2 ** min(len(recent) - max_starts, 6)))
        return StormInfo(count=len(recent), window_s=window_s, backoff_s=backoff)
    except Exception as _e:
        logger.debug("respawn-storm breaker bookkeeping failed (non-fatal): %s", _e)
        return None


def _get_process_hermes_home() -> Path:
    """Launch-home HERMES_HOME for identity files (PID, lock, status, markers):
    ``get_hermes_home()`` honors the per-session ``_HERMES_HOME_OVERRIDE`` and would misroute
    them."""
    return get_process_hermes_home()


def _canonical_hermes_home(path: Path | str) -> Path:
    """Stable absolute HERMES_HOME path for persisted identity data."""
    return Path(path).expanduser().resolve(strict=False)


def _same_hermes_home(left: Path | str, right: Path | str) -> bool:
    """Compare HERMES_HOME paths with the host platform's case semantics."""
    left_c = os.path.normcase(str(_canonical_hermes_home(left)))
    return left_c == os.path.normcase(str(_canonical_hermes_home(right)))


def recorded_gateway_home_conflicts(
    record: Optional[dict[str, Any]], *, expected_home: Optional[Path | str] = None
) -> bool:
    """True when a persisted gateway record names a DIFFERENT HERMES_HOME (cross-profile kill guard:
    profile B's stop must never SIGTERM profile A). ``expected_home`` overrides the comparison base.
    Legacy records without ``hermes_home`` prove nothing -> False; a comparison failure fails
    closed -> True."""
    recorded_home = record.get("hermes_home") if isinstance(record, dict) else None
    if not isinstance(recorded_home, str) or not recorded_home.strip():
        return False
    try:
        base = expected_home if expected_home is not None else _get_process_hermes_home()
        return not _same_hermes_home(recorded_home, base)
    except Exception:
        return True


def _profile_label_for_home(home: Path | str) -> Optional[str]:
    """Best-effort label: ``<root>/profiles/<name>`` -> name, root home -> "default", else None."""
    from hermes_constants import PROFILE_ID_RE

    try:
        canonical = _canonical_hermes_home(home)
    except Exception:
        return None
    if canonical.parent.name == "profiles" and PROFILE_ID_RE.match(canonical.name):
        return canonical.name
    import hermes_constants
    default_homes = (hermes_constants.get_default_hermes_root, _get_platform_default_hermes_home)
    for default_home in default_homes:
        with contextlib.suppress(Exception):
            if _same_hermes_home(canonical, default_home()):
                return "default"
    return None


def scoped_lock_owner_label(record: Optional[dict[str, Any]]) -> Optional[str]:
    """Profile label of a scoped-lock owner (None: PID-only wording): the validated ``profile``
    field stamped by :func:`acquire_scoped_lock`, else inferred from ``hermes_home`` (old locks)."""
    from hermes_constants import PROFILE_ID_RE

    if not isinstance(record, dict):
        return None
    profile = record.get("profile")
    if isinstance(profile, str) and PROFILE_ID_RE.match(profile.strip()):
        return profile.strip()
    home = record.get("hermes_home")
    return _profile_label_for_home(home) if isinstance(home, str) and home.strip() else None


def _get_runtime_status_path() -> Path:
    return _get_process_hermes_home() / _RUNTIME_STATUS_FILE


def _get_lock_dir() -> Path:
    """Cross-profile rendezvous dir for machine-local locks; ``HERMES_GATEWAY_LOCK_DIR`` overrides.

    Scope is the **OS user**, not the kernel host: separate users have separate ``$HOME``s,
    separate ``~/.hermes`` profile roots and separate credentials, so "one gateway per host"
    means "one per host per OS user". Holds the token-scoped locks (:func:`acquire_scoped_lock`)
    and the host-role lock + rendezvous record (``gateway/host_rendezvous.py``); the per-home
    ``gateway.pid``/``gateway.lock`` above deliberately stay under each profile's HERMES_HOME.
    """
    override = os.getenv("HERMES_GATEWAY_LOCK_DIR")
    if override:
        return Path(override)
    # XDG spec: a relative $XDG_STATE_HOME is INVALID and must be ignored. Honouring one made the
    # lock dir CWD-relative, so two serves started from different directories shared no singleton.
    state_home_env = os.getenv("XDG_STATE_HOME") or ""
    state_home = Path(state_home_env) if os.path.isabs(state_home_env) else Path.home() / ".local" / "state"
    return state_home / "hermes" / _LOCKS_DIRNAME


# Epochs before 2000-01-01 are corrupt/hand-edited state (e.g. an accidental 0).
_EPOCH_MIN_PLAUSIBLE = 946684800.0  # 2000-01-01T00:00:00Z


def normalize_updated_at(value: Any) -> Optional[str]:
    """Coerce a persisted ``updated_at`` (ISO string, legacy epoch, hand edit, garbage) to the
    RFC3339 ``string | null`` that ``/api/status`` promises. ``str``: iff fromisoformat parses
    (trailing ``Z`` tolerated; naive -> UTC). Epoch: before 2000-01-01, > 1 day ahead or
    non-finite -> None. ``bool``/other -> None."""
    if isinstance(value, str):
        raw = value.strip()
        # Python < 3.11 fromisoformat rejects a trailing 'Z'; tolerate it.
        if raw.endswith(("Z", "z")):
            raw = raw[:-1] + "+00:00"
        try:
            parsed = datetime.fromisoformat(raw)
        except ValueError:
            return None
        return (parsed if parsed.tzinfo else parsed.replace(tzinfo=UTC)).isoformat()
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        seconds = float(value)
        now = datetime.now(UTC).timestamp()
        if not math.isfinite(seconds) or seconds < _EPOCH_MIN_PLAUSIBLE or seconds > now + 86400:
            return None
        try:
            return datetime.fromtimestamp(seconds, tz=UTC).isoformat()
        except (OverflowError, OSError, ValueError):
            return None
    return None


# ``exit_reason`` values the out-of-loop watchdogs (gateway/shutdown_watchdog.py) stamp together with
# ``gateway_state: degraded`` right before they hard-exit a wedged process (#113372).
WATCHDOG_EXIT_REASONS = frozenset({"loop_liveness_watchdog", "shutdown_watchdog"})


def is_watchdog_exit_reason(reason: Any) -> bool:  # str check first: an unhashable one would raise
    return isinstance(reason, str) and reason in WATCHDOG_EXIT_REASONS


def retained_gateway_state(runtime: Any) -> str:
    """What a NOT-running gateway's retained ``gateway_state.json`` says about it now:
    ``"startup_failed"`` (or a watchdog-stamped ``"degraded"``) only while the operator still
    wants it running, else ``"stopped"``.

    ``hermes gateway stop`` keeps the last ``startup_failed`` + ``exit_reason`` on disk for
    diagnostics and records the durable stop intent as ``desired_state``; a profile the operator
    stopped is "stopped", not a current failure. A watchdog exit (``degraded`` + an exit_reason in
    ``WATCHDOG_EXIT_REASONS``) is the same kind of current failure as ``startup_failed`` and is kept
    under the same rule, so the dashboard agrees with ``hermes gateway status``. Any other retained
    state of a dead process (``running``, ``starting``, missing) is just "stopped". Shared by
    ``/api/status`` and ``/api/messaging/platforms`` so the sidebar strip and the Channels page
    cannot disagree."""
    rt = runtime if isinstance(runtime, dict) else {}
    if rt.get("desired_state") != "stopped":
        if rt.get("gateway_state") == "startup_failed":
            return "startup_failed"
        if rt.get("gateway_state") == "degraded" and rt.get("exit_reason") in WATCHDOG_EXIT_REASONS:
            return "degraded"
    return "stopped"


def terminate_pid(
    pid: int, *, force: bool = False, expected_start_time: Optional[float] = None
) -> None:
    """Terminate a PID; POSIX SIGTERM/SIGKILL, Windows taskkill /T /F for force. Identity guard:
    Windows ``force`` REQUIRES a matching ``expected_start_time`` (taskkill on a recycled PID has
    killed svchost.exe); POSIX optional, but a provided mismatch refuses the kill everywhere.

    On POSIX an expectation is optional, but when the caller provides one and it no longer matches the live
    process, the kill is refused on every platform — a mismatched fingerprint always means the PID was
    recycled. See #89614.
    """
    if force and (_IS_WINDOWS or expected_start_time is not None):
        if expected_start_time is None:
            raise OSError(f"refusing to force-kill PID {pid} without a process start-time guard")
        current_start_time = _get_process_start_time(pid)
        if current_start_time is None:
            raise OSError(f"refusing to force-kill PID {pid}; process start time is unavailable")
        try:
            if not _start_times_agree(current_start_time, expected_start_time):
                raise OSError(f"refusing to force-kill PID {pid}; process identity changed")
        except (TypeError, ValueError) as exc:
            raise OSError(f"refusing to force-kill PID {pid}; malformed start time") from exc
    if not (force and _IS_WINDOWS):
        os.kill(pid, signal.SIGTERM if not force else getattr(signal, "SIGKILL", signal.SIGTERM))
        return
    taskkill_tree(pid)


def _start_times_agree(current: Any, *recorded: Any) -> bool:
    """Same process object: all fingerprints > 0 and within 1ms of ``current``; raises on junk."""
    cur = float(current)
    return cur > 0 and all(r > 0 and abs(r - cur) <= 0.001 for r in map(float, recorded))


# Same-host start-time readings can drift by ~1 s between the claim-time and a later liveness read
# (macOS ``kern.boottime`` adjustment, #117505). Both fingerprint scales are ×100 (Linux /proc ticks,
# psutil centiseconds), so 200 means 2 s on either platform — a recycled PID is essentially never
# that close to the original's start time.
START_TIME_DRIFT_TOLERANCE = 200


def start_time_fingerprints_match(recorded: Any, current: Any, tolerance: int = START_TIME_DRIFT_TOLERANCE) -> bool:
    """Liveness-reconciliation comparator for :func:`get_process_start_time` fingerprints: the
    recorded owner and the current reading are the same incarnation when they agree within
    ``tolerance``. Raises on junk; callers decide what an unreadable (``None``) side means."""
    return abs(int(current) - int(recorded)) <= tolerance


def _get_process_start_time(pid: int) -> Optional[int]:
    """Return a stable per-process start-time fingerprint, or None.

    Used as a PID-reuse guard: a ``(pid, start_time)`` pair uniquely identifies
    a process, so a recycled PID (same number, different process) yields a
    different value and is never mistaken for the original.

    On Linux this is field 22 of ``/proc/<pid>/stat`` (start time in clock
    ticks since boot, an int).  On platforms without ``/proc`` (macOS, Windows)
    we fall back to ``psutil.Process(pid).create_time()`` — a float epoch
    timestamp — quantized to an int (centiseconds) for stable equality.

    The two sources are never mixed on a single platform: ``/proc`` always
    succeeds first on Linux, and always fails on macOS/Windows so psutil is
    always used there.  Because the guard only compares the value recorded at
    spawn against the live value *on the same host*, the differing units across
    platforms are irrelevant — only same-source equality matters.
    """
    ticks = process_start_time_stdlib(pid)
    if ticks is not None:
        return ticks

    # No /proc (macOS / Windows): psutil, quantized to centiseconds for stable equality.
    # process_birth: macOS's clock-step-stable kernel start (#140580); unchanged with no step.
    try:
        import psutil  # type: ignore
        from hermes_cli.process_identity import process_birth
        return round(process_birth(psutil.Process(pid)) * 100)
    except Exception:
        return None


def get_process_start_time(pid: int) -> Optional[int]:
    """Public wrapper for retrieving a process start time when available."""
    return _get_process_start_time(pid)


def _profile_name_for_home(profile_home: Path) -> Optional[str]:
    """Profile id for ``<root>/profiles/<name>`` (``..`` applied); None for the root/default home (bare gateway)."""
    return profile_layout_name(profile_home)


def profile_flag_value(command: str) -> Optional[str]:
    """Lowercased ``-p``/``--profile`` argument of a case-preserved command line (a bootstrap's interpreter
    ``-P`` is no ``-p``, #127865), or None. Token equality: ``-p ops`` must not claim ``-p ops-2``."""
    tokens = [t.lower() for t in inline_bootstrap_argv(command.split()) or command.split()]
    for i, tok in enumerate(tokens):
        if tok.startswith("--profile="):
            return tok.partition("=")[2]
        if tok in ("-p", "--profile") and i + 1 < len(tokens):
            return tokens[i + 1]
    return None


_HERMES_HOME_ASSIGNMENT_RE = re.compile(r"(?:^|\s)hermes_home=(?:\"([^\"]*)\"|'([^']*)'|(\S+))")


def hermes_home_assignments(command: str) -> list[str]:
    """Values of every ``HERMES_HOME=<value>`` assignment in ``command`` (the caller lowercases
    and normalizes separators). Values are token-bounded, quotes stripped: the substring test
    this replaces let ``HERMES_HOME=/root/profiles/ops`` claim a ``/root/profiles/ops2`` gateway.
    The name is token-bounded too (``FOO=hermes_home=/x`` is not an assignment), and a trailing
    separator on the value is stripped -- ``HERMES_HOME=/root/.hermes/`` (systemd ``Environment=``
    or a shell wrapper spelling) is the same home as ``/root/.hermes``; callers strip the profile
    home the same way."""
    return [
        next(g for g in m.groups() if g is not None).rstrip("/")
        for m in _HERMES_HOME_ASSIGNMENT_RE.finditer(command)
    ]


def command_line_names_hermes_home(command_lc: str, home_lc: str) -> bool:
    """True when ``command_lc`` carries ``HERMES_HOME=<home_lc>`` (both lowercased, ``/``-separated,
    no trailing separator). Argv reaches us space-joined, so an unquoted value with a space in it
    (``HERMES_HOME=C:/Users/John Doe/.hermes``) is cut at the space by the token parser; a
    token-bounded literal match of the whole home recovers that spelling."""
    if home_lc in hermes_home_assignments(command_lc):
        return True
    return re.search(rf"(?:^|\s)hermes_home={re.escape(home_lc)}/?(?=\s|$)", command_lc) is not None


def _read_json_file(path: Path, *, bare_pid_ok: bool = False) -> Optional[dict[str, Any]]:
    """JSON object at ``path``, or None when absent/empty/unreadable/invalid. ``bare_pid_ok`` also
    accepts legacy bare-integer PID files as ``{"pid": N}``."""
    try:
        raw = path.read_text(encoding="utf-8-sig").strip()
    except (OSError, UnicodeDecodeError):
        # OSError: file vanished or permission flipped between exists() and
        # read. UnicodeDecodeError: file holds non-UTF-8 / binary garbage
        # (a truncated or clobbered status file). Either way it's unusable.
        return None
    if not raw:
        return None
    try:
        payload = json.loads(raw)
    except json.JSONDecodeError:
        payload = None
        if bare_pid_ok:
            with contextlib.suppress(ValueError):
                payload = int(raw)
    if bare_pid_ok and isinstance(payload, int):
        return {"pid": payload}
    return payload if isinstance(payload, dict) else None


def _pid_from_record(record: Optional[dict[str, Any]], key: str = "pid") -> Optional[int]:
    try:
        return int(record[key]) if record is not None else None
    except (KeyError, TypeError, ValueError):
        return None


def _start_times_conflict(recorded_start: Any, current_start: Any) -> bool:
    """PID-reuse guard: True only when BOTH start times are known and differ."""
    return None not in (recorded_start, current_start) and current_start != recorded_start


def _live_pid_from_record(record: Optional[dict[str, Any]]) -> Optional[int]:
    """Record's PID when it is alive and passes the start-time PID-reuse guard, else None."""
    pid = _pid_from_record(record)
    if pid is None or not _pid_exists(pid):
        return None
    if _start_times_conflict(record.get("start_time"), _get_process_start_time(pid)):
        return None
    return pid


def _pid_exists(pid: int) -> bool:
    """Cross-platform "is this PID alive" check that does NOT kill the target. CRITICAL on Windows:
    ``os.kill(pid, 0)`` sends ``CTRL_C_EVENT`` to the whole console group (bpo-14484), so prefer
    psutil, then ctypes ``OpenProcess`` (Windows) / ``os.kill(pid, 0)`` (POSIX). Zombies report
    dead: treating one as alive makes --replace wait forever under systemd Restart=always."""
    pid = int(pid)
    if os.name == "nt":
        # ctypes keeps psutil off this hot path (no zombies here). Not a GIL fix: pid_exists measured ~4 us; the
        # #142085 stall is Process.status() (process_identity). PID 0 is alive to psutil, dead here.
        return pid_exists_stdlib(pid)
    try:
        import psutil  # type: ignore
        try:
            # A zombie (defunct) process is still in the process table, so ``psutil.pid_exists()`` returns
            # True for it — but it is already dead: SIGKILL has no effect and it cannot be a running
            # gateway. Treating a zombie as alive makes ``--replace`` wait for the old PID to die (it never
            # does, until its parent reaps it), then abort with exit 1 — a silent crash loop under systemd
            # ``Restart=always``, which respawns the gateway before reaping the previous process (issue
            # #42126). Report zombies as dead so the takeover proceeds. Best-effort: any failure to read
            # status (partial/stub psutil, access denied, transient race) falls through to the authoritative
            # ``pid_exists()`` below rather than raising.
            if psutil.Process(pid).status() == psutil.STATUS_ZOMBIE:
                return False
        except getattr(psutil, "NoSuchProcess", ()):
            return False
        except Exception:
            pass
        return bool(psutil.pid_exists(pid))
    except ImportError:
        pass  # Fall through to stdlib fallback.
    return pid_exists_stdlib(pid)


def read_runtime_status(path: Optional[Path] = None) -> Optional[dict[str, Any]]:
    """Read ``gateway_state.json``; ``path`` lets callers inspect another profile's file."""
    return _read_json_file(path or _get_runtime_status_path())


# Max age of a ``gateway_state.json`` snapshot before its liveness claim is suspect: an older record
# outlived an ungracefully-killed writer (taskkill /F, OOM, power loss) — or, with the PID alive, the
# housekeeping thread that re-stamps ``updated_at`` every tick has wedged (#113372). 2x the 60 s
# housekeeping interval.
_RUNTIME_STATUS_STALE_TTL_S = 120


def runtime_status_is_stale(
    record: Optional[dict[str, Any]], ttl_s: int = _RUNTIME_STATUS_STALE_TTL_S
) -> bool:
    """True when the snapshot's ``updated_at`` is older than ``ttl_s`` (or missing/unparseable)."""
    return not isinstance(record, dict) or _marker_is_stale(record.get("updated_at") or "", ttl_s)


def runtime_status_heartbeat_age_s(record: Optional[dict[str, Any]]) -> Optional[int]:
    """Whole seconds since the snapshot's ``updated_at``; None when missing/unparseable (an
    unparseable stamp is a stale *file*, not a wedged heartbeat)."""
    updated_at = normalize_updated_at(record.get("updated_at")) if isinstance(record, dict) else None
    if not updated_at:
        return None
    return max(0, int((datetime.now(UTC) - datetime.fromisoformat(updated_at)).total_seconds()))


def runtime_status_pid_is_live(record: Optional[dict[str, Any]]) -> bool:
    """True when the snapshot's PID is alive and passes the start-time PID-reuse guard."""
    return _live_pid_from_record(record) is not None


def parse_active_agents(raw: Any) -> int:
    """Coerce ``active_agents`` to a non-negative int; shared by writer and both HTTP readers."""
    try:
        return max(0, int(raw))
    except (TypeError, ValueError):
        return 0


# Live, serving states: a valid begin-drain target. ``degraded`` is a serving gateway with a parked
# platform (a dead watchdog-stamped ``degraded`` is already excluded by ``gateway_running=False``).
_DRAINABLE_GATEWAY_STATES = frozenset({"running", "degraded"})


def derive_gateway_busy(*, gateway_running: bool, gateway_state: Any, active_agents: Any) -> bool:
    """Busy iff live, serving (``running``/``degraded``), and ``active_agents > 0`` -- the contract NAS gates on. Liveness
    keys off ``gateway_running``, NEVER ``updated_at`` (a stale heartbeat is a health warning, not death)."""
    if not derive_gateway_drainable(gateway_running=gateway_running, gateway_state=gateway_state):
        return False
    return parse_active_agents(active_agents) > 0


def derive_gateway_drainable(*, gateway_running: bool, gateway_state: Any) -> bool:
    """Drainable iff live and serving; independent of ``active_agents`` (idle drains finish)."""
    return bool(gateway_running) and gateway_state in _DRAINABLE_GATEWAY_STATES


@dataclass(frozen=True)
class GatewayLiveness:
    """Resolved gateway liveness for one dashboard surface. ``source``: which ladder rung answered
    (logging/tests; product code reads it only via ``status_served.local_liveness_pid``).
    ``probe_error``: a rung raised; lets fail-open callers tell "down" from "unknown"."""

    running: bool
    pid: Optional[int]
    source: str
    health_body: Optional[dict[str, Any]] = None
    probe_error: bool = False
    # The multiplexer's own ``gateway_state.json`` when the ``multiplexer`` rung answered: a served
    # profile writes no runtime record of its own, so its platform states live there under
    # ``<profile>:<platform>`` keys.
    runtime: Optional[dict[str, Any]] = None


def profile_name_for_home(profile_home: Path) -> Optional[str]:
    """Profile id of any Hermes home: ``<root>/profiles/<name>`` → ``<name>``, the default root →
    ``"default"``, anything else → None. Multiplex-only makes ``default`` an ordinary served
    profile, so reporting surfaces need a name for it too."""
    home = Path(profile_home)
    named = _profile_name_for_home(home)
    if named:
        return named
    try:
        from hermes_constants import get_default_hermes_root
        if home.resolve() == Path(get_default_hermes_root()).resolve():
            return "default"
    except Exception:
        return None
    return None


def shared_listener_mirror_platforms(runtime: Optional[dict[str, Any]], profile: str) -> dict[str, Any]:
    """Entries a served ``profile`` mirrors from the default; see ``gateway.status_served``."""
    from gateway.status_served import served_profile_mirror_platforms
    return served_profile_mirror_platforms(runtime, profile)


def profile_platforms_from_multiplexer(runtime: Optional[dict[str, Any]], profile: str) -> dict[str, Any]:
    """The ``<profile>:<platform>`` entries of a multiplexer record, re-keyed to bare platform names — the
    same shape a standalone gateway for ``profile`` writes into its own ``gateway_state.json`` — plus the
    default listener's api_server/webhook mirrors the profile is served through (``ingress_url`` set)."""
    plats = (runtime or {}).get("platforms")
    if not isinstance(plats, dict):
        return {}
    prefix = f"{profile}:"
    own = {key[len(prefix):]: value for key, value in plats.items()
           if isinstance(key, str) and key.startswith(prefix) and isinstance(value, dict)}
    if profile == "default":
        # The flat keys ARE the default's own adapters (a multiplex host's primary map is always
        # ``default``, whoever launched it; a standalone gateway writes only flat keys). Dropping
        # them projected ``{}`` for the one profile the record never prefixes → "Restart needed"
        # forever on /api/status and the Messaging card (#123088, #123869).
        own.update({key: value for key, value in plats.items()
                    if isinstance(key, str) and ":" not in key and isinstance(value, dict)})
    return {**shared_listener_mirror_platforms(runtime, profile), **own}


def _marker_is_stale(written_at: str, ttl_s: int) -> bool:
    try:
        age = datetime.now(UTC) - datetime.fromisoformat(written_at)
        return age.total_seconds() > ttl_s
    except (TypeError, ValueError):
        return True


def reap_gateway_children(children: list, *, parent_pid: int, timeout: float = 5.0) -> int:
    """Best-effort reap of a dead gateway's orphaned descendants (POSIX; surviving adapter
    subprocesses keep holding token locks); returns count signalled. Call only AFTER the parent is
    confirmed dead, with a :func:`_snapshot_gateway_children` snapshot. ``is_running()`` is
    identity-aware so a recycled child PID is never signalled; a child whose ppid still equals
    ``parent_pid`` is skipped (parent alive => not an orphan). SIGTERM, bounded wait, SIGKILL
    survivors. Never raises."""
    if _IS_WINDOWS or not children:
        return 0
    reaped = 0
    try:
        import psutil  # type: ignore
        live = []
        for child in children:
            try:
                if not child.is_running() or child.status() == psutil.STATUS_ZOMBIE:
                    continue
                if child.ppid() == parent_pid:
                    logger.debug("Skipping child PID %d of old gateway %d: parent still appears "
                                 "alive", child.pid, parent_pid)
                    continue
                child.terminate()
                live.append(child)
            except psutil.NoSuchProcess:
                continue
            except Exception:
                logger.debug("Could not terminate child PID %s of old gateway %d",
                             getattr(child, "pid", "?"), parent_pid, exc_info=True)
        if not live:
            return 0
        gone, alive = psutil.wait_procs(live, timeout=max(0.0, timeout))
        reaped = len(gone)
        for child in alive:
            try:
                child.kill()
                reaped += 1
            except Exception:
                logger.debug("Could not force-kill child PID %s of old gateway %d",
                             getattr(child, "pid", "?"), parent_pid, exc_info=True)
        if reaped:
            logger.info("Reaped %d orphaned child process(es) of replaced gateway PID %d.",
                        reaped, parent_pid)
    except Exception:
        logger.debug("Child reap for replaced gateway PID %d failed", parent_pid, exc_info=True)
    return reaped

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
