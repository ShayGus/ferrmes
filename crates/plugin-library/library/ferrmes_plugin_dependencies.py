"""The one place where an installation asks about the packages of a plugin and changes the active plugins.

ferrmes does not install packages of Python or Node yet, so a plugin that declares some is refused here, before anything is
in its place. Each function takes the folder of the program, because the environment with the packages belongs to it.
"""

from contextlib import contextmanager
from pathlib import Path

from hermes_cli.config import DEFAULT_CONFIG
from hermes_cli.runtime_state import finish_publication, recover_publication, runtime_lock
from pm.environments import refuse_dependency_change
from pm.filesystem import file_digest
from pm.plugin_declarations import read_python_declaration
from pm.plugins_state import read_home_selection
from pm.publication import PluginSelection, StagedPlugin
from pm.workspace import staged_plugin_active


def ask_dependencies(root, tree, manifest, console, *, assume_yes=False):
    """Whether the user accepts the packages of the plugin in *tree*, and why not."""
    if reason := _refusal(Path(tree)):
        return False, reason
    return True, None


def replacement_is_active(root, staged, target):
    """Whether the plugin is on once *staged* is in the place of *target*."""
    return staged_plugin_active(Path(staged), Path(target))


def enable(root, home, name, *, aliases=()):
    """Turns the plugin on in config.yaml. After an error, all is as it was."""
    home = Path(home).resolve()
    with _publication(root):
        expected = file_digest(home / "config.yaml") or "missing"
        plugins = (read_home_selection(home) or {}).get("plugins") or {}
        enabled = set(plugins.get("enabled") or ()) | {name}
        disabled = set(plugins.get("disabled") or ()) - {name, name.rsplit("/", 1)[-1], *aliases}
        PluginSelection({"home": str(home), "enabled": enabled, "disabled": disabled, "expected_config": expected,
                         "created_config": {"_config_version": DEFAULT_CONFIG["_config_version"]},
                         "settled": (name, *aliases)}).publish(root)
        finish_publication(root)


def publish_replacement(root, staged, target, old_metadata, new_metadata, target_digest):
    """Puts *staged* in the place of *target*, with its record. After an error, all is as it was."""
    if reason := _refusal(Path(staged)):
        raise ValueError(reason)
    with _publication(root):
        StagedPlugin({"staged": str(staged), "target": str(target), "old_metadata": old_metadata,
                      "new_metadata": new_metadata, "target_digest": target_digest}).publish(root)
        finish_publication(root)


def _refusal(tree):
    try:
        declaration = read_python_declaration(tree)
    except Exception as exc:
        return f"invalid Python dependency declaration: {exc}"
    if declaration.installs_packages or (tree / "package.json").is_file():
        return "ferrmes cannot install the Python or Node packages of a plugin yet"
    return None


@contextmanager
def _publication(root):
    # A stop in between leaves the journal of Hermes. The next start of ferrmes or the next change finishes it.
    refuse_dependency_change()
    with runtime_lock(root, timeout=None):
        recover_publication(root)
        try:
            yield
        except BaseException:
            recover_publication(root)
            raise
