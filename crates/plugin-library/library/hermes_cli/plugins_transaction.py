# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_transaction.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Publish plugin code and its dependency selection through one recoverable handoff."""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/plugins_transaction.py.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def publish_plugin(staged, target, old_metadata, new_metadata, *, target_digest=None, require_consent=False,
                   assume_consent=False):
    # Hermes gives the change to its package manager, which has programs that ferrmes does not have.
    from ferrmes_missing_names import missing_names
    from ferrmes_plugin_dependencies import ask_dependencies, publish_replacement, replacement_is_active
    from hermes_cli.plugins_cmd import PluginOperationError, _console, _literal
    from hermes_cli.plugins_cmd_install import _read_manifest_for_install
    from pm.paths import repo_root
    from pm.store import tree_digest

    root, console = repo_root(), _console()
    for line in missing_names(staged):
        console.print("[yellow]Warning:[/yellow]", _literal(line))
    if require_consent and not assume_consent and replacement_is_active(root, staged, target):
        consented, reason = ask_dependencies(root, staged, _read_manifest_for_install(staged), console)
        if not consented:
            outcome = ("Reinstall declined: {}. The installed plugin and active environment are unchanged."
                       if target.exists() else "Install declined: {}. Nothing was installed.")
            raise PluginOperationError(outcome.format(reason),
                                       failure_class=getattr(reason, "failure_class", None) or "other")
    if target_digest is None and target.exists():
        target_digest = tree_digest(target)
    publish_replacement(root, staged.resolve(), target.absolute(), old_metadata, new_metadata, target_digest)
# ----------------------------------------------------------------------------------------------------

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
