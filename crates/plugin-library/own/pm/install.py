# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def lazy_installs_allowed():
    """May an installation start without a yes of the user? The answer is no when the setting cannot be read."""
    import os

    if os.environ.get("HERMES_DISABLE_LAZY_INSTALLS", "").strip().lower() in ("1", "true", "yes"):
        return False
    try:
        from ferrmes_plugin_dependencies import installer_settings
        from hermes_cli.config import cfg_get

        return cfg_get(installer_settings(), "security", "allow_lazy_installs", default=True) is True
    except Exception:
        return False


def sync_venv(extras=None, *, explicit=False, plugins=None):
    """Build one environment for ferrmes and the plugins of a change, and publish both or none.

    Hermes: `sync_venv` and `_sync_locked` of pm/install.py. The program folder already is the environment without
    plugins, so a change that leaves no plugin with packages builds nothing and goes back to that folder. The extras of
    Hermes, the repair, the plugins that an update turns off and the package for Nix are not here.
    """
    from ferrmes_library import missing_name
    from hermes_cli.runtime_state import finish_publication, recover_publication
    from pm import paths
    from pm.environments import refuse_dependency_change
    from pm.install import (
        _commit_selection, _publication, _publish_unbuilt, _refuse_lazy, _runtime_state_matches, _venv_install_lock,
        lazy_installs_allowed)
    from pm.lock import Facts
    from pm.publication import StagedPlugin, candidate_members
    from pm.receipt import begin, finalize, record_feature_list, record_step, record_venv_rebuild
    from pm.registry import get_package
    from pm.workspace import _recorded_extras

    if extras or plugins is None:
        raise missing_name("pm.install", "_sync_locked")
    refuse_dependency_change()
    token = begin("sync")
    outcome = "failed"
    try:
        package = get_package("venv")
        with _venv_install_lock(patient=explicit):
            root = paths.repo_root()
            recover_publication(root)
            change = _publication(plugins)  # None for candidates: only the environment changes then.
            members = change.members if change is not None else candidate_members(plugins.dirs)
            facts = Facts(paths.runtime_facts_path())
            fact = facts.get("venv") or {}
            if isinstance(change, StagedPlugin) and not change.active:
                _publish_unbuilt(change, "inactive plugin")
            elif not members:
                record_feature_list(_recorded_extras())
                try:
                    if change is not None:
                        change.publish(root)
                    if fact:
                        facts.forget({"venv"})
                    if change is not None:
                        finish_publication(root)
                except BaseException:
                    recover_publication(root)
                    raise
                record_venv_rebuild(False, "already in sync")
            else:
                inputs, enabled = {"plugin_dirs": members}, _recorded_extras()
                stamp = package.expected_stamp(enabled, **inputs)
                current = _runtime_state_matches(fact, stamp)
                if not current and not explicit and not lazy_installs_allowed():
                    raise _refuse_lazy("venv", "venv out of sync")
                record_feature_list(enabled)
                _commit_selection(package, facts, change, enabled=enabled, stamp=stamp, inputs=inputs,
                                  current=current, repair=False, explicit=explicit)
        outcome = "ok"
    except BaseException as exc:
        record_step("dependency-sync", False, f"{type(exc).__name__}: {exc}")
        raise
    finally:
        finalize(outcome, 0 if outcome == "ok" else 1, token=token)
