# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def install_node_sidecar(plugin_dir, *, explicit=False):
    import os
    from pathlib import Path
    import subprocess

    from ferrmes_plugin_tools import npm_executables

    if not (plugin_dir / "package.json").is_file():
        return None
    if not explicit:
        from ferrmes_library import missing_name

        raise missing_name("pm.install", "lazy_installs_allowed")
    action = "ci" if (plugin_dir / "package-lock.json").is_file() else "install"
    try:
        node, npm = npm_executables()
        env = {**os.environ, "PATH": os.pathsep.join([str(Path(node).parent), os.environ.get("PATH", "")])}
        proc = subprocess.run([node, npm, action, "--no-audit", "--no-fund"], cwd=plugin_dir,
                              capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=900,
                              env=env, check=False)
    except Exception as exc:
        return f"npm {action} failed to run: {exc}"
    if proc.returncode:
        return f"npm {action} exited {proc.returncode}: {(proc.stderr or proc.stdout or '').strip()[-300:]}"
    return None


def _resolve_target_environment(*, python=None, target_env=None):
    from packaging.markers import default_environment
    from pm.workspace import _target_environment

    if target_env is not None:
        return target_env, True
    if python is not None:
        return _target_environment(python), True
    # Ferrmes builds and loads with the Python executing the admission code.
    return default_environment(), True


def _recorded_extras():
    # The program folder has no selectable core extras.
    return []
