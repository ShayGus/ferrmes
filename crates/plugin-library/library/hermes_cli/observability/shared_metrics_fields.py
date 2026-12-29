# Copied from Hermes Agent v1.0.8, file hermes_cli/observability/shared_metrics_fields.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Bounded field builders for the decision-data shared metrics.

Sessions, install milestones, setup completion, token volumes, compression, model switches,
fallbacks, slash commands and extension installs. Every builder takes RAW runtime values and
returns only closed-enum, bucketed or public-catalog dimensions (see shared_metrics_contract).
"""

from __future__ import annotations


def tagged_failure_class(error: object) -> str | None:
    """The ``failure_class`` a raise site set, read statically: an attribute hook on a third-party
    exception must not raise from a classifier and replace the user's error."""
    import inspect

    tagged = inspect.getattr_static(error, "failure_class", None)
    return tagged if isinstance(tagged, str) and tagged else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
