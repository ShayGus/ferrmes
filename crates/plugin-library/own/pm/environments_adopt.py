def _shipped_environment(project_root):
    from pm.environments import base_venv, venv_python

    shipped = base_venv(project_root)
    return shipped if venv_python(shipped).is_file() else None
