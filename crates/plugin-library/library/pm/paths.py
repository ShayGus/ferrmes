# Copied from Hermes Agent v1.0.8, file pm/paths.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Where the store, lockfile, and installed-state file live."""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/pm/paths.py.
def repo_root():
    # The program folder: it takes the place of the checkout of Hermes, and holds the environment of the separate Python.
    from pathlib import Path
    import sys

    return Path(sys.executable).resolve().parents[2]


def install_root():
    from pm.paths import repo_root

    return repo_root()
# ----------------------------------------------------------------------------------------------------

from pathlib import Path


def install_stamp_path(project_root: Path) -> Path:
    """THE stamp location for ``project_root``, shared by every stamp reader.

    Beside the code in checkouts, Docker and desktop payloads. A Nix package
    bakes the stamp outside the store's package dir and its wrapper carries
    ``HERMES_INSTALL_ROOT`` for the executing tree only — so the executing
    tree resolves through install_root, any other tree is taken literally.
    PM reads it in sealed stages (the Docker runtime base) before hermes_cli
    ships, so it lives here rather than beside the stewards.
    """
    root = Path(project_root)
    if root.resolve() == repo_root():
        root = install_root()
    return root / "install-stamp.json"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
