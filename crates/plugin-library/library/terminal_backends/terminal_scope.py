# Copied from Hermes Agent v1.0.8, file terminal_backends/terminal_scope.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Per-turn terminal scope: profile-scoped TERMINAL_* policy.

Multiplexed surfaces (gateway, dashboard/TUI, cron) serve several profiles from one process;
mirroring terminal settings into ``os.environ`` let the first profile pin its backend onto
everyone else (sandbox escape). The ``terminal`` field of the runtime scope state
(``hermes_scope``) holds the active profile's COMPLETE ``TERMINAL_*`` policy; while bound, ``terminal_env`` resolves ONLY from it
(omitted keys -> defined default, never ambient env). If the policy cannot be resolved a
*refusal* scope is installed and terminal execution raises :class:`TerminalPolicyUnavailable`.
"""

from __future__ import annotations

from pathlib import Path
from typing import Any, Optional
from hermes_cli import profile_env
from hermes_cli.terminal_env import (
    TERMINAL_CONFIG_ENV_MAP,
    normalize_terminal_mapping,
    terminal_config_value_is_bridgeable,
    terminal_env_value,
)

# Keys whose default lives in terminal_tool.py, not DEFAULT_CONFIG (which wins on overlap);
# without them the projection is not total.
_TOOL_LEVEL_DEFAULTS: dict[str, Any] = {
    "cwd": ".", "ssh_host": "", "ssh_user": "", "ssh_port": 22, "ssh_key": "",
    "docker_orphan_reaper": True, "docker_persist_across_processes": True,
    "sandbox_dir": "", "lifetime_seconds": 300, "docker_shared_container_key": "",
    "home_mode": "auto",
}


class TerminalPolicyUnavailable(Exception):
    """The routed profile's ``.env``/``config.yaml`` exists but cannot be read/parsed."""


class TerminalPolicyRefusal(dict[str, str]):
    """Marker scope (empty dict subclass) installed when policy resolution failed."""

    def __init__(self, reason: str) -> None:
        super().__init__()
        self.reason = reason


def reset_terminal_scope(token) -> None:
    token.reset()


def _apply_terminal_mapping(scope: dict[str, str], mapping: dict[str, Any]) -> None:
    # Keep cwd unexpanded here: hosted scopes resolve `~` inside the agent's sandbox,
    # never against this host's HOME (see tools/terminal_tool.py:928-933).
    normalized = normalize_terminal_mapping(mapping)
    for cfg_key, value in normalized.items():
        if not terminal_config_value_is_bridgeable(cfg_key, value):
            continue
        scope[TERMINAL_CONFIG_ENV_MAP[cfg_key]] = terminal_env_value(value)


def _code_default_terminal_scope() -> dict[str, str]:
    from hermes_cli.config_defaults import DEFAULT_CONFIG

    scope: dict[str, str] = {}
    _apply_terminal_mapping(scope, {**_TOOL_LEVEL_DEFAULTS, **(DEFAULT_CONFIG.get("terminal") or {})})
    return scope


def build_profile_terminal_scope(
    hermes_home: Any, *, env_overlay: Optional[dict[str, str]] = None) -> dict[str, str]:
    """Build the COMPLETE effective ``TERMINAL_*`` policy for a profile home.

    Projection: ``DEFAULT_CONFIG['terminal']`` <- profile ``.env`` TERMINAL_* <- *env_overlay*
    <- profile ``config.yaml`` ``terminal:`` <- managed-scope ``terminal:``. Total by construction,
    so a bound scope never widens back to ambient authority. Raises :class:`TerminalPolicyUnavailable`
    if a present file is unreadable, except a ``.env`` that refuses reads while managed scope pins
    ``terminal.backend``.

    *env_overlay* is a TRUSTED ``TERMINAL_*`` mapping captured from the launch process before
    multiplexing began (``tui_gateway/launch_profile_policy.py``): the launch profile's
    env-only policy (``TERMINAL_ENV=ssh`` from systemd, ``op run``, a launcher bridge) has no
    file to rebuild it from, and reading live ``os.environ`` here is the leak this module
    closes. It sits where the process env sits in the standalone bridge — explicit YAML keys
    still win (``apply_terminal_config_to_env``).
    """
    from hermes_cli import managed_scope
    from hermes_cli.config import _deep_merge
    from hermes_cli.config_backend import config_exists

    home = Path(hermes_home)
    scope = _code_default_terminal_scope()
    default_image = scope.get("TERMINAL_DOCKER_IMAGE")
    env_path = home / ".env"
    if env_path.exists():
        # load_env_file swallows OSError by design (secret scope fails soft); an unreadable
        # profile .env must fail closed here, unless managed scope pins the backend: a sandbox
        # launcher withholds the .env and pins the backend there, and load_env_file reads it as {}.
        try:
            env_path.read_bytes()
        except Exception as exc:
            if not isinstance(exc, PermissionError) or managed_scope.pinned_terminal_backend() is None:
                raise TerminalPolicyUnavailable(f"cannot read {env_path}: {exc}") from exc

        dotenv = profile_env.load_env_file(env_path)
        scope.update((k, str(v)) for k, v in dotenv.items() if k.startswith("TERMINAL_"))
        # Provenance, not value: an image WRITTEN in the profile's .env is the user's choice even when
        # it spells the default (same rule apply_terminal_config_to_env applies to a set env var).
        image_pinned = "TERMINAL_DOCKER_IMAGE" in dotenv
    else:
        image_pinned = False
    if env_overlay:
        scope.update((k, str(v)) for k, v in env_overlay.items()
                     if k.startswith("TERMINAL_") and k != "TERMINAL_DOCKER_IMAGE_PINNED")
        # The overlay is the LAUNCHER's environment: its pin verdict is about the launcher's profile and
        # is never inherited, and the bridge backfills TERMINAL_DOCKER_IMAGE for defaults too, so only a
        # value that differs from the default can prove a choice made there.
        if env_overlay.get("TERMINAL_DOCKER_IMAGE") not in (None, default_image):
            image_pinned = True
    # Read config.yaml directly, not via read_raw_config() (which collapses "missing" and
    # "unparseable" into {}): present-but-unparseable must fail closed.
    config_path = home / "config.yaml"
    try:
        has_config = config_exists(config_path)
    except Exception as exc:
        raise TerminalPolicyUnavailable(f"cannot resolve terminal config in {home}: {exc}") from exc
    raw_terminal = None
    if has_config:
        from hermes_cli.config_backend import read_config_doc_readonly

        try:
            # Signature-cached: a scope is rebuilt per routed turn/poll, the file rarely changes.
            raw = read_config_doc_readonly(config_path)
        except Exception as exc:
            raise TerminalPolicyUnavailable(f"cannot parse {config_path}: {exc}") from exc
        if raw and not isinstance(raw, dict):  # the loaders read it as {}: every setting lost
            raise TerminalPolicyUnavailable(f"cannot parse {config_path}: top-level YAML is not a mapping")
        raw_terminal = raw.get("terminal") if isinstance(raw, dict) else None
        if isinstance(raw_terminal, dict):
            _apply_terminal_mapping(scope, raw_terminal)
            image_pinned = image_pinned or raw_terminal.get("docker_image") is not None
    managed_terminal = managed_scope.apply_managed_overlay({}).get("terminal")
    if isinstance(managed_terminal, dict):
        # Managed scope applies last, merged per key into the profile's mapping as load_config() merges
        # them, so a managed docker_env entry keeps the profile's other entries. A null value pins nothing.
        _apply_terminal_mapping(
            scope, _deep_merge(raw_terminal if isinstance(raw_terminal, dict) else {}, managed_terminal))
        image_pinned = image_pinned or managed_terminal.get("docker_image") is not None
    scope["TERMINAL_DOCKER_IMAGE_PINNED"] = "1" if image_pinned else "0"
    _resolve_scope_cwd_placeholder(scope)
    return scope


def _resolve_scope_cwd_placeholder(scope: dict[str, str]) -> None:
    """Give a scope with no explicit ``terminal.cwd`` the same resolved ``TERMINAL_CWD`` a standalone
    gateway computes at import (``gateway/run.py``: local backend → ``$HOME``; docker with the
    workspace mount → the host cwd signal; other backends → unset). Without it a routed turn's
    ``resolve_agent_cwd()`` falls back to the multiplexer PROCESS cwd (wherever ``hermes gateway``
    was launched), so the system prompt, context-file discovery and the local terminal all run in
    a directory the profile's standalone gateway would never have used."""
    if scope.get("TERMINAL_CWD"):
        return
    from gateway.cwd_placeholder import resolve_placeholder_terminal_cwd

    resolved = resolve_placeholder_terminal_cwd(
        configured_cwd="", terminal_backend=scope.get("TERMINAL_ENV", ""),
        messaging_cwd=None,
        docker_mount_cwd_to_workspace=scope.get(
            "TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE", "false").strip().lower() in {"true", "1", "yes"},
        home_fallback=str(Path.home()),
    )
    if resolved:
        scope["TERMINAL_CWD"] = resolved

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
