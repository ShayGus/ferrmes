# Copied from Hermes Agent v1.0.8, file hermes_cli/local_runtime/bootstrap.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Bootstrap for the managed runtime: config -> installed binaries -> running supervised server.

One public call, ``ensure_local_runtime(config)``, safe at any session start: disabled or
already-running -> no-op; enabled -> serve the installed build under a supervisor. Kept
import-light: callers gate on config before importing so disabled sessions never pay the import.
"""

from __future__ import annotations

from pathlib import Path
from hermes_cli.local_runtime.gguf import SPLIT_PART_RE, model_id_from_stem


def models_dir() -> Path:
    """Machine-scoped, deliberately NOT profile-scoped: a 20 GB GGUF is a machine asset, and every
    profile shares the one managed server that serves it (same rule as runtimes_root())."""
    from hermes_constants import get_default_hermes_root

    return get_default_hermes_root() / "models"


def staged_in(models_dir: Path, *, require_complete: bool = True) -> list[Path]:
    """Servable GGUFs in a directory: single files, plus split GGUFs once by their first part.
    With ``require_complete`` a split counts only when EVERY part is on disk — a mid-download split
    is not servable and must not surface anywhere as a model. Dangling symlinks and directories
    are not model files; valid symlinks to files remain supported. Companions (a vision projector
    or MTP head placed beside the models) are not models either."""
    from hermes_cli.local_runtime.sideload import is_companion_file

    found = sorted(p for p in models_dir.glob("*.gguf") if p.is_file())
    files = [p for p in found if not is_companion_file(p.name, found)]
    names = {p.name for p in files}
    out = []
    for p in files:
        m = SPLIT_PART_RE.search(p.name)
        if m is None:
            out.append(p)
            continue
        if m.group(1) != "00001":
            continue
        stem, total = p.name[: m.start()], int(m.group(2))
        if not require_complete or all(f"{stem}-{i:05d}-of-{m.group(2)}.gguf" in names
                                       for i in range(2, total + 1)):
            out.append(p)
    return out


def staged_models() -> list[Path]:
    """Servable staged models (continuation parts, incomplete splits and assets/ never count)."""
    return staged_in(models_dir())


def staged_model_ids() -> list[str]:
    return [model_id_from_stem(p.stem) for p in staged_models()]

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
