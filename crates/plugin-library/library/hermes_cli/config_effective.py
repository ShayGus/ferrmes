# Copied from Hermes Agent v1.0.8, file hermes_cli/config_effective.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The effective USER config: config.yaml + managed overlay + ``${VAR}`` expansion, no defaults.

``load_config()`` merges ``DEFAULT_CONFIG`` first, which is wrong for readers that treat a
missing key as "unset" (the gateway's presence-sensitive env bridge, ``cfg == {}`` sentinels,
cron model pinning) — so nine surfaces used to hand-roll raw-read → overlay → expand in
differing orders and none of them replayed the model-key canonicalization or the last-known-good
recovery ``load_config()`` gained. This module is that one primitive.

Order matches ``_load_config_impl``: the user layer is expanded BEFORE the managed overlay so a
managed ``${VAR}`` resolves against the process environment only (``apply_managed_overlay``
expands it) and can never be re-resolved through a profile's secret scope
(docs/design/managed-scope.md §4.1). ``read_user_config_raw`` stays the write-back primitive.
``load_user_config_raw_last_good()`` is the raw sibling for read-only callers that expand values
themselves: the user file as written, with the same last-good recovery.

:func:`load_root_config` is the published read of the ROOT home's config (``plugin_api.json``):
settings that describe the machine, not a profile (a host's public callback URL, its identity to a
managed service), live there only, and a named profile's copy may be stale or another agent's.
"""

from __future__ import annotations


class RootConfigUnavailable(RuntimeError):
    """Raised in a managed worker serving a named profile: its only config is that profile's."""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
