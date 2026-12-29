# Copied from Hermes Agent v1.0.8, file pm/client.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Synchronous PM mutations in an isolated interpreter, never the app's imports."""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/pm/client.py.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def ensure(name, *, base_env=None, explicit=False, verify=True, progress=None, pause_event=None, download_progress=None):
    """Install a pinned tool, in this Python. Hermes starts a second Python, because its application can have other
    packages than its installer. The packages of ferrmes always have those that the installer needs."""
    from ferrmes_plugin_dependencies import as_from_worker
    from pm.registry import get_package

    get_package(name)  # An unknown name is an error of the caller, not of the installer.
    with as_from_worker():
        from pm.downloader import DownloadPaused
        from pm.install import ensure as install

        if explicit and pause_event is not None and pause_event.is_set():
            raise DownloadPaused("install paused")
        return install(name, base_env=base_env, explicit=explicit, verify=verify, progress=progress,
                       pause_event=pause_event, download_progress=download_progress)


def sync_venv(extras=None, *, explicit=False, plugins=None, repair=False):
    """Build the environment for a change of the plugins, and publish both together."""
    from pathlib import Path

    from ferrmes_plugin_dependencies import as_from_worker
    from pm.environments import refuse_dependency_change
    from pm.plugin_inputs import Selection

    refuse_dependency_change()
    if isinstance(plugins, Selection):
        data = dict(plugins.data)
        config_path = Path(data["home"]) / "config.yaml"
        if "expected_config" not in data:
            from pm.filesystem import file_digest

            data["expected_config"] = file_digest(config_path) or "missing"
        if data["expected_config"] == "missing" and "created_config" not in data:
            from hermes_cli.config import DEFAULT_CONFIG

            # Hermes: `stamp_new_config`. It also carries over AGENT_BROWSER_* of .env, and notes the features in use that
            # left its core. Those need the browser and the table of these features, which are not here.
            data["created_config"] = {"_config_version": DEFAULT_CONFIG["_config_version"]}
        plugins = Selection(data)
    with as_from_worker():
        from pm.install import sync_venv as sync

        sync(extras, explicit=explicit, plugins=plugins, repair=repair)
# ----------------------------------------------------------------------------------------------------

from pm.package import InstallError

_WORKER_ERRORS = {"ValueError": ValueError, "TypeError": TypeError, "KeyError": KeyError,
                  "OSError": OSError, "FileExistsError": FileExistsError,
                  "FileNotFoundError": FileNotFoundError, "PermissionError": PermissionError}


def _raise_worker_error(error: dict):
    """Re-raise a worker failure as the caller-side exception it names."""
    if "package" in error:
        from pm.workspace import ResolutionConflict
        kind = ResolutionConflict if error["type"] == "ResolutionConflict" else InstallError
        raise kind(error["package"], error["cause"], error["remedy"])
    if error["type"] == "DownloadPaused":
        from pm.downloader import DownloadPaused
        raise DownloadPaused(error["message"])
    if error["type"] == "SelectionChanged":
        from pm.publication import SelectionChanged
        raise SelectionChanged(error["message"])
    raise _WORKER_ERRORS.get(error["type"], RuntimeError)(error["message"])

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
