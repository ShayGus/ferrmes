# Copied from Hermes Agent v1.0.8, file hermes_state_registry.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Compatibility module for outside plugins that still import ``hermes_state_registry``; removed in v0.27.0.

``acquire`` opens a ``hermes_state.SessionDB`` on the storage interface and ``release`` closes it; nothing is shared
between callers. The first ``acquire`` in a process emits the ``hermes_state`` stand-in's one deprecation warning,
unless another stand-in name has already emitted it. A process that loaded an older release's ``hermes_state`` before
an update (a long-running server importing this module lazily) gets that release's ``SessionDB``, without the warning.
"""


def release(db) -> bool:
    """Close ``db``: ``True``, as for any ``SessionDB`` ``acquire`` lent, and ``False`` for None."""
    if db is None:
        return False
    db.close()
    return True


def release_or_close(db) -> None:
    """Close ``db``."""
    release(db)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
