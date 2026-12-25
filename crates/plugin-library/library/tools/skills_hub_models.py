# Copied from Hermes Agent v1.0.8, file tools/skills_hub_models.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Skills Hub data models, path validators, and SKILL.md helpers. Leaf module (no imports from
tools.skills_hub) so every source adapter module can import it at top level without cycles."""

from dataclasses import dataclass, field
from pathlib import PurePosixPath
from typing import Any
from agent.skill_utils import EXCLUDED_SKILL_DIRS


@dataclass
class SkillBundle:
    """A downloaded skill ready for quarantine/scanning/installation."""
    name: str
    files: dict[str, str | bytes]   # relative_path -> file content
    source: str
    identifier: str
    trust_level: str
    metadata: dict[str, Any] = field(default_factory=dict)


# --- Bundle path validation -------------------------------------------------
def _normalize_bundle_path(path_value: str, *, field_name: str, allow_nested: bool) -> str:
    """Normalize and validate bundle-controlled paths before touching disk."""
    if not isinstance(path_value, str):
        raise ValueError(f"Unsafe {field_name}: expected a string")
    raw = path_value.strip()
    if not raw:
        raise ValueError(f"Unsafe {field_name}: empty path")
    normalized = raw.replace("\\", "/")
    path = PurePosixPath(normalized)
    parts = [part for part in path.parts if part not in {"", "."}]
    # A colon in any component is rejected: on Windows it marks a drive (``C:foo``) or an NTFS Alternate Data
    # Stream (``file.py:payload`` writes scanner-invisible bytes); ``/`` is the only legal separator once normalized.
    if (normalized.startswith("/") or path.is_absolute() or not parts or any(part == ".." for part in parts)
            or any(":" in part for part in parts) or (not allow_nested and len(parts) != 1)):
        raise ValueError(f"Unsafe {field_name}: {path_value}")
    return "/".join(parts)


def _validate_skill_name(name: str) -> str:
    normalized = _normalize_bundle_path(name, field_name="skill name", allow_nested=False)
    # Keep discovery exclusions reserved even on filesystems that fold case or trim trailing dots.
    if normalized.rstrip(" .").casefold() in EXCLUDED_SKILL_DIRS:
        raise ValueError(f"Reserved skill name: {name}")
    return normalized


def _validate_bundle_rel_path(rel_path: str) -> str:
    return _normalize_bundle_path(rel_path, field_name="bundle file path", allow_nested=True)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
