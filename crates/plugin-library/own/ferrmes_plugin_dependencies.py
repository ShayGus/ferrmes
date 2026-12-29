"""Dependency admission for the program folder, without replacing its Python.

Hermes does the work: `hermes_cli.plugins_admission` and `pm`. This file says where the program folder is, and it has the
calls that the command `hermes plugins install` needs.
"""

import copy
from contextlib import contextmanager, redirect_stdout
from contextvars import ContextVar
from pathlib import Path
import sys

from agent.ssl_verify import install_truststore
from ferrmes_library import MissingName
from hermes_cli.config import (
    DEFAULT_CONFIG, _canonicalize_config, _deep_merge, _expand_env_vars, require_readable_config_before_write,
    user_config_ignored)
from hermes_cli.managed_scope import apply_managed_overlay
from hermes_cli.plugins_admission import admit_plugin_set_change
from hermes_cli.plugins_cmd import PluginOperationError
from hermes_cli.plugins_cmd_install import _install_plugin_python_deps, _read_manifest_for_install
from hermes_cli.venv_sync import collect_superseded_generations
from pm.client import _raise_worker_error, sync_venv
from pm.filesystem import file_digest
from pm.package import InstallError
from pm.plugin_inputs import Candidates, StagedUpdate
from pm.plugins_state import read_home_selection
from pm.workspace import _is_member_candidate, staged_plugin_active


_ROOT = ContextVar("ferrmes_program_root", default=None)


def program_root():
    return _ROOT.get() or Path(sys.executable).resolve().parents[2]


@contextmanager
def program_at(root):
    token = _ROOT.set(Path(root).resolve())
    try:
        yield
    finally:
        _ROOT.reset(token)


# What Hermes tells its user to do, and what a user of ferrmes can do. There is no `hermes pm` here.
_ADVICE = {
    "retry, or run `hermes pm doctor`": "retry",
    "run `hermes pm doctor --repair`, then retry": "delete that cache, then retry",
    "enable security.allow_lazy_installs or run `hermes pm install`": "enable security.allow_lazy_installs",
    "retry in a moment, or run `hermes pm install` to install explicitly": "retry in a moment",
}


def _with_own_commands(text):
    for hermes, ferrmes in _ADVICE.items():
        text = text.replace(hermes, ferrmes)
    return text


@contextmanager
def as_from_worker():
    """Hermes installs in a second Python, and only the name and the text of an error come back from there.

    That Python trusts the certificates of the computer. pm.downloader makes its TLS settings when it is imported, so
    enter this block before the first import of pm.install.
    """
    install_truststore()
    try:
        yield
    except MissingName:
        raise
    except Exception as exc:
        error = {"type": type(exc).__name__, "message": _with_own_commands(str(exc))}
        if isinstance(exc, InstallError):
            error |= {"package": exc.package, "cause": _with_own_commands(exc.cause),
                      "remedy": _with_own_commands(exc.remedy)}
        try:
            _raise_worker_error(error)
        except Exception as for_caller:
            raise for_caller from exc


def repair(root):
    """Build the recorded environment again. Hermes: `repair_dependencies` in pm/recovery.py."""
    with program_at(root), redirect_stdout(sys.stderr):
        sync_venv(repair=True)


def installer_settings():
    """The settings that decide if and how PM may download. Raises when config.yaml cannot be read.

    Hermes: `load_config_readonly`. It waits for a part of the log, and it reads a broken file as an empty one.
    """
    config = require_readable_config_before_write()
    merged = _deep_merge(copy.deepcopy(DEFAULT_CONFIG), {} if user_config_ignored() else config or {})
    return apply_managed_overlay(_expand_env_vars(_canonicalize_config(merged)))


def ask_dependencies(root, tree, manifest, console, *, assume_yes=False):
    """Return (accepted, refusal) without writing Python packages or config."""
    with program_at(root):
        return _install_plugin_python_deps(manifest, Path(tree), console, assume_yes=assume_yes)


def replacement_is_active(root, staged, target):
    with program_at(root):
        return staged_plugin_active(Path(staged), Path(target))


def enable(root, home, name, *, aliases=()):
    """Turn a plugin on and give it its packages, both or none. The refusals are those of `admit_plugin_set_change`."""
    turned_on = {name, name.rsplit("/", 1)[-1], *aliases}
    _select(root, home, {name}, turned_on, plugin=name, settled=(name, *aliases))


def lift_disable(root, home, names):
    """Take these names out of `plugins.disabled`, and give the plugins that count then their packages."""
    _select(root, home, set(), names)


def _select(root, home, added, no_longer_disabled, **who):
    with program_at(root):
        home = Path(home).resolve()
        # Read before the selection: a write between the two reads then counts as a change, and PM refuses.
        expected_config = file_digest(home / "config.yaml") or "missing"
        plugins = (read_home_selection(home) or {}).get("plugins") or {}
        admit_plugin_set_change(set(plugins.get("enabled") or ()) | added,
                                set(plugins.get("disabled") or ()) - no_longer_disabled,
                                active_plugins_dir=home / "plugins", expected_config=expected_config, **who)
        collect_superseded_generations(program_root())


def prepare_memory_provider(root, name, folder):
    """Give a memory provider its packages before `memory.provider` names it.

    Hermes: `prepare_memory_provider_dependencies` in hermes_cli/memory_setup.py, which also looks for built-in providers.
    """
    with program_at(root):
        try:
            extra, member = _read_manifest_for_install(folder).get("extra"), _is_member_candidate(folder)
        except (PluginOperationError, OSError, ValueError) as exc:
            raise InstallError(name, str(exc)) from exc
        extras = [extra] if isinstance(extra, str) and extra else []
        if extras or member:
            sync_venv(extras, explicit=True, plugins=Candidates([folder]) if member else None)
            collect_superseded_generations(program_root())


def publish_replacement(root, staged, target, old_metadata, new_metadata, target_digest):
    """Put a checked tree in its place, with the environment that it needs when it is turned on."""
    with program_at(root):
        sync_venv(explicit=True, plugins=StagedUpdate({
            "staged": str(Path(staged).resolve()), "target": str(Path(target).absolute()),
            "old_metadata": old_metadata, "new_metadata": new_metadata, "target_digest": target_digest}))
        collect_superseded_generations(program_root())
