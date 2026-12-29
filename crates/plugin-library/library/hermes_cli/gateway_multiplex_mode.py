# Copied from Hermes Agent v1.0.8, file hermes_cli/gateway_multiplex_mode.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Boot-time verdict for ``gateway.multiplex_profiles`` (the default is on, and there is no opt-out).

``GatewayConfig.from_dict`` leaves the flag ``None`` when neither config.yaml nor
``GATEWAY_MULTIPLEX_PROFILES`` set it. Turning the default on must not make a default gateway
double-bind a fleet that still runs per-profile gateways (two pollers on one bot token, port
fights), so the implicit default is a *request*: the gateway runs the same preflight
``hermes gateway migrate --multiplex`` runs and multiplexes only when the fold would have been
safe. An explicit ``true`` is never second-guessed.

An explicit ``false`` is RETIRED (multiplex-only ruling): it parses, it is logged, and it is then
resolved exactly like an unset key. The key itself survives because it is still the RUNTIME
mode flag every scoped code path reads (``config.multiplex_profiles``) — what it can no longer do
is pin a second gateway process onto this host.

The refusal is logged, never fatal: the gateway comes up standalone exactly as before the
default flipped, and the log names the blocker plus ``hermes gateway migrate --multiplex``.
"""

from __future__ import annotations

from pathlib import Path
from typing import Optional


def explicit_multiplex_flag(default_home: Path) -> Optional[bool]:
    """The operator's explicit choice for the DEFAULT profile's gateway: a recognized
    ``GATEWAY_MULTIPLEX_PROFILES``, else ``gateway.multiplex_profiles`` (or the top-level alias) as
    written in its config.yaml; ``None`` when neither is set. Raw read on purpose: the callers are
    other processes (``hermes -p X ...`` has X's config loaded) asking about the default's file."""
    from hermes_cli.config_backend import config_exists
    from gateway.config import _env_multiplex_profiles_override
    from utils.booleans import parse_bool_token
    env = _env_multiplex_profiles_override()
    if env is not None:
        return env
    cfg_path = Path(default_home) / "config.yaml"
    if not config_exists(cfg_path):
        return None
    from hermes_cli.config import read_user_config_raw
    cfg = read_user_config_raw(cfg_path) or {}
    gateway_section = cfg.get("gateway") if isinstance(cfg.get("gateway"), dict) else {}
    value = cfg.get("multiplex_profiles")
    if value is None:
        value = gateway_section.get("multiplex_profiles")
    if value is None:
        return None
    if isinstance(value, str):
        parsed = parse_bool_token(value)
        return True if parsed is None else parsed
    return bool(value)


def settled_explicit_flag(value: Optional[bool]) -> Optional[bool]:
    """How boot reads an explicit ``multiplex_profiles``: ``true`` is final; the retired ``false``
    settles exactly like an unset key (``None``: the boot preflight decides)."""
    return True if value else None


def host_serves_named_profile(default_home: Path, home: Path) -> Optional[bool]:
    """Offline twin of the boot verdict for named profile *home* under *default_home*'s gateway:
    ``False`` for a ``gateway.standalone: true`` secondary (``profiles_to_serve`` never serves it),
    ``True`` for an explicit ``true`` on the default, ``None`` when boot settles it (unset or the
    retired ``false``, see :func:`resolve_multiplex_mode`)."""
    from hermes_cli.profiles import profile_is_standalone
    if profile_is_standalone(home):
        return False
    return settled_explicit_flag(explicit_multiplex_flag(default_home))

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
