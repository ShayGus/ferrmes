# Copied from Hermes Agent v1.0.8, file gateway/session_contract.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Public session authority contract; live execution state never crosses this boundary."""

from dataclasses import dataclass

# Authenticated local WebSocket family, separate from the legacy Desktop API contract.
CANONICAL_GATEWAY_PROTOCOL = 'hermes-gateway-v1'


@dataclass(frozen=True)
class SessionRef:
    profile_id: str
    session_id: str

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
