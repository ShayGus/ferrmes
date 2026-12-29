# Copied from Hermes Agent v1.0.8, file hermes_cli/left_core_migration/hints.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""What the rest of Hermes says about a feature that left core: install hints for a platform, provider,
terminal backend, host, moved command or plugin name, and the env names and legacy plugin keys the rows
reserve.
"""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/left_core_migration/hints.py.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def legacy_plugin_alias(name):
    from hermes_cli.left_core_migration.hints import _plugin_aliases

    return _plugin_aliases().get(name, "")


def legacy_plugin_keys(plugin):
    from hermes_cli.left_core_migration.hints import _plugin_aliases

    return {key for key, name in _plugin_aliases().items() if name == plugin}


def _plugin_aliases():
    import json
    from pathlib import Path

    return json.loads(Path(__file__).with_name("plugin_aliases.json").read_bytes())
# ----------------------------------------------------------------------------------------------------

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
