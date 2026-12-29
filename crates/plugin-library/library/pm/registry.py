# Copied from Hermes Agent v1.0.8, file pm/registry.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Package registry and dependency walk."""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/pm/registry.py.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# Hermes also has pm.security_packages, with tools for its secret stores and its proxy.
_BUILTIN_MODULES = ("pm.packages",)


def get_package(name):
    """The tools for plugins are here. The others of pm/lock.json belong to parts of Hermes that ferrmes does not have."""
    from ferrmes_library import missing_name
    from pm.lock import Lockfile
    from pm.paths import lockfile_path
    from pm.registry import _builtins_loaded

    packages = _builtins_loaded()
    if name in packages:
        if name == "uv":
            # Hermes lets uv bring the pinned Python. ferrmes loads the packages into its own one.
            packages[name].deps = ()
        return packages[name]
    if name in Lockfile(lockfile_path()).names():
        raise missing_name("pm.packages", name)
    raise KeyError(f"unknown package: {name}")
# ----------------------------------------------------------------------------------------------------

import importlib
import importlib.util
import sys
from pm.package import Package

_packages: dict[str, Package] = {}


def _builtins_loaded() -> dict[str, Package]:
    """Register the built-in definitions on first read, not on ``import pm``.

    Process boot imports ``pm.environments`` before any dependency is importable;
    pulling the whole package catalogue (downloader, network) in with it would
    cost every launch ~40ms and break the stripped payloads that ship only the
    pre-import files.
    """
    for module in _BUILTIN_MODULES:
        if module not in sys.modules:
            importlib.import_module(module)
    return _packages


def register(cls):
    instance = cls()
    if not instance.name:
        raise ValueError("package has no name")
    _packages[instance.name] = instance
    return cls


def all_packages() -> list[str]:
    return sorted(_builtins_loaded())


def walk(names: list[str]) -> list[Package]:
    """Deps-first topological order over the requested packages."""
    seen: dict[str, Package] = {}

    def visit(name: str, chain: tuple[str, ...]) -> None:
        if name in chain:
            cycle = " -> ".join(chain + (name,))
            raise ValueError(f"dependency cycle: {cycle}")
        if name in seen:
            return
        package = get_package(name)
        for dep in package.deps:
            visit(dep, chain + (name,))
        seen[name] = package

    for name in names:
        visit(name, ())
    return list(seen.values())

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
