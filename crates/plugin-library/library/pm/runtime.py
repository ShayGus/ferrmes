# Copied from Hermes Agent v1.0.8, file pm/runtime.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The dependency manager's runtime, independent of the application graph.

Only the bootstrap below runs in the caller's interpreter. It never imports
application dependencies or adds the manager's dependencies to that process.
"""

from __future__ import annotations

import json
from pathlib import Path
import sys
from pm.package import InstallError


def is_runtime() -> bool:
    if (Path(sys.prefix) / "pm-runtime.json").is_file():
        return True
    resident = _resident_runtime()
    return resident is not None and str(resident[1]) in sys.path


def _install_stamp(project: Path) -> dict | None:
    from pm.paths import install_stamp_path

    try:
        stamp = json.loads(install_stamp_path(project).read_text(encoding="utf-8-sig"))
    except FileNotFoundError:
        return None
    except (OSError, ValueError) as exc:
        raise InstallError("pm-runtime", "invalid package install stamp", "reinstall this application") from exc
    return stamp if isinstance(stamp, dict) else None


def _resident_runtime() -> tuple[Path, Path] | None:
    from pm.environments import payload_root
    from pm.paths import repo_root

    project = repo_root()
    # Only a manifest that names this tree makes it a payload: an unrelated manifest.json beside a
    # source checkout must not demand a packaged runtime that was never shipped (#129301). The
    # Docker image's in-place payload (manifest on the tree itself) resolves through its stamp.
    payload = project.parent if payload_root(project) == project.parent else None
    stamp = None if payload is not None else _install_stamp(project)
    # A sealed Desktop bundle whose manifest is damaged still ships its runtime: its stamp,
    # not the manifest, says so, and it must never fall back to a mutable bootstrap.
    if stamp is not None and stamp.get("payload") not in (None, "bootstrap") and (project.parent / "manifest.json").is_file():
        payload = project.parent
    if payload is not None:
        runtime = payload / "pm-runtime"
    else:
        if stamp is None or stamp.get("distribution") not in ("nix", "docker"):
            return None
        value = stamp.get("pmRuntime")
        if not isinstance(value, str) or not Path(value).is_absolute():
            raise InstallError("pm-runtime", "packaged PM runtime is missing", "reinstall this application")
        runtime = Path(value)
    try:
        marker = json.loads((runtime / "pm-runtime.json").read_text(encoding="utf-8"))
        python = (runtime / marker["python"]).resolve()
        site = (runtime / marker["sitePackages"]).resolve()
    except (OSError, ValueError, KeyError, TypeError) as exc:
        raise InstallError("pm-runtime", "packaged PM runtime is missing or invalid", "reinstall this application") from exc
    # Native payloads must remain self-contained. Nix's independent derivation
    # instead refers to its immutable interpreter/dependencies in /nix/store.
    if (not python.is_file() or not site.is_dir()
            or (payload is not None and (not python.is_relative_to(payload) or not site.is_relative_to(runtime)))):
        raise InstallError("pm-runtime", "packaged PM paths are missing or escape the payload", "reinstall this application")
    return python, site

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
