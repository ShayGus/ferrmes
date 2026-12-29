def base_venv(project_root):
    from pathlib import Path

    # The program folder supplies Python; a generation only supplies its site-packages.
    return Path(project_root).resolve() / ".venv"


def install_state_dir(project_root):
    from pathlib import Path

    # Hermes names this folder after the path of its checkout, and nothing in the folder says that path. ferrmes also
    # finishes what a Hermes left behind there, so it gives the folder itself in place of the checkout.
    from pm.environments import install_key, installs_root, named_install_state_dir

    if Path(project_root).parent == installs_root():
        return Path(project_root)
    return named_install_state_dir() or installs_root() / install_key(project_root)


def store_root(project_root, *, honor_runtime_override=True):
    # The folder of the program is no installation of Hermes: it has no manifest and no stamp that names another store.
    import os
    from pathlib import Path

    from hermes_constants import get_default_hermes_root

    if honor_runtime_override and (override := os.environ.get("HERMES_RUNTIME_DIR")):
        return Path(override).resolve()
    return get_default_hermes_root() / "tools"
