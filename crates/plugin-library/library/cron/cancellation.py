# Copied from Hermes Agent v1.0.8, file cron/cancellation.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""On-demand cancellation of an in-flight cron run (``hermes cron cancel``).

The request has to reach the process that owns the run, and that process is usually not
the one taking the request: ``run_one_job`` hands an attempt to a detached external worker
before anything executes in-process, so an in-memory ``Event`` can never be the transport.
The request is therefore a marker file per EXECUTION — the ledger already mints one id per
attempt — polled by the same cancel seam the fire-claim heartbeat uses, so a cancel reaches
script runs (tree-kill + TERM/KILL escalation) and agent runs (interrupt) through the code
those paths already own.

Keying by execution id is what makes a leftover marker harmless: only the run it was written
for can read it, so a cancel can never bleed into the job's next fire.
"""

from __future__ import annotations

import contextlib
from pathlib import Path
from hermes_constants import get_hermes_home


def _cancels_dir() -> Path:
    """Resolved per call so a multiplexed gateway never writes into another profile's home."""
    return get_hermes_home().resolve() / "cron" / "cancels"


def _marker_path(execution_id: str) -> Path:
    execution_id = str(execution_id or "").strip()
    if not execution_id or "/" in execution_id or "\\" in execution_id or execution_id in {".", ".."}:
        raise ValueError(f"Not a usable execution id: {execution_id!r}")
    return _cancels_dir() / f"{execution_id}.cancel"


def cancel_requested(execution_id: str) -> bool:
    with contextlib.suppress(ValueError, OSError):
        return _marker_path(execution_id).exists()
    return False

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
