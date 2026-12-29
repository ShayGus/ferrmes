# Copied from Hermes Agent v1.0.8, file pm/extras.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Extras: the runtime features of the python venv.

Feature names ARE pyproject extra names. This table maps each extra to the
import that proves it (the anchor), so availability is one find_spec — no
package-manager machinery on the hot path. sync_venv([extra]) makes an extra
true; pm owns HOW (uv sync inside the venv package).
"""

from __future__ import annotations

from pathlib import Path


def install_hint(extra: str) -> str:
    """The one command users are told to run for a missing extra."""
    return f"hermes pm install --extra {extra}"


DECLINED_EXTRAS_FILENAME = "declined-extras.json"


def declined_extras_path(project_root: Path | None = None) -> Path:
    from pm.environments import install_state_dir
    from pm.paths import repo_root

    return install_state_dir(repo_root() if project_root is None else Path(project_root)) / DECLINED_EXTRAS_FILENAME


def declined_extras(project_root: Path | None = None) -> frozenset[str]:
    """Extras the user dropped with ``hermes pm install --without NAME``.

    Recorded beside the dependency facts, so a carried selection (legacy
    migration, recorded extras, configured-feature auto-installs) never
    re-adds one; only an explicit request (``--extra NAME``) opts back in.
    """
    import json

    path = declined_extras_path(project_root)
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except FileNotFoundError:
        return frozenset()
    except (OSError, ValueError) as exc:
        # Reading a damaged record as "nothing declined" would re-add what the user removed.
        from pm.package import InstallError

        raise InstallError("venv", f"cannot read {path}: {exc}", "fix or delete the file, then retry") from exc
    names = data.get("declined") if isinstance(data, dict) else None
    return frozenset(_canonical(name) for name in names or () if isinstance(name, str))


def _canonical(name: str) -> str:
    """The PEP 685 name uv matches an extra by (``foo_bar`` is ``foo-bar``)."""
    import re

    return re.sub(r"[-_.]+", "-", name).lower()

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
