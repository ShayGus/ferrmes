# Copied from Hermes Agent v1.0.8, file gateway/platform_env.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Declarative env-credential bridge a platform plugin attaches to its ``PlatformEntry``.

A platform declares ``env_overrides`` (ordered ``step(config)`` callables, usually :class:`EnvCred`,
:func:`home_step`, :func:`reply_mode_step`) and ``env_enable_credentials`` (the env names its
explicit-disable WARNING cites). ``gateway.config_env._apply_env_overrides`` runs the steps of every
platform with activation evidence, so the data lives with the adapter instead of in a core table.

Import-light on purpose (only ``gateway.config``): adapters import it at module load.
"""


def strip_slash(value: str) -> str:
    return value.rstrip("/")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
