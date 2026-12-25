# Copied from Hermes Agent v1.0.8, file terminal_backends/environment_session_env.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Bash session-snapshot scripting for ``terminal_backends.environment``.

Pure string builders: the CWD marker, the ``export -p`` dump that strips
per-session vars, the ``init_session`` bootstrap, and the per-command wrapper.
No module state lives here; ``BaseEnvironment`` supplies quoting hooks.
"""

from typing import Iterable

_SNAP_TMP = '"$__hermes_snap_tmp"'


def _secret_fd_token(session_id: str) -> str:
    return f"__HERMES_SFD_{session_id}__"


def _secret_gen_token(session_id: str) -> str:
    """Placeholder the backend swaps for a fresh dump generation id at each spawn."""
    return f"__HERMES_SGEN_{session_id}__"


def _secret_src_token(session_id: str) -> str:
    """Placeholder the backend swaps for the fd of the snapshot it opened for this command."""
    return f"__HERMES_SSRC_{session_id}__"


def _secret_restore_token(session_id: str) -> str:
    """Placeholder the backend swaps for the fd of the pipe carrying that snapshot's secrets."""
    return f"__HERMES_SRST_{session_id}__"


def _cwd_marker_printf(marker: str) -> str:
    """Emit the CWD marker on its own line (leading ``\\n`` guards against a
    command whose output lacks a trailing newline; ``_split_cwd_marker`` strips it)."""
    return f"printf '\\n{marker}%s{marker}\\n' \"$(pwd -P)\""


def _passthrough_save_restore(names: Iterable[str]) -> tuple[list[str], list[str]]:
    """Shell lines that save profile-scoped passthrough vars before the snapshot is sourced
    and restore (or unset) them afterwards — a shared snapshot may hold the previous
    profile's value. Values stay in environment memory and never enter the command string."""
    save: list[str] = []
    restore: list[str] = []
    for name in names:
        marker = f"_HERMES_RUNTIME_PASSTHROUGH_{name}"
        present, value = f"{marker}_PRESENT", f"{marker}_VALUE"
        save += [f"{present}=${{{name}+x}}", f"{value}=${{{name}-}}"]
        restore += [
            f'if [ "${present}" = x ]; then export {name}="${value}"; else unset {name}; fi',
            f"unset {present} {value}"]
    return save, restore

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
