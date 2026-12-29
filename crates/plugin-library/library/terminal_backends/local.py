# Copied from Hermes Agent v1.0.8, file terminal_backends/local.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Local execution environment — spawn-per-call with session snapshot."""

import ntpath
import os
import platform
import re
from pathlib import Path
from agent.runtime_cwd import process_cwd
from terminal_backends.environment_output import _pipe_stdin

_IS_WINDOWS = platform.system() == "Windows"


# --- Windows / MSYS path translation ---
def _msys_to_windows_path(cwd: str) -> str:
    """``/c/Users/x`` / ``/cygdrive/c/..`` / ``/mnt/c/..`` -> native ``C:\\Users\\x`` so
    ``isdir``/``Popen(cwd=)`` find it. No-op off Windows, for empty input and for
    multi-segment POSIX paths like ``/home/x``; idempotent on native paths."""
    return msys_drive_to_windows(cwd) if _IS_WINDOWS else cwd


def msys_drive_to_windows(cwd: str) -> str:
    """Convert an MSYS drive path for a Windows target, independent of the host OS."""
    m = cwd and re.match(r'^/(?:(?:cygdrive|mnt)/)?([a-zA-Z])(/.*)?$', cwd)
    if not m:
        return cwd
    tail = (m.group(2) or "").replace('/', '\\')
    return f"{m.group(1).upper()}:{tail or chr(92)}"  # chr(92) = backslash


def _resolve_local_initial_cwd(cwd: str) -> str:
    """Resolve the initial cwd to an absolute host path. A relative ``TERMINAL_CWD``
    naming the launch directory would otherwise make the wrapper ``cd`` *inside*
    the project; anchor it once so ``Popen(cwd=)`` and the in-shell ``cd`` agree."""
    # A deleted process cwd (removed worktree) anchors at home, like _safe_getcwd: os.getcwd()
    # and os.path.abspath() raise there and the terminal would fail on every command.
    launch = process_cwd()
    current = launch or os.path.expanduser("~")
    expanded = os.path.expanduser(cwd) if cwd else current
    if _IS_WINDOWS:
        expanded = _msys_to_windows_path(expanded)
        # ntpath explicitly: with _IS_WINDOWS patched on a POSIX host,
        # os.path.isabs would reject ``C:\Users\x`` and mangle it below.
        if ntpath.isabs(expanded):
            return expanded
    if os.path.isabs(expanded):
        return expanded
    candidate = os.path.abspath(expanded) if launch else os.path.normpath(os.path.join(current, expanded))
    # Relative name matching the tail of the current dir: use the current dir.
    if not os.path.isdir(candidate):
        wanted, have = Path(expanded).parts, Path(current).parts
        if wanted and len(wanted) <= len(have) and have[-len(wanted):] == wanted:
            return current
    return candidate


# --- Shell discovery ---
def _find_bash() -> str:
    """Resolve the shell Hermes runs commands with. Owned by pm (the store
    is the authority on bundled bash); this is a thin wrapper over
    pm.shell() for callers that need a bash binary."""
    import pm.shell

    bash = pm.shell.bash()
    if bash:
        return bash
    raise RuntimeError(
        "No shell found. Hermes needs bash (Git for Windows on Windows). "
        "Run `hermes pm install` or reinstall the bundle."
    )


def _prepend_shell_init(cmd_string: str, files: list[str]) -> str:
    """Prepend guarded, silent ``source <file>`` lines: ``set +e`` keeps going on
    errors, ``2>/dev/null`` hides noisy prompts, ``|| true`` neutralises the status."""
    if not files:
        return cmd_string
    safe = [p.replace("'", "'\\''") for p in files]
    prelude = ["set +e", *(f"[ -r '{p}' ] && . '{p}' 2>/dev/null || true" for p in safe)]
    return "\n".join(prelude) + "\n" + cmd_string

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
