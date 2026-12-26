# Copied from Hermes Agent v1.0.8, file tools/skills_sync.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Skills Sync -- manifest-based seeding and updating of bundled skills. Copies repo skills/ into
~/.hermes/skills/, tracking each synced skill's origin hash in .bundled_manifest (v2 "name:hash"
lines; v1 plain names auto-migrate). NEW skills are copied and recorded; EXISTING skills update
only when bundled changed AND the user copy matches the origin hash apart from local-only
references (else user-customized -> SKIP). Additions survive updates; user-DELETED skills are not
re-added; upstream-REMOVED ones leave the manifest once no active or archived copy remains (the
entry is that copy's only built-in provenance record)."""

import hashlib
import os
from pathlib import Path
from typing import Optional
from tools.skills_sync_optional import _is_runtime_cache


def _strict_tree(directory: Path) -> list[Path]:
    """Every entry under ``directory``; raises OSError instead of skipping an unreadable directory."""
    def _raise(error: OSError) -> None:
        raise error
    return [Path(root) / name for root, dirs, files in os.walk(directory, onerror=_raise)
            for name in (*dirs, *files)]


def dir_hash(directory: Path, *, include_runtime_cache: bool = False,
              excluded: Optional[set[Path]] = None) -> str:
    """MD5 of package paths/content, excluding generated runtime state.

    The legacy option is only for proving an exact pre-filter origin match.
    Keep the original path encoding so clean existing manifests remain valid.
    An explicit excluded set requires a complete read, never a partial origin proof.
    """
    hasher = hashlib.md5(usedforsecurity=False)
    try:
        # rglob silently skips unreadable directories; an ownership proof must see every entry.
        for fpath in sorted(_strict_tree(directory) if excluded is not None else directory.rglob("*")):
            if excluded and fpath.relative_to(directory) in excluded:
                continue
            if (include_runtime_cache or not _is_runtime_cache(fpath, directory)) and fpath.is_file():
                hasher.update(str(fpath.relative_to(directory)).encode("utf-8"))
                hasher.update(fpath.read_bytes())
    except OSError:
        if excluded is not None:
            return ""  # a partial hash cannot prove ownership after excluding local additions
    return hasher.hexdigest()


if __name__ == "__main__":
    raise __import__("ferrmes_library").MissingName("the program tools.skills_sync")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
