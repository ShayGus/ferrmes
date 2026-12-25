# Copied from Hermes Agent v1.0.8, file agent/credential_pool_errors.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Normalize the provider error context a credential-pool row records on exhaustion."""

from __future__ import annotations

# Kinds of a cooldown, recorded beside it (``extra["cooldown_kind"]`` for a credential-wide bench,
# ``model_cooldown_kinds`` for a per-model one) so a reload keeps the timer the failure earned (#18697):
# the provider named when the limit resets ("window"), an allowance is spent with no time given
# ("quota": the long bench), or a throttle/overload that names nothing ("transient": a short backoff).
# "entitlement" (a plan lacks the model) is only ever per model.
COOLDOWN_KIND_WINDOW = "window"
COOLDOWN_KIND_QUOTA = "quota"
COOLDOWN_KIND_TRANSIENT = "transient"
COOLDOWN_KIND_ENTITLEMENT = "entitlement"
COOLDOWN_KINDS = frozenset({COOLDOWN_KIND_WINDOW, COOLDOWN_KIND_QUOTA, COOLDOWN_KIND_TRANSIENT, COOLDOWN_KIND_ENTITLEMENT})

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
