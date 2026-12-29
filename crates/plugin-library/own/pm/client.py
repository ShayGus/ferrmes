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
