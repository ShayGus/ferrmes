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
