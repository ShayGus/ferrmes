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


def sync_venv(extras=None, *, explicit=False, plugins=None, repair=False):
    """Build one environment for ferrmes and the plugins of a change, and publish both or none.

    Hermes: `sync_venv` and `_sync_locked` of pm/install.py. The program folder already is the environment without
    plugins, so a change that leaves no plugin with packages builds nothing and goes back to that folder. `repair` builds
    the recorded environment again. The extras of Hermes, the plugins that an update turns off and the package for Nix are
    not here.
    """
    from ferrmes_library import missing_name
    from hermes_cli.runtime_state import finish_publication, recover_publication
    from pm import paths
    from pm.environments import refuse_dependency_change
    from pm.install import (
        _commit_selection, _publication, _publish_unbuilt, _refuse_lazy, _runtime_state_matches, _target_selection,
        _venv_install_lock, lazy_installs_allowed)
    from pm.lock import Facts
    from pm.publication import StagedPlugin, candidate_members
    from pm.receipt import begin, finalize, record_feature_list, record_step, record_venv_rebuild
    from pm.registry import get_package
    from pm.workspace import _recorded_extras

    if repair and (extras is not None or plugins is not None):
        raise ValueError("repair restores the recorded environment; it cannot change features or plugins")
    if extras or (plugins is None and not repair):
        raise missing_name("pm.install", "_sync_locked")
    refuse_dependency_change()
    token = begin("sync")
    outcome = "failed"
    try:
        package = get_package("venv")
        with _venv_install_lock(patient=explicit or repair):
            root = paths.repo_root()
            recover_publication(root)
            facts = Facts(paths.runtime_facts_path(), strict=repair)
            fact = facts.get("venv") or {}
            change = None if repair else _publication(plugins)  # None for candidates: only the environment changes then.
            members = () if repair else change.members if change is not None else candidate_members(plugins.dirs)
            if isinstance(change, StagedPlugin) and not change.active:
                _publish_unbuilt(change, "inactive plugin")
            elif repair and fact:
                enabled, stamp, inputs = _target_selection(package, fact, extras=None, inputs={}, repair=True,
                                                           shipped=None, frozen=None)
                record_feature_list(enabled)
                _commit_selection(package, facts, None, enabled=enabled, stamp=stamp, inputs=inputs,
                                  current=False, repair=True, explicit=explicit)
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


def _target_selection(package, fact, *, extras, inputs, repair, shipped, frozen):
    """The packages that a repair must reach: those of the record, never those of the settings of today."""
    from pm.package import InstallError

    if (not isinstance(fact.get("extras"), list) or any(not isinstance(extra, str) for extra in fact["extras"])
            or not isinstance(fact.get("stamp"), str) or not fact["stamp"]):
        raise InstallError("venv", "recorded dependency selection is incomplete; refusing to change its graph")
    return list(fact["extras"]), fact["stamp"], {"repair": True}
