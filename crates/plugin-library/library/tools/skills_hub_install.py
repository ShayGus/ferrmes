# Copied from Hermes Agent v1.0.8, file tools/skills_hub_install.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Skills Hub install/uninstall/update operations: quarantine staging, install-
target safety (symlink/junction, category-bucket and nested-skill checks),
lock-file-backed uninstall, bundle hashing and upstream update checks.

Split out of ``tools/skills_hub.py``; hub state (paths, ``HubLockFile``, audit log)
is still read from there at call time.
"""

from __future__ import annotations

import shutil
import tempfile
from pathlib import Path
from tools.skills_hub_models import SkillBundle, _validate_bundle_rel_path, _validate_skill_name


def _is_path_redirect(path: Path) -> bool:
    """True when ``path`` is a symlink or (on Windows) a directory junction —
    either lets a writer in ``skills/`` redirect a later ``rmtree`` outside it.
    ``is_junction`` only exists on Python 3.12+ Windows; gate with ``hasattr``."""
    return path.is_symlink() or (hasattr(path, "is_junction") and path.is_junction())


def quarantine_bundle(bundle: SkillBundle) -> Path:
    """Write a skill bundle to the quarantine directory for scanning."""
    from tools.skills_hub import _quarantine_dir, ensure_hub_dirs
    skill_name = _validate_skill_name(bundle.name)
    ensure_hub_dirs()
    # Validate every path before touching disk so a bad member aborts cleanly.
    validated_files = [(_validate_bundle_rel_path(rel_path), content) for rel_path, content in bundle.files.items()]
    quarantine_dir = _quarantine_dir()
    if _is_path_redirect(quarantine_dir):
        raise ValueError(f"Unsafe quarantine directory: {quarantine_dir}")
    # Per-request staging dir so concurrent installs/scans of one name never share a tree; the
    # bundle keeps its own name inside it because the scanner reports ``skill_path.name``.
    staging = Path(tempfile.mkdtemp(prefix=f"{skill_name}-", dir=quarantine_dir))
    dest = staging / skill_name
    try:
        dest.mkdir()
        for rel_path, file_content in validated_files:
            file_dest = dest.joinpath(*rel_path.split("/"))
            file_dest.parent.mkdir(parents=True, exist_ok=True)
            if isinstance(file_content, bytes):
                file_dest.write_bytes(file_content)
            else:
                # newline="" keeps the bundle's LF bytes verbatim; the default None mode would
                # translate to os.linesep on Windows and desync content_hash from bundle_content_hash.
                file_dest.write_text(file_content, encoding="utf-8", newline="")
    except BaseException:
        # Callers only clean up a returned path: a failed or interrupted write must not strand a partial tree.
        shutil.rmtree(staging, ignore_errors=True)
        raise
    return dest

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
