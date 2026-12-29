# Copied from Hermes Agent v1.0.8, file hermes_cli/terminal_env.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Unified typed mapping and precedence bridge for ``terminal.*`` -> ``TERMINAL_*`` env vars.

Single source of truth shared by CLI, TUI, gateway, dashboard, ``terminal_tool``,
``hermes config set``, and multiplex ``terminal_scope``.
"""

from __future__ import annotations

import json
import logging
from typing import Any, Mapping, Optional

logger = logging.getLogger(__name__)
# ``terminal.<key>`` -> env var read by tools.terminal_tool. Every key maps to ``TERMINAL_<KEY>``
# except ``backend`` (historically ``TERMINAL_ENV``). Non-secret settings only: ``SUDO_PASSWORD``
# belongs in ``.env`` / secret scope (legacy ``terminal.sudo_password`` has an explicit fallback).
TERMINAL_CONFIG_ENV_MAP: dict[str, str] = {
    "backend": "TERMINAL_ENV",
    **{
        key: f"TERMINAL_{key.upper()}"
        for key in (
            "modal_mode", "degraded_mode", "cwd", "temp_dir", "timeout", "lifetime_seconds",
            "docker_image", "docker_forward_env", "modal_image",
            "daytona_image", "vercel_runtime", "vercel_image", "ssh_host", "ssh_user", "ssh_port", "ssh_key",
            "ssh_sync_files", "ssh_passthrough_env",
            "container_cpu", "container_memory", "container_disk", "container_persistent",
            "docker_volumes", "docker_env", "docker_mount_cwd_to_workspace", "docker_network",
            "docker_extra_args", "docker_shm_size", "docker_run_as_host_user", "docker_snap_compat",
            "docker_persist_across_processes", "docker_shared_container_key",
            "docker_orphan_reaper", "sandbox_dir", "persistent_shell", "home_mode",
        )
    },
}
TERMINAL_CWD_PLACEHOLDERS: frozenset[str] = frozenset({".", "auto", "cwd"})
_WARNED_LEGACY_TERMINAL_KEYS: set[str] = set()


def _warn_legacy_terminal_key_once(key: str, message: str) -> None:
    if key in _WARNED_LEGACY_TERMINAL_KEYS:
        return
    _WARNED_LEGACY_TERMINAL_KEYS.add(key)
    logger.warning(message)


def terminal_env_value(value: Any) -> str:
    """Encode a terminal config value for its ``TERMINAL_*`` env carrier."""
    return json.dumps(value) if isinstance(value, (list, dict)) else str(value)


def terminal_config_value_is_bridgeable(key: str, value: Any) -> bool:
    """Return whether a terminal config value owns its mirrored env var (skips ``None`` and cwd placeholders)."""
    if value is None:
        return False
    return not (key == "cwd" and str(value).strip() in TERMINAL_CWD_PLACEHOLDERS)


def normalize_terminal_mapping(
    mapping: Optional[Mapping[str, Any]], *, warn_legacy: bool = False,
) -> dict[str, Any]:
    """Copy known non-secret terminal keys, mapping explicit legacy ``env_type`` -> ``backend``."""
    if not isinstance(mapping, Mapping):
        return {}
    normalized = {k: v for k, v in mapping.items() if k in TERMINAL_CONFIG_ENV_MAP}
    if "env_type" in mapping:
        if warn_legacy:
            _warn_legacy_terminal_key_once(
                "env_type",
                "config.yaml: `terminal.env_type` is deprecated; rename it to `terminal.backend`.",
            )
        if "backend" not in normalized and mapping["env_type"] is not None:
            normalized["backend"] = mapping["env_type"]
    return normalized


def terminal_config_owned_env_vars(terminal_config: Any) -> set[str]:
    """Return env vars explicitly owned by a raw ``terminal`` config section."""
    normalized = normalize_terminal_mapping(terminal_config)
    return {
        env_var
        for key, env_var in TERMINAL_CONFIG_ENV_MAP.items()
        if key in normalized and terminal_config_value_is_bridgeable(key, normalized[key])
    }


def terminal_config_env_var_for_key(key: str) -> Optional[str]:
    """Return the env var mirrored by a ``terminal.*`` config key."""
    return TERMINAL_CONFIG_ENV_MAP.get(key[len("terminal."):]) if key.startswith("terminal.") else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
