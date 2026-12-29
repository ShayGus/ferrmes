# Copied from Hermes Agent v1.0.8, file agent/safe_worker_policy.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Private bootstrap policy for admission-owned workers: the frozen session config every
config reader returns, plus (troubleshooting workers only) the safe/ignore-user-config bypass.

Stdlib-only: hermes_cli's config/env layer imports it, so it ships in the installer's
hermes_cli + i18n-kernel tail and must never import beyond the standard library.

Bind once in a fresh exec, before config/agent/plugin imports. This is not a
sandbox or a public launch switch: only the managed worker bootstrap consumes
the owner's validated assignment. No environment flag grants this policy and
no reset exists; helper threads see the same immutable snapshot.
"""

from dataclasses import dataclass
import json
import os


@dataclass(frozen=True, slots=True)
class _SafeWorkerPolicy:
    pid: int
    safe_mode: bool
    ignore_user_config: bool
    config_json: str


_policy: _SafeWorkerPolicy | None = None


def _current_policy() -> _SafeWorkerPolicy | None:
    if _policy is not None and _policy.pid != os.getpid():
        raise RuntimeError("worker policy cannot cross a fork; use a fresh exec")
    return _policy


def safe_worker_enabled() -> bool:
    policy = _current_policy()
    return policy is not None and policy.safe_mode


def worker_config_snapshot() -> dict | None:
    """Return detached explicit config; None means the ordinary loader owns it."""
    policy = _current_policy()
    return json.loads(policy.config_json) if policy is not None else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
