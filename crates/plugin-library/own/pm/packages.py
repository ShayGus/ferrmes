# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
from pm.package import StatePackage
from pm.registry import register


@register
class Venv(StatePackage):
    """The environment of ferrmes and its plugins, solved together from the pyproject.toml and uv.lock of the program.

    Hermes: pm/packages.py. Here the Python is the one of the program folder, never one of the tool store. The Nix package
    of Hermes is not here.
    """

    name = "venv"
    deps = ("uv",)

    def __init__(self, project_root=None):
        self._project_root = project_root

    def project_root(self):
        from pm.paths import repo_root

        return repo_root() if self._project_root is None else self._project_root

    def venv_dir(self):
        from pm.environments import selected_venv

        return selected_venv(self.project_root())

    def expected_stamp(self, extras, *, plugin_dirs):
        import hashlib
        import json
        import platform

        from pm.packages import _layout_digest, _uv_lock_digest
        from pm.store import current_target
        from pm.workspace import members_stamp

        h = hashlib.sha256()
        h.update(_uv_lock_digest(self.project_root() / "uv.lock"))
        h.update(_layout_digest(self.project_root()))
        h.update(",".join(sorted(extras)).encode())
        h.update(json.dumps((platform.python_version(), current_target())).encode())
        h.update(members_stamp(plugin_dirs).encode())
        return h.hexdigest()

    def apply(self, extras, *, plugin_dirs=None, repair=False, explicit=False, skip_invalid_secondary=False):
        """Prepare one complete environment; the caller commits its selection."""
        import shutil
        import sys
        import uuid
        from pathlib import Path

        from pm.environment import managed_environment
        from pm.environments import install_state_dir, mark_generation, runtime_facts_path, venv_python
        from pm.filesystem import long_root
        from pm.lock import Facts
        from pm.native_build import source_build_environment
        from pm.package import InstallError
        from pm.plugins_state import enabled_plugins_ordered
        from pm.recovery import validate_environment
        from pm.workspace import CORE_LOCK_RECORD, core_lock_upgrades, lock_and_sync

        project = self.project_root()
        generation = install_state_dir(project) / "environments" / uuid.uuid4().hex
        candidate = generation / "venv"
        environment = managed_environment(candidate, env=source_build_environment(project),
                                          explicit=explicit or repair, output=sys.stderr)
        # A broken config.yaml of another profile refuses the change: without it, the members of that profile would go.
        if not repair:
            enabled_plugins_ordered(skip_invalid_secondary=skip_invalid_secondary)
        try:
            generation.mkdir(parents=True)
            mark_generation(generation, complete=False)
            environment.create()
            prior = Facts(runtime_facts_path(project), strict=repair).get("venv") or {}
            core, replay = project / "uv.lock", None
            if repair:
                if not all(isinstance(prior.get(key), str) and prior[key] for key in ("environment", "resolved_lock")):
                    raise InstallError(self.name, "recorded dependency paths are incomplete; refusing to drop plugins")
                recorded = Path(prior["resolved_lock"]).resolve()
                previous = Path(prior["environment"]).resolve().parent
                if (previous.parent != generation.parent.resolve() or recorded != previous / "workspace" / "uv.lock"
                        or not recorded.is_file()):
                    raise InstallError(self.name, "recorded dependency lock is missing; refusing to drop plugins")
                replay = recorded.parent
            seed = Path(prior["resolved_lock"]) if not repair and prior.get("resolved_lock") else core
            upgrade = core_lock_upgrades(core, seed, python=environment.python) if seed != core else []
            lock_and_sync(plugin_dirs or [], extras, root=generation / "workspace", seed_lock=seed, frozen=repair,
                          replay=replay, source=project, environment=environment, upgrade=upgrade)
            resolved_lock = generation / "workspace" / "uv.lock"
            if not repair:
                shutil.copyfile(core, resolved_lock.with_name(CORE_LOCK_RECORD))
            environment.check(resolved_lock)
            if repair:
                validate_environment([str(venv_python(candidate)), "-I"], env=dict(environment.env),
                                     cwd=resolved_lock.parent)
            mark_generation(generation, complete=True)
        except BaseException:
            shutil.rmtree(long_root(generation), ignore_errors=True)
            raise
        return {"environment": candidate, "resolved_lock": resolved_lock}
