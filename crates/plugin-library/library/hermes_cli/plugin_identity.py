# Copied from Hermes Agent v1.0.8, file hermes_cli/plugin_identity.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin identity: which plugin a ``plugins.enabled`` / ``plugins.disabled`` entry names.

ONE rule for every reader of those lists: the loader's gate (``plugins_discovery.gate_manifest``), PM's
dependency selection (``pm.plugins_state``), the default-plugin installer (``default_plugins._settled``),
the left-core migration's notices and installers, and ``hermes plugins`` status all ask
:func:`plugin_listed` about a plugin's :func:`plugin_identity`.

A plugin's identity is its registry key (:func:`tree_key`: path-derived ``<category>/<dir>``, or the manifest
name for a flat tree), its manifest ``name:`` and, for a plugin that left core, the bundled key and manifest
name core shipped it under (``left_core_migration.legacy_plugin_keys``). An entry names the plugin exactly when
it is one of those strings: no case folding, no bare leaf of a nested key (``team/qqbot`` is not ``qqbot``),
and a blank entry names nothing. A reader that starts from a config entry resolves the installed tree first
(:func:`installed_trees`, discovery's walk) and asks about THAT tree's identity, so a fork or a nested copy is
judged by its own names, as the loader judges it.

Import-light on purpose: PM's isolated runtime reads selections through here without the agent's packages.
"""

from __future__ import annotations


def tree_key(prefix: str, dir_name: str, manifest_name: str) -> str:
    """Registry key of a plugin tree: ``<prefix>/<dir>`` under a category dir, else its manifest name."""
    return f"{prefix}/{dir_name}" if prefix else manifest_name

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
