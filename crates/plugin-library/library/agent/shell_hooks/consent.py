# Copied from Hermes Agent v1.0.8, file agent/shell_hooks/consent.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""First-use consent: the per-profile allowlist of ``(event, command)`` pairs, the TTY prompt, the
opt-in channels (``--accept-hooks`` / ``HERMES_ACCEPT_HOOKS`` / ``hooks_auto_accept``) and the
script facts ``hermes hooks`` reports."""

from __future__ import annotations

import json
import os
from pathlib import Path
from typing import Any, Optional
from hermes_cli._subprocess_compat import split_command_line
from hermes_constants import get_hermes_home

ALLOWLIST_FILENAME = "shell-hooks-allowlist.json"


def _entry_matches(e: Any, event: Optional[str], command: str) -> bool:
    return isinstance(e, dict) and (event is None or e.get("event") == event) and e.get("command") == command


def allowlist_path() -> Path:
    """Path to the per-user shell-hook allowlist file."""
    return get_hermes_home() / ALLOWLIST_FILENAME


def _read_allowlist() -> tuple[dict[str, Any], bool]:
    """``(allowlist, readable)``: the parsed allowlist (an empty skeleton when absent or broken) and
    whether it could be trusted; a missing file is readable (nothing approved yet), an unreadable or
    malformed one is not."""
    try:
        raw = json.loads(allowlist_path().read_text(encoding="utf-8-sig"))
    except FileNotFoundError:
        return {"approvals": []}, True
    except (json.JSONDecodeError, OSError, UnicodeDecodeError):
        return {"approvals": []}, False
    if not isinstance(raw, dict):
        return {"approvals": []}, False
    readable = isinstance(raw.get("approvals"), list)
    if not readable:
        raw["approvals"] = []
    return raw, readable


def load_allowlist() -> dict[str, Any]:
    """Return the parsed allowlist, or an empty skeleton if absent."""
    return _read_allowlist()[0]


_SCRIPT_EXTENSIONS: tuple[str, ...] = (".sh", ".bash", ".zsh", ".fish", ".py", ".pyw", ".rb", ".pl", ".lua", ".js", ".mjs", ".cjs", ".ts")


def _command_script_path(command: str) -> str:
    """First token with a script extension, else the first path-like token, else the first token."""
    try:
        parts = split_command_line(command) or [command]
    except ValueError:
        return command
    return (next((p for p in parts if p.lower().endswith(_SCRIPT_EXTENSIONS)), None)
            or next((p for p in parts if "/" in p or p.startswith("~")), None) or parts[0])


def allowlist_entry_for(event: str, command: str) -> Optional[dict[str, Any]]:
    """Return the allowlist record for this pair, if any."""
    return next((e for e in load_allowlist().get("approvals", []) if _entry_matches(e, event, command)), None)


def script_is_executable(command: str) -> bool:
    """Runnable as configured: a bare script needs X_OK, an interpreter-prefixed one only R_OK (as ``spawn_hook`` does)."""
    path = _command_script_path(command)
    expanded = os.path.expanduser(path)
    try:
        argv = split_command_line(command) if path and os.path.isfile(expanded) else None
    except ValueError:
        return False
    return argv is not None and os.access(expanded, os.X_OK if argv and argv[0] == path else os.R_OK)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
