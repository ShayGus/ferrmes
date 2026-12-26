# Copied from Hermes Agent v1.0.8, file agent/runtime_cwd.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Single source of truth for the agent working directory.

`TERMINAL_CWD` is the runtime carrier for the configured working directory (`terminal.cwd`
is bridged to it once at gateway/cron startup; the local CLI leaves it unset and relies on
the launch dir). Reading it in one place keeps the system prompt, tool surfaces, and
context-file discovery agreeing on where the agent lives. Multi-session gateways can pin a
logical cwd via `_SESSION_CWD`.
"""

import os


def process_cwd() -> str:
    """``os.getcwd()``, or ``""`` when the process cwd is gone (deleted worktree/temp dir) or
    unreadable (macOS TCC). The one crash-proof process-cwd read every tool falls back through;
    other OSErrors still propagate so callers see the real problem."""
    try:
        return os.getcwd()
    except (FileNotFoundError, PermissionError):
        return ""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
