# Copied from Hermes Agent v1.0.8, file hermes_platform/resolver/base.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Resolver protocols and the results of the two non-passive tiers.

`locate` reads file metadata only. `inspect` may open files and call OS APIs in-process.
`probe` is fresh, never cached, and the only tier that may open a socket or spawn. The one
exception is `git.py`'s bounded, cached `xcode-select -p` (see `hermes_platform/AGENTS.md`).
"""

from __future__ import annotations

from dataclasses import dataclass
from enum import Enum
from hermes_platform.resolver.core import Observation


class Effort(Enum):
    """What `probe` may do. `NETWORK` never implies subprocess; `DIAGNOSTIC` alone may spawn."""

    LOCAL = "local"
    NETWORK = "network"
    DIAGNOSTIC = "diagnostic"


@dataclass(frozen=True)
class Inspection:
    version: Observation[str]
    signer: Observation[str]

    @property
    def ok(self) -> bool:
        return self.version.state.value != "error" and self.signer.state.value != "error"


@dataclass(frozen=True)
class Probe:
    running: Observation[bool]
    answering: Observation[bool]
    endpoint: Observation[str]

    def __bool__(self) -> bool:  # pragma: no cover - the raise is the behavior
        raise TypeError("Probe is not a boolean; read .running/.answering")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
