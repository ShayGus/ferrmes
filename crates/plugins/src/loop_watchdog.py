# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes. Those without a file name
# are from gateway/shutdown_watchdog.py.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""Two threads that end the process when the loop of `hooks.py` stands still. `loop_watchdog.rs` calls the last functions.

A handler that never returns holds the loop. Then no function of the loop runs any more, and only another thread can help.
Each watchdog is a thread of Python, as in Hermes: none of them can act while C code of a plugin keeps Python for itself.
"""

import contextlib
import faulthandler
import itertools
import json
import logging
import os
import sys
import threading
import time
from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path

from ferrmes_gateway_hooks import _LOOP
from gateway.lifecycle_ledger import sample_memory
from hermes_constants import get_process_hermes_home

logger = logging.getLogger("gateway.shutdown_watchdog")

LOOP_FLOOR_TIMER_INTERVAL_S = 5.0
FIRE_FORENSICS_BUDGET_S = 5.0
FIRE_SAMPLE_BUDGET_S = 2.0
DECISION_LOCK_S = 0.1
STDERR_STACK_THREADS = 100
STDERR_STACK_FRAMES = 100
PSI_ROOT = Path("/proc/pressure")
PRESSURE_CRITICAL = "critical"
# The name, the free memory in KiB, and the share of all memory that is free. The worst comes first.
PRESSURE_TIERS = ((PRESSURE_CRITICAL, 64 * 1024, 0.05), ("elevated", 128 * 1024, 0.15))


@dataclass(frozen=True)
class Gateway:
    """What Rust does before a watchdog ends the process."""
    # The exit code, the reason, and how short the memory of the computer is.
    mark_exited: Callable[[int, str, str | None], None]
    remove_process_file: Callable[[], None]
    drain_log: Callable[[], None]
    # What the gateway does now, as JSON.
    snapshot: Callable[[], str]


class FloorTimer:
    """Keeps a timer in the loop, so that no wait for the next event is endless. Hermes: _LoopFloorTimerHandle."""

    def __init__(self):
        self._timer, self._is_cancelled = None, False
        self._tick()

    def _tick(self) -> None:
        if not self._is_cancelled:
            self._timer = _LOOP.call_later(LOOP_FLOOR_TIMER_INTERVAL_S, self._tick)

    def cancel(self) -> None:
        self._is_cancelled = True
        if self._timer is not None:
            self._timer.cancel()


def _watch(gateway: Gateway, stop_event: threading.Event, probe_interval: float, probe_timeout: float, max_strikes: int,
           exit_code: int) -> None:
    """Hermes: start_loop_liveness_watchdog."""
    strikes = 0
    while not stop_event.wait(timeout=probe_interval):
        probe_event = threading.Event()
        try:
            _LOOP.call_soon_threadsafe(probe_event.set)
        except RuntimeError:  # the loop is closed
            return
        deadline = time.monotonic() + probe_timeout
        while not stop_event.is_set():
            remaining = deadline - time.monotonic()
            if remaining <= 0 or probe_event.wait(timeout=min(remaining, 0.05)):
                break
        else:
            return
        if probe_event.is_set():
            strikes = 0
            continue
        strikes += 1
        if strikes < max_strikes:
            continue
        if stop_event.is_set():
            return
        if _run_liveness_forensics(gateway, stop_event, strikes=strikes, exit_code=exit_code,
                                   probe_interval=probe_interval, probe_timeout=probe_timeout):
            os._exit(exit_code)


def _run_liveness_forensics(gateway: Gateway, stop_event: threading.Event, *, strikes: int, exit_code: int,
                            probe_interval: float, probe_timeout: float) -> bool:
    """Writes down what the threads do, in a thread that can take five seconds. A log or a disk that stands still costs the
    record then, and not the exit. False: the gateway began to stop before the last moment. Hermes."""
    decided = threading.Lock()  # nobody writes a file while they hold it
    committed = False

    def work() -> None:
        nonlocal committed
        with contextlib.suppress(Exception):
            logger.critical(
                "Gateway event loop missed %d consecutive liveness probes; dumping all thread "
                "stacks and exiting with code %d so the service supervisor can restart it.",
                strikes, exit_code)
        memory = _sample_fire_memory()
        _write_watchdog_dump(
            get_shutdown_watchdog_dump_path(), delay_s=probe_timeout * strikes,
            snapshot={"strikes": strikes, "probe_interval_s": probe_interval, **memory},
            event="loop_liveness_watchdog_fired", loop_thread_id=threading.main_thread().ident)
        with decided:
            if stop_event.is_set():
                return
            committed = True
        # Before the log: the next start reads the mark.
        with contextlib.suppress(Exception):
            gateway.mark_exited(exit_code, "loop_liveness_watchdog", memory.get("host_memory_pressure"))
        with contextlib.suppress(Exception):
            gateway.drain_log()

    _run_bounded_worker(work, "gateway-liveness-forensics", FIRE_FORENSICS_BUDGET_S)
    # A worker that stands still inside its critical section must not hold up the exit.
    if not decided.acquire(timeout=DECISION_LOCK_S):
        return True
    try:
        return committed or not stop_event.is_set()
    finally:
        decided.release()


def _sample_fire_memory() -> dict[str, object]:
    """What the worker found in its time. Hermes."""
    out: dict[str, dict] = {}
    _run_bounded_worker(lambda: _liveness_memory_snapshot(out), "gateway-liveness-memory-sample", FIRE_SAMPLE_BUDGET_S)
    return dict(out.get("snapshot") or {})


def _run_bounded_worker(target: Callable[[], None], name: str, timeout: float) -> None:
    """Hermes. A computer without memory can have none for a new thread, and the caller then goes on without it."""
    with contextlib.suppress(MemoryError, RuntimeError):
        worker = threading.Thread(target=target, daemon=True, name=name)
        worker.start()
        worker.join(timeout)


def _liveness_memory_snapshot(out: dict[str, dict]) -> None:
    """Hermes."""
    try:
        mem = sample_memory()
        psi = sample_pressure_stall()
        pressure = classify_pressure(mem.get("mem_available_kib"), mem.get("mem_total_kib"))
        out["snapshot"] = {"mem": mem, "psi": psi, "host_memory_pressure": pressure}
        if pressure != PRESSURE_CRITICAL:
            return
        mib = [_mb(mem.get(key)) for key in ("mem_available_kib", "mem_total_kib", "rss_kib")]
        logger.error(
            "Host memory pressure is critical at the liveness-watchdog kill (MemAvailable %s MiB "
            "of %s MiB, gateway RSS %s MiB, PSI memory full avg10=%s): a restart frees only the "
            "gateway's own memory; if other processes hold the rest, the next gateway will be "
            "starved the same way.",
            *("n/a" if value is None else value for value in mib),
            psi.get("memory", {}).get("full_avg10", "n/a"))
    except Exception:
        with contextlib.suppress(Exception):
            logger.debug("Fire-time memory snapshot failed", exc_info=True)


def _psi_fields(path: Path) -> dict[str, float]:
    """Hermes: gateway/lifecycle_ledger.py."""
    fields: dict[str, float] = {}
    with open(path, encoding="utf-8-sig") as fh:
        for line in fh:
            kind, *pairs = line.split() or [""]
            if kind not in ("some", "full"):
                continue
            for key, _, value in (pair.partition("=") for pair in pairs):
                if key in ("avg10", "avg60"):
                    fields[f"{kind}_{key}"] = float(value)
    return fields


def sample_pressure_stall() -> dict[str, dict[str, float]]:
    """How long programs waited for memory and disks, on Linux. Hermes: gateway/lifecycle_ledger.py."""
    sample: dict[str, dict[str, float]] = {}
    for resource in ("memory", "io"):
        with contextlib.suppress(OSError, ValueError):
            if fields := _psi_fields(PSI_ROOT / resource):
                sample[resource] = fields
    return sample


def _mb(kib: int | None) -> int | None:
    return None if kib is None else kib // 1024


def classify_pressure(available: int | None, total: int | None) -> str:
    """Hermes: gateway/memory_status.py."""
    if available is None:
        return "unknown"
    fraction = available / total if total else None
    for level, kib_floor, frac_floor in PRESSURE_TIERS:
        if available < kib_floor or (fraction is not None and fraction < frac_floor):
            return level
    return "ok"


def get_shutdown_watchdog_dump_path() -> Path:
    return get_process_hermes_home() / "logs" / "gateway-shutdown-watchdog.log"


def _thread_name(ident: int) -> str | None:
    return next((thread.name for thread in threading.enumerate() if thread.ident == ident), None)


def _write_watchdog_dump(dump_path: Path, *, delay_s: float, snapshot: dict[str, object] | None,
                         event: str = "shutdown_watchdog_fired", loop_thread_id: int | None = None) -> None:
    """Writes the stacks of all threads to the file and to stderr. A person who has only one of them needs both parts in it.
    Hermes."""
    header: dict[str, object] = {"event": event, "pid": os.getpid(), "delay_s": delay_s,
                                 "fired_at": datetime.now(UTC).isoformat(), "snapshot": snapshot or {}}
    loop_section = ""
    if loop_thread_id is not None:
        header["monitored_loop_thread_id"] = loop_thread_id
        header["monitored_loop_thread_name"] = _thread_name(loop_thread_id)
        loop_section = _format_loop_thread_section(loop_thread_id)
    with contextlib.suppress(OSError):
        dump_path.parent.mkdir(parents=True, exist_ok=True)
    with contextlib.suppress(Exception), open(dump_path, "a", encoding="utf-8") as fh:
        fh.write(json.dumps(header, default=str) + "\n" + loop_section)
        fh.write("--- faulthandler dump (all threads) ---\n")
        fh.flush()  # `faulthandler` writes to the file itself
        try:
            faulthandler.dump_traceback(file=fh, all_threads=True)
        except Exception:
            fh.write("(faulthandler.dump_traceback failed)\n")
        fh.write("--- end dump ---\n")
    with contextlib.suppress(Exception):
        sys.stderr.write(f"Gateway {event.replace('_', ' ')} after {delay_s:.0f}s "
                         f"(pid={os.getpid()}); dumping all thread stacks.\n" + loop_section)
        sys.stderr.flush()
        # Not `faulthandler`: it keeps Python for itself while it writes, and a full pipe would then stop each thread.
        sys.stderr.write(_format_thread_stacks())
        sys.stderr.flush()


def _format_frame_stack(frame: object) -> str:
    """Only files, lines and functions: a value can be private, and the text of a line needs the disk. Hermes."""
    lines = []
    while frame is not None and len(lines) < STDERR_STACK_FRAMES:
        code = frame.f_code
        lines.append(f'  File "{code.co_filename}", line {frame.f_lineno}, in {code.co_name}\n')
        frame = frame.f_back
    return "".join(reversed(lines))


def _format_thread_stacks() -> str:
    """Hermes."""
    try:
        frames = sys._current_frames()
        names = {thread.ident: thread.name for thread in threading.enumerate()}
        out = ["--- Python thread stacks (innermost frame last) ---\n"]
        for ident, frame in itertools.islice(frames.items(), STDERR_STACK_THREADS):
            out.append(f"\nThread {ident:#x} ({names.get(ident)}):\n" + _format_frame_stack(frame))
        if len(frames) > STDERR_STACK_THREADS:
            out.append(f"\n({len(frames) - STDERR_STACK_THREADS} more threads not shown)\n")
        return "".join(out)
    except Exception as exc:
        return f"(thread stacks unavailable: {type(exc).__name__})\n"


def _format_loop_thread_section(loop_thread_id: int) -> str:
    """`faulthandler` stops after 100 threads, the newest first, and the one of the loop is the oldest. Hermes."""
    try:
        frame = sys._current_frames().get(loop_thread_id)
        stack = (_format_frame_stack(frame) if frame is not None
                 else "(monitored loop thread stack unavailable: thread may have exited)\n")
    except Exception as exc:
        stack = f"(monitored loop thread stack unavailable: {type(exc).__name__})\n"
    return "--- monitored gateway loop thread stack ---\n" + stack


def _watch_the_stop(gateway: Gateway, done: threading.Event, delay: float, exit_code: int) -> None:
    """Hermes: arm_shutdown_watchdog."""
    deadline = time.monotonic() + delay
    while (left := deadline - time.monotonic()) > 0:
        if done.wait(timeout=min(left, 1.0)):  # `wait` does not take each number that the settings can have
            return
    try:
        snapshot = json.loads(gateway.snapshot())
    except Exception as exc:
        snapshot = {"snapshot_error": repr(exc)}
    target = get_shutdown_watchdog_dump_path()
    _write_watchdog_dump(target, delay_s=delay, snapshot=snapshot)
    with contextlib.suppress(Exception):
        logger.critical("Shutdown watchdog fired after %.0fs — forcing process exit "
                        "(asyncio drain path appears wedged; see %s)", delay, target)
    for stream in (sys.stdout, sys.stderr):
        with contextlib.suppress(Exception):
            stream.flush()
    # The file goes first: it must not stay when the log stands still.
    for step in (gateway.remove_process_file, gateway.drain_log,
                 lambda: gateway.mark_exited(exit_code, "shutdown_watchdog", None)):
        with contextlib.suppress(Exception):
            step()
    os._exit(exit_code)


# Only the thread of the loop uses it.
_FLOOR_TIMERS: list[FloorTimer] = []
_IS_STOPPING, _HAS_STOPPED = threading.Event(), threading.Event()


def start(gateway: Gateway, probe_interval: float, probe_timeout: float, max_strikes: int, exit_code: int) -> None:
    """Watches the loop until the gateway stops. Hermes: gateway/run_startup_liveness.py."""
    with contextlib.suppress(RuntimeError):  # a handler has ended the loop already
        _LOOP.call_soon_threadsafe(lambda: _FLOOR_TIMERS.append(FloorTimer()))
    arguments = (gateway, _IS_STOPPING, probe_interval, probe_timeout, max_strikes, exit_code)
    threading.Thread(target=_watch, args=arguments, daemon=True, name="gateway-loop-liveness-watchdog").start()


def begin_the_stop(gateway: Gateway, delay: float, exit_code: int) -> None:
    """From now on, the gateway has this time to stop. Hermes: GatewayRunner.stop in gateway/run_shutdown.py."""

    def begin() -> None:
        _IS_STOPPING.set()
        for timer in _FLOOR_TIMERS:
            timer.cancel()
        threading.Thread(target=_watch_the_stop, args=(gateway, _HAS_STOPPED, delay, exit_code), daemon=True,
                         name="gateway-shutdown-watchdog").start()

    # In Hermes, the loop stops the gateway. One that stands still never comes here, and the first watchdog ends it.
    with contextlib.suppress(RuntimeError):
        _LOOP.call_soon_threadsafe(begin)


def end_the_stop() -> None:
    """All parts of the gateway in Rust have stopped. The loop says that it still runs too."""
    try:
        _LOOP.call_soon_threadsafe(_HAS_STOPPED.set)
    except RuntimeError:
        _HAS_STOPPED.set()
