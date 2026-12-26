# Copied from Hermes Agent v1.0.8, file plugins/platforms/whatsapp/bridge_ownership.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Non-destructive bridge allocation for multiplexed secondary profiles."""

from pathlib import Path


def _read_port_record(record: Path) -> int:
    try:
        return int(record.read_text(encoding="utf-8-sig").strip())
    except ValueError:
        raise ValueError(f"Bridge port record {record} is not a port number; delete it to allocate a new port") from None


def standalone_bridge_port(home: Path, explicit) -> int:
    """Port for the launch profile's startup and for out-of-process sends; never allocates.

    Explicit config wins, then the profile's persisted record (written when it served as a
    secondary), then the historical default 3000. Startup and delivery share this one
    resolution so they always target the same bridge.
    """
    if explicit is not None:
        port = int(explicit)
    else:
        record = home / "platforms/whatsapp/bridge_port"
        if not record.exists():
            return 3000
        port = _read_port_record(record)
    if not 1 <= port <= 65535:
        raise ValueError(f"Invalid bridge port {port}")
    return port

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
