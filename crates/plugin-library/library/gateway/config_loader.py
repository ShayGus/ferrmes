# Copied from Hermes Agent v1.0.8, file gateway/config_loader.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""config.yaml / gateway.json → ``GatewayConfig.from_dict`` schema (the ``load_gateway_config`` phases).

Precedence for top-level keys: key-presence at the TOP LEVEL of config.yaml wins; the nested
``gateway.<key>`` form (what ``hermes config set gateway.<key>`` produces) is consulted only when the
top-level key is absent — not merely falsy/mistyped — so a present-but-empty top-level value is never
silently replaced by the nested one. Both overwrite whatever legacy gateway.json set.
"""

from pathlib import Path


def read_yaml_layers(home: Path, *, strict_managed: bool = False, local_file: bool = False) -> dict:
    """User ``config.yaml`` with the managed overlay applied — the YAML the gateway loader sees.

    Raises on a malformed user file (the loader then falls back to env + gateway.json WITHOUT the
    managed layer). An ABSENT user file is an empty layer, not a reason to skip the administrator's
    values: a fleet host with no ``config.yaml`` must still honor them. Any pre-activation predicate
    (``gateway.relay.relay_explicitly_disabled``) reads through here so it cannot disagree with
    ``load_gateway_config()`` on which files count. *strict_managed* raises instead of silently
    dropping an unreadable or malformed managed layer. *local_file* reads the file on disk instead of
    the selected config backend, whose client may lock or refresh credentials in *home*.
    """
    from hermes_cli.config_backend import config_exists, local_file_layer, read_config_doc

    config_path = Path(home) / "config.yaml"
    yaml_cfg: dict = {}
    if local_file:
        backend, base = local_file_layer(config_path)
        if backend.exists(base):
            yaml_cfg = backend.read_user_doc(base) or {}
    elif config_exists(config_path):
        yaml_cfg = read_config_doc(config_path) or {}

    from hermes_cli.config import _expand_env_vars

    # ${VAR} / ${env:VAR} expansion — the same primitive the CLI loader applies, so platform
    # adapter settings (webhook secret, api_server key, teams credentials) arrive resolved
    # instead of as literal refs. User layer first: the managed overlay is expanded by
    # apply_managed_overlay itself and must not be re-resolved (config_effective._effective order).
    yaml_cfg = _expand_env_vars(yaml_cfg)

    # Managed scope: overlay administrator-pinned values (this loader bypasses
    # hermes_cli.config.load_config, so managed quick_commands / stt would otherwise be ignored).
    from hermes_cli import managed_scope
    return managed_scope.apply_managed_overlay(yaml_cfg, strict=strict_managed)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
