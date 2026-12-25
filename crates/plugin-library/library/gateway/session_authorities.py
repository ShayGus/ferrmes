# Copied from Hermes Agent v1.0.8, file gateway/session_authorities.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""One SessionAuthority per reserved profile home; resolved by the active runtime scope.

A multiplexing gateway owns every profile under ``profiles/`` plus the default home. Each
home has its own ``state.db``, admission ledger, runtime epoch and control identity, so each
gets its own authority. Every consumer already runs inside the routed profile's
``_profile_runtime_scope`` (that is what the multiplex fixes on main established), so the
authority for "the profile this code is acting for" is the one keyed by the active home.

A single-profile gateway is a map of one: the launch home's authority answers every lookup,
scoped or not, exactly as before.
"""

from __future__ import annotations


def served_profile_name(home) -> str:
    """Canonical profile id of a served home: ``default`` for the root, the directory name for
    ``profiles/<name>`` (via ``hermes_constants.profile_name_for_home``, the resolver main uses).
    Any other custom HERMES_HOME is the process's own single profile and keeps the ``default``
    label the CLI reports for it (``hermes -p`` never targets such a home by name)."""
    from hermes_constants import profile_name_for_home
    return profile_name_for_home(home) or 'default'


def active_authority(runner):
    """Authority for the active runtime scope (see ``SessionAuthorities.active``); the single
    launch authority when the runner predates the registry (bare test runners)."""
    registry = getattr(runner, 'session_authorities', None)
    if registry is None:
        return getattr(runner, 'session_authority', None)
    return registry.active()


def serving_authorities(runner):
    """The authorities that accept work (``SessionAuthorities.serving``: no reserved-but-unbuilt slot,
    none retiring): what startup recovery, service creation and cross-ledger reads cover. Shutdown
    keeps ``all_authorities``, so a retained authority's live writer is still settled."""
    registry = getattr(runner, 'session_authorities', None)
    if registry is not None:
        return registry.serving()
    authority = getattr(runner, 'session_authority', None)
    return [authority] if authority is not None and not getattr(authority, 'retiring', False) else []

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
