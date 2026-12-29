# Copied from Hermes Agent v1.0.8, file pm/features.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The enabled-features file: the exact extras the install carries.

The bundle is built with `uv sync --all-extras` minus the declared
opt-in extras (`opt_in_extras`), but WHICH extras
actually resolve differs per platform (markers gate some off). The
shipped default is the EXACT list that installed — written at bundle
time beside the payload, read at sync time:

- lazy installs OFF (security.allow_lazy_installs: false): the feature
  list is FROZEN to this file; pm sync never deviates from it and never
  installs a plugin dep.
- lazy installs ON: the file is the baseline; extras union on top.
"""

from __future__ import annotations

from pathlib import Path


def declared_extras(repo_dir: Path) -> list[str]:
    """Every extra the repo's pyproject declares."""
    import tomllib

    with (repo_dir / "pyproject.toml").open("rb") as f:
        data = tomllib.load(f)
    return sorted(data.get("project", {}).get("optional-dependencies", {}))


def opt_in_extras(repo_dir: Path) -> list[str]:
    """Extras that only an explicit selection installs, never an all-extras build.

    ``[tool.hermes] opt-in-extras`` in the repo's pyproject. They stay
    installable through ``sync_venv([extra])``; bundles and other
    ``--all-extras`` builds leave them out, so their closures are absent
    from shipped payloads and from the recorded feature list.
    """
    import tomllib

    with (repo_dir / "pyproject.toml").open("rb") as f:
        data = tomllib.load(f)
    names = data.get("tool", {}).get("hermes", {}).get("opt-in-extras", [])
    declared = set(data.get("project", {}).get("optional-dependencies", {}))
    unknown = sorted(set(names) - declared)
    if unknown:
        raise ValueError(f"[tool.hermes] opt-in-extras names undeclared extras: {unknown}")
    return sorted(set(names))

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
