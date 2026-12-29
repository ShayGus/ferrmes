# Copied from Hermes Agent v1.0.8, file pm/_uv.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Pinned tool acquisition for PM's private Python engine; never worker API."""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/pm/_uv.py.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def _toolchain(*, realize=True, explicit=False):
    """The pinned uv of the tool store, and the Python of the program folder instead of the pinned one."""
    from pathlib import Path

    from pm.environments import base_venv, venv_python
    from pm.filesystem import native
    from pm.install import _installed_location, _lockfile, ensure
    from pm.package import InstallError
    from pm.paths import repo_root
    from pm.registry import get_package
    from pm.store import current_target

    package, target = get_package("uv"), current_target()
    if realize:
        ensure("uv", explicit=explicit)
    location = _installed_location(package, _lockfile(), target)
    if location is None:
        if not realize:
            return None
        raise InstallError("uv", "pinned tool is unavailable", "run `hermes pm install`")
    facts, store = location
    binary = package.binary(store.entry(facts.get("uv")["entry"]), target)
    if binary is None or not binary.is_file():
        if not realize:
            return None
        raise InstallError("uv", "installed binary is missing", "run `hermes pm install`")
    return Path(native(binary)), venv_python(base_venv(repo_root()))
# ----------------------------------------------------------------------------------------------------

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
