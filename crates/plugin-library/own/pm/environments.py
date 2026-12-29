def base_venv(project_root):
    from pathlib import Path

    # The program folder supplies Python; a generation only supplies its site-packages.
    return Path(project_root).resolve() / ".venv"


def store_root(project_root, *, honor_runtime_override=True):
    # The folder of the program is no installation of Hermes: it has no manifest and no stamp that names another store.
    import os
    from pathlib import Path

    from hermes_constants import get_default_hermes_root

    if honor_runtime_override and (override := os.environ.get("HERMES_RUNTIME_DIR")):
        return Path(override).resolve()
    return get_default_hermes_root() / "tools"


def _warn_publication_recovery_failure(project_root, exc):
    """Warn one time for each process. Hermes names `hermes pm repair`, and that command is not here."""
    import logging

    from pm.environments import _warned_publication_failures

    key = (project_root.resolve(), str(exc))
    if key in _warned_publication_failures:
        return
    _warned_publication_failures.add(key)
    logging.getLogger("pm.environments").warning(
        "%s; continuing on the last committed dependency environment (move this file away to resolve it)", exc)
