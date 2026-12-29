"""Stops the gateway at one exact moment of the work of `loop_watchdog.py`, for `stops.rs`.

The moments are from tests/gateway/test_loop_liveness_watchdog.py of Hermes Agent v1.0.8.
Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""

import threading
from types import SimpleNamespace
from unittest import mock

import ferrmes_loop_watchdog as watchdog

WORKER = "gateway-liveness-forensics"


def exits(moment: str) -> tuple[list[int], bool]:
    """The exit codes with which the watchdog ends the process, and whether it did not wait for its worker."""
    codes, goes_on, was_quick = [], threading.Event(), []

    def stand_still() -> None:
        was_quick.append(goes_on.wait(5))

    class Stop(threading.Event):
        def is_set(self) -> bool:
            # The worker asks this only while it holds the lock for the decision.
            if moment == "while the worker decides" and threading.current_thread().name == WORKER:
                stand_still()
            return super().is_set()

    stop = Stop()

    def ask(answer: object) -> None:
        if moment == "during the last question":
            answer.__self__.is_set = stop.set  # no answer: `set` gives None

    def mark_exited(*_: object) -> None:
        if moment == "while the worker writes the end down":
            stop.set()
            stand_still()

    def end(code: int) -> None:
        codes.append(code)
        stop.set()

    gateway = SimpleNamespace(mark_exited=mark_exited, drain_log=lambda: None)
    with mock.patch.multiple(
            watchdog, _LOOP=SimpleNamespace(call_soon_threadsafe=ask), os=SimpleNamespace(_exit=end),
            FIRE_FORENSICS_BUDGET_S=0.1, _sample_fire_memory=dict, _write_watchdog_dump=lambda *_, **__: None):
        watchdog._watch(gateway, stop, 0.01, 0.01, 1, 75)
        goes_on.set()
        for thread in threading.enumerate():
            if thread.name == WORKER:
                thread.join()
    return codes, all(was_quick)
