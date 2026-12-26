# Copied from Hermes Agent v1.0.8, file hermes_cli/process_identity.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Process identity: spawn tags, the machine-wide spawn ledger, the Windows job-object self-attach,
and the POSIX owner-death supervisor.

Four layers make every long-lived Hermes process positively identifiable, so reapers (``hermes
update``, Desktop startup sweeps) never guess lineage from PPID archaeology or cmdline matching,
and make every long-lived CHILD die with the Hermes process that owns it:
1. spawn tags (``HERMES_SPAWN`` env stamped by the spawner); 2. a ``(pid, create_time)`` ledger;
3. on Windows, a ``KILL_ON_JOB_CLOSE`` job every owned child is bound to, so the owned trees die
with the owner — no launcher→worker chains left holding ``.pyd`` locks; 4. on POSIX, one supervisor per
Hermes process that reaps the owned children's process groups the moment Hermes dies.
"""

from __future__ import annotations

import functools
import json
import os
from pathlib import Path
from typing import Optional

LEDGER_FILENAME = "spawn-ledger.json"


def process_birth(proc) -> float:
    """A managed worker's identity birth for the ``psutil.Process`` *proc*, the same in every process.

    On macOS psutil shifts ``create_time()`` by ``abs(INIT_BOOT_TIME - boot_time())``
    (``psutil._psosx.adjust_proc_create_time``), with a boot-time reference frozen when psutil
    was imported in the CALLING process. After a clock step (NTP, sleep/wake) a long-lived
    gateway owner and a freshly spawned worker read different births for the same process, and
    the exact identity match refused every managed worker (#140580). The kernel's own start
    (``monotonic=True``: the unadjusted ``kinfo_proc`` epoch start) is what every process sees.
    Other platforms keep ``create_time()``: Linux and Windows apply no per-process reference.
    Raises ``psutil.Error`` like ``create_time()``.
    """
    import psutil
    if getattr(psutil, "MACOS", False):
        platform_proc = getattr(proc, "_proc", None)
        if platform_proc is not None:
            try:
                return float(platform_proc.create_time(monotonic=True))
            except TypeError:  # a psutil without the monotonic read: fall back to the adjusted one
                pass
    return float(proc.create_time())


def worker_birth(proc) -> float:
    """The birth a managed worker's identity fences compare: its hello, its scope and the Kanban
    owner receipt. :func:`process_birth`, except on Linux, where psutil's ``create_time()`` adds the
    ``/proc/stat`` btime it re-reads on every call. WSL2 re-anchors btime after host sleep, so the
    owner read a live worker's birth shifted from the one it reported and refused it (KB-12). The
    kernel's start ticks since boot (``monotonic=True``) never move. The spawn ledger keeps
    :func:`process_birth`: its persisted epoch births must keep matching across an update.
    Raises ``psutil.Error`` like ``create_time()``.
    """
    import psutil
    if getattr(psutil, "LINUX", False):
        return float(proc._proc.create_time(monotonic=True))
    return process_birth(proc)


def boot_start(proc) -> Optional[float]:
    """Seconds from boot to the start of the ``psutil.Process`` *proc* on Linux; ``None`` elsewhere.

    The ledger's epoch ``create_time`` is :func:`process_birth`, which on Linux is the kernel's
    start ticks plus the ``/proc/stat`` btime psutil re-reads on every call, so an NTP or VM-resume
    clock step moves it by whole seconds and a live process stops matching its entry. Ledger
    entries carry this alongside it (``boot_start`` / ``spawner_boot``) and compare it exactly.
    Raises ``psutil.Error`` like ``create_time()``.
    """
    import psutil
    if getattr(psutil, "LINUX", False):
        return float(proc._proc.create_time(monotonic=True))
    return None


@functools.lru_cache(maxsize=1)
def _live_boot_id() -> Optional[str]:
    """The kernel's id for the running boot (Linux); ``None`` elsewhere or when unreadable."""
    try:
        return Path("/proc/sys/kernel/random/boot_id").read_text(encoding="utf-8").strip() or None
    except OSError:
        return None


# No live process has a negative boot_start, so an entry from an earlier boot never matches.
_EARLIER_BOOT = -1.0


def _entry_boot(entry: dict, key: str) -> Optional[float]:
    """The entry's boot-relative birth ``key`` (``boot_start``/``spawner_boot``) as exact proof.

    Boot ticks restart at every boot while the ledger survives reboots (and early-boot services
    get the same pid at the same tick), so they identify a process only within the boot that
    recorded them: an entry from another boot is :data:`_EARLIER_BOOT`, matching nothing alive.
    ``None`` (epoch match) when either boot id is unknown.
    """
    recorded, live = entry.get("boot_id"), _live_boot_id()
    if not isinstance(recorded, str) or live is None:
        return None
    return entry.get(key) if recorded == live else _EARLIER_BOOT


def _read_ledger(path: Path) -> Optional[list[dict]]:
    """Entries list, ``[]`` for empty/missing, ``None`` for CORRUPT (never silently an empty roster).

    Mirrors the #89298 contract: corrupt is a distinct state that must never be silently treated as an empty
    roster.
    """
    try:
        text = path.read_text(encoding="utf-8-sig")
    except FileNotFoundError:
        return []
    except (OSError, UnicodeError):
        return None
    if not text.strip():
        return []
    try:
        parsed = json.loads(text)
    except (ValueError, TypeError):
        return None
    return [e for e in parsed if isinstance(e, dict)] if isinstance(parsed, list) else None


def _same_incarnation(proc, create_time: Optional[float], boot: Optional[float] = None) -> bool:
    """Does the live ``proc`` match a recorded birth? A recorded ``boot`` (:func:`boot_start`)
    compares exactly where the live one is readable; otherwise ``create_time`` (2 s tolerance;
    ``None`` matches)."""
    if boot is not None and (live_boot := boot_start(proc)) is not None:
        return live_boot == float(boot)
    return create_time is None or abs(process_birth(proc) - float(create_time)) < 2.0


def _pid_alive_matches(
    pid: int, create_time: Optional[float], *, strict: bool = False, boot: Optional[float] = None,
) -> Optional[bool]:
    """True/False when provable; ``None`` when psutil can't say."""
    try:
        import psutil
    except Exception:
        return None
    try:
        proc = psutil.Process(int(pid))
        # ``strict`` is positive proof (an exact epoch birth); a clock step only withholds it.
        if strict:
            # Windows: skip the status() read entirely. psutil's Windows status path
            # (NtQuerySystemInformation) does not release the GIL, so under load it freezes every
            # other Python thread in the process for minutes (#142085) — and Windows has no POSIX
            # zombies, so the STATUS_ZOMBIE comparison had nothing to contribute there anyway. The
            # non-strict branch right below already makes this exact skip.
            if os.name == "nt":
                return (create_time is not None and process_birth(proc) == create_time
                        and proc.is_running())
            return (create_time is not None and process_birth(proc) == create_time
                    and proc.is_running() and proc.status() != psutil.STATUS_ZOMBIE)
        # A zombie keeps its create_time until its parent reaps it, but it is already dead: the
        # dashboard stop check (``gateway.status._pid_exists``) books it stopped, so the ledger must
        # not report it as a live pre-update survivor. Windows has no zombies (and status() is slow there).
        return _same_incarnation(proc, create_time, boot) and (
            os.name == "nt" or proc.status() != getattr(psutil, "STATUS_ZOMBIE", "zombie"))
    except psutil.NoSuchProcess:
        return False
    except Exception:
        return None


def entry_still_running(entry: dict) -> bool:
    """Is the ledger *entry*'s process still the recorded incarnation (``None`` from psutil
    counts as running)? Exact boot ticks within their boot survive a clock step; an entry
    without them keeps the 2 s epoch match, so a step reads it as a reused pid."""
    pid = entry.get("pid")
    if not isinstance(pid, int) or pid <= 0:
        return False
    return _pid_alive_matches(pid, entry.get("create_time"), boot=_entry_boot(entry, "boot_start")) is not False


def spawner_is_dead(entry: dict) -> Optional[bool]:
    """Is the recorded spawner of this entry provably gone? ``None`` when unrecorded/unprovable."""
    spawner_pid = entry.get("spawner_pid")
    if not isinstance(spawner_pid, int) or spawner_pid <= 0:
        return None
    # A spawner recorded in an earlier boot is dead (:func:`_entry_boot`), as the epoch match says.
    boot = _entry_boot(entry, "spawner_boot")
    alive = _pid_alive_matches(spawner_pid, entry.get("spawner_create"), boot=boot)
    return None if alive is None else not alive

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
