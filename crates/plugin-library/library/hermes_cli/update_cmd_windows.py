# Copied from Hermes Agent v1.0.8, file hermes_cli/update_cmd_windows.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Windows gateway lifecycle for ``hermes update``: pause/resume/cold-start the service, sweep venv holders, reap orphaned backends.

Split out of ``update_cmd.py``; names are re-imported there so ``hermes_cli.update_cmd.<name>`` still resolves/monkeypatches.
Origin helpers are imported lazily per function (no cycle; test patches on the origin stay effective).
"""

import os
import subprocess
from datetime import datetime, UTC
from pathlib import Path
from agent.deadline import poll_until


def _planned_stop_marker_path(profile_path: Path) -> Path:
    return Path(profile_path) / ".gateway-planned-stop.json"


def _write_update_planned_stop_marker(profile_path: Path, pid: int, *, start_time: int | None = None) -> bool:
    """Write a planned-stop marker into a specific profile home."""
    try:
        from gateway.status import _get_process_start_time
        from utils import atomic_json_write
        atomic_json_write(
            _planned_stop_marker_path(profile_path),
            {"target_pid": pid, "target_start_time": start_time if start_time is not None else _get_process_start_time(pid),
             "stopper_pid": os.getpid(), "written_at": datetime.now(UTC).isoformat()},
            indent=None, separators=(",", ":"),
        )
        return True
    except (OSError, PermissionError):
        return False


def _win_service(name: str):
    """``(psutil, service)`` for the named SCM service (psutil imported here so tests can stub the module)."""
    import psutil
    return psutil, psutil.win_service_get(name)


def _sc_exe(verb: str, name: str, service, settled_status: str) -> None:
    """``sc.exe <verb> <name>``; a non-zero exit is only an error when SCM doesn't already report *settled_status*."""
    result = subprocess.run(
        ["sc.exe", verb, name], capture_output=True, text=True, encoding="utf-8", errors="replace",
        timeout=10, check=False,
    )
    if result.returncode != 0 and service.status() != settled_status:
        detail = (result.stderr or result.stdout).strip()
        raise RuntimeError(detail or f"sc.exe {verb} failed with {result.returncode}")


def _original_process_is_alive(psutil, pid: int, create_time: float) -> bool:
    """Is the process with this exact ``(pid, create_time)`` identity still alive? AccessDenied/unknown reads
    True (fail closed: the venv may still be locked)."""
    try:
        current = float(psutil.Process(pid).create_time())
    except (psutil.NoSuchProcess, psutil.ZombieProcess):
        return False
    except Exception:
        return True
    return abs(current - create_time) <= 0.001


def _process_create_time(psutil, pid: int, label: str) -> float:
    """``create_time`` of *pid*; unreadable identity aborts the stop (RuntimeError)."""
    try:
        return float(psutil.Process(int(pid)).create_time())
    except Exception as exc:
        raise RuntimeError(f"Windows {label} process identity is unavailable before stop") from exc


def _verify_service_identities(psutil, name: str, service, expected_service_identity, expected_gateway_identity) -> None:
    """Refuse to stop *name* unless SCM state, service/gateway process identities and ancestry all still match."""
    if expected_service_identity is not None:
        try:
            current_status, current_service_pid = str(service.status()), int(service.pid() or 0)
        except Exception as exc:
            raise RuntimeError(f"Windows service {name} SCM identity is unavailable before stop") from exc
        if current_status != "running":
            raise RuntimeError(f"Windows service {name} is not stably running before stop: {current_status}")
        if current_service_pid != int(expected_service_identity[0]):
            raise RuntimeError(f"Windows service {name} SCM process identity changed before stop")
    for label, identity in (("service", expected_service_identity), ("gateway", expected_gateway_identity)):
        if identity is not None and abs(_process_create_time(psutil, identity[0], label) - float(identity[1])) > 0.001:
            raise RuntimeError(f"Windows {label} process identity changed before stop")
    if expected_service_identity is not None and expected_gateway_identity is not None:
        try:
            ancestor_pids = {int(parent.pid) for parent in psutil.Process(int(expected_gateway_identity[0])).parents()}
        except Exception as exc:
            raise RuntimeError("Windows gateway ancestry is unavailable before service stop") from exc
        if int(expected_service_identity[0]) not in ancestor_pids:
            raise RuntimeError(f"Windows gateway is no longer owned by service {name}")


def _stop_windows_gateway_service(
    name: str, *, expected_processes: tuple[tuple[int, float], ...] = (), expected_service_identity: tuple[int, float] | None = None,
    expected_gateway_identity: tuple[int, float] | None = None, timeout: float = 30.0,
) -> None:
    """Stop one verified Windows service and wait until SCM reports it down.

    Lingering matching-identity processes after SCM says stopped make venv mutation unsafe — fail closed."""
    psutil, service = _win_service(name)
    _verify_service_identities(psutil, name, service, expected_service_identity, expected_gateway_identity)
    _sc_exe("stop", name, service, "stopped")

    def _alive() -> list[int]:
        return [pid for pid, create_time in expected_processes if _original_process_is_alive(psutil, pid, create_time)]

    if poll_until(lambda: service.status() == "stopped" and not _alive(), timeout, 0.2):
        return
    if service.status() != "stopped":
        raise RuntimeError(f"Windows service {name} did not stop within {timeout:.0f}s; venv mutation unsafe.")
    if alive_after_stop := _alive():
        raise RuntimeError(f"Windows service {name} stopped but its process tree is still alive: {alive_after_stop}")


def _start_windows_gateway_service(name: str, *, timeout: float = 30.0) -> None:
    """Start one previously paused Windows service and verify it is running."""
    service = _win_service(name)[1]
    _sc_exe("start", name, service, "running")
    if not poll_until(lambda: service.status() == "running", timeout, 0.2):
        raise RuntimeError(f"Windows service {name} did not start within {timeout:.0f}s")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
