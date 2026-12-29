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
