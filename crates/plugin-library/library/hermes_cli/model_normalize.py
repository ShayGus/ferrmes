# Copied from Hermes Agent v1.0.8, file hermes_cli/model_normalize.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Per-provider model name normalization."""

from __future__ import annotations

# Providers whose APIs consume vendor/model slugs.
_AGGREGATOR_PROVIDERS: frozenset[str] = frozenset({
    "openrouter", "nous", "ai-gateway", "kilocode"})

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
