# Copied from Hermes Agent v1.0.8, file hermes_cli/config_read_errors.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""What Hermes does when an existing ``config.yaml`` cannot be read or parsed.

Readers fail open (``{}`` / defaults / last-known-good) so a broken file never takes the process
down; this module makes that fallback loud (one warning per file signature, a ``corrupt`` backup),
remembers the failure for :func:`get_active_config_parse_failure`, and marks every fallback as a
:class:`FailedConfigRead` so the writers refuse to persist it.
"""

from __future__ import annotations

import logging
from typing import Any, Optional

logger = logging.getLogger(__name__)
# (key, type name, hash of the value) of malformed sections already warned about: the CLI reads
# one file through two loaders, and a broken section is one problem. A changed value warns again.
_SECTION_WARNED: set = set()


def section_mapping(config: dict[str, Any], key: str) -> dict[str, Any]:
    """``config[key]`` as a fresh dict; absent or empty reads as ``{}``. Any other non-mapping value
    (``agent: fast``, ``agent: 90``) also reads as ``{}``, with a warning naming the key and the
    value's type but never the value, so loading keeps working while the user fixes the file (#144067)."""
    value = config.get(key)
    if isinstance(value, dict):
        return dict(value)
    seen = (key, type(value).__name__, hash(repr(value)))
    if value is not None and seen not in _SECTION_WARNED:
        _SECTION_WARNED.add(seen)
        logger.warning(
            "Ignoring the '%s' section of config.yaml: expected settings, found a value of type %s. "
            "Run `hermes config edit` to fix it.", key, type(value).__name__)
    return {}


class FailedConfigRead(dict):
    """The fail-open fallback a config reader serves when an existing config.yaml could not be read
    or parsed (``{}``, defaults or last-known-good). Readers use it like any dict; ``save_config`` /
    ``atomic_config_write`` refuse to persist it. The writer merges by deletion, so saving a fallback
    after one transient EMFILE/EIO replaced the whole file with the fallback plus the caller's edit.
    A dict subclass so the refusal survives the load→mutate→save round trip at every call site.
    ``fallback`` is ``"defaults"`` when nothing of the user's file survived (no last-known-good)."""

    def __init__(
        self,
        data: Any = (),
        *,
        error: BaseException,
        fallback: str | None = None,
        cache_key: Optional[tuple[Any, ...]] = None,
    ):
        super().__init__(data)
        self.read_error = error
        self.fallback = fallback
        self.cache_key = cache_key


class EmptyConfigRead(dict):
    """Config dict returned when ``config.yaml`` was absent or empty (no user settings loaded).

    Acts like a normal dict for readers and first-run writes; ``save_config`` and
    ``atomic_config_replace`` refuse to overwrite a now-populated file when this write would drop
    or reset settings that appeared on disk since the empty read.
    """

    def __init__(self, data: Any = (), *, empty: bool = True):
        super().__init__(data)
        self._empty = empty

    def copy(self) -> EmptyConfigRead:
        return EmptyConfigRead(super().copy(), empty=self._empty)

    @classmethod
    def carry(cls, source: Any, data: dict[str, Any]) -> dict[str, Any]:
        return cls(data) if isinstance(source, cls) and source._empty else data

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
