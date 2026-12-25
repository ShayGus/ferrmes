# Copied from Hermes Agent v1.0.8, file agent/pet/generate/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Pet generation — base-draft → hatch pipeline.

Public surface for the gateway RPCs, ``hermes pets generate``, and tests:
:func:`generate_base_drafts` / :func:`hatch_pet`, :class:`HatchResult`,
:class:`GenerationError`, and :mod:`atlas` (deterministic frame extraction +
atlas composition/validation, testable without any API calls).
"""

from __future__ import annotations

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
