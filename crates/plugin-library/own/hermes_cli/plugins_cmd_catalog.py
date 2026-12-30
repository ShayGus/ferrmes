# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def raise_if_removed(*candidates):
    """``PluginOperationError`` when any candidate (name or repo URL) is on the kill list."""
    # ferrmes has the list of the release and reads the saved catalog. It does not get a newer catalog yet.
    from ferrmes_plugin_catalog import REMOVED, _live_removed_entries, _match_removed
    from hermes_cli.plugins_cmd import PluginOperationError

    entries = REMOVED + _live_removed_entries()
    for candidate in candidates:
        removed = _match_removed(str(candidate), entries)
        if removed is not None:
            detail = removed.reason or "no reason recorded"
            if removed.date:
                detail += f" (removed {removed.date})"
            raise PluginOperationError(
                f"Plugin '{removed.name}' was removed from the ferrmes plugin catalog and is blocked from "
                f"installation: {detail}", failure_class="removed_from_catalog")


def installed_plugin_removal(name, plugin_dir):
    from ferrmes_plugin_catalog import _installed_plugin_removal

    return _installed_plugin_removal(name, plugin_dir)
