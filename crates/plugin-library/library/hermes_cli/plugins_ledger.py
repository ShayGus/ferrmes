# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_ledger.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Registration ownership ledger and unload: every plugin registration is recorded with its inverse so force
reload / targeted unload unwind registries in reverse order. Mixed into :class:`hermes_cli.plugins.PluginManager`.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Callable, Optional


@dataclass
class PluginRegistration:
    """One host-owned registration plus its inverse, so force reload unwinds registries in reverse order
    (including restoring the entry an override replaced)."""

    kind: str
    key: str
    release: Callable[[], None]
    plugin_key: str = ""
    # Process-global host infrastructure (e.g. dashboard-auth providers): kept out of ``_registration_order``
    # so unload-all cannot dispose it, but still disposed by a *targeted* unload and evicted on force
    # re-discovery when the plugin no longer re-registers it.
    # See #91701.
    persistent: bool = False
    # A ``transform_llm_output`` registration that must see the reply before the user does
    # (``register_hook(..., hold_stream=True)``; read by ``PluginDispatchMixin.holds_stream``).
    hold_stream: bool = False
    # Staged change applied only once the plugin's load succeeded (``_publish_staged_registrations``); a failed
    # or timed-out load disposes the handle first, so the change is never applied.
    publish: Optional[Callable[[], Any]] = None
    _disposed: bool = field(default=False, init=False, repr=False)
    _on_dispose: Optional[Callable[[PluginRegistration], None]] = field(default=None, init=False, repr=False)

    @property
    def active(self) -> bool:
        """Whether this handle still owns an active registration."""
        return not self._disposed

    def dispose(self) -> None:
        """Release this registration once; repeated disposal is harmless."""
        if self._disposed:
            return
        self._disposed = True
        try:
            self.release()
        finally:
            if self._on_dispose is not None:
                self._on_dispose(self)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
