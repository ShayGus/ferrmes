# Copied from Hermes Agent v1.0.8, file agent/skill_utils.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Lightweight skill metadata utilities shared by prompt_builder and skills_tool.
Import-light by design: no tool registry or provider resolution at import time; the config
readers import hermes_cli's config modules on first use."""

import ast
import os
import re
import sys
from pathlib import Path
from typing import Any, Optional

PLATFORM_MAP = {"macos": "darwin", "linux": "linux", "windows": "win32"}
# Where profile-distribution installs stage and set aside a dir they swap in (same parent, so the
# rename stays atomic); a backup a lock keeps there must never be discovered as a second copy.
DIST_SWAP_DIR = ".hermes-dist"
EXCLUDED_SKILL_DIRS = frozenset((
    ".git", ".github", ".hub", ".archive", ".curator_backups", ".locks", DIST_SWAP_DIR,
    ".venv", "venv", "node_modules", "site-packages", "__pycache__",
    ".tox", ".nox", ".pytest_cache", ".mypy_cache", ".ruff_cache",
))
# Progressive-disclosure support dirs inside a skill package: loaded explicitly
# via skill_view(skill, file_path=...), never scanned as standalone skills.
SKILL_SUPPORT_DIRS = frozenset(("references", "templates", "assets", "scripts"))
_yaml_load_fn = None


def yaml_load(content: str):
    """Parse YAML with the shared safe loader, imported lazily."""
    global _yaml_load_fn
    if _yaml_load_fn is None:
        from hermes_yaml import safe_load
        _yaml_load_fn = safe_load
    return _yaml_load_fn(content)


def parse_frontmatter(content: str) -> tuple[dict[str, Any], str]:
    """Parse YAML frontmatter from markdown; returns (frontmatter_dict, body).
    Malformed YAML falls back to key:value line splitting. A leading UTF-8 BOM
    (Windows editors) is stripped first or it would defeat the ``---`` fence check."""
    content = content.removeprefix("\ufeff")
    end_match = re.search(r"\n---\s*\n", content[3:]) if content.startswith("---") else None
    if not end_match:
        return {}, content
    yaml_content = content[3 : end_match.start() + 3]
    body = content[end_match.end() + 3 :]
    frontmatter: dict[str, Any] = {}
    try:
        parsed = yaml_load(yaml_content)
        if isinstance(parsed, dict):
            frontmatter = parsed
    except Exception:
        for line in yaml_content.strip().split("\n"):
            if ":" in line:
                key, value = line.split(":", 1)
                frontmatter[key.strip()] = value.strip()
    return frontmatter, body


def skill_matches_platform_list(platforms: Any) -> bool:
    """Return True when *platforms* is compatible with the current OS."""
    if not platforms:
        return True
    if not isinstance(platforms, list):
        platforms = [platforms]
    current = sys.platform
    for platform in platforms:
        normalized = str(platform).lower().strip()
        mapped = PLATFORM_MAP.get(normalized, normalized)
        if current.startswith(mapped):
            return True
    return False


def skill_matches_platform(frontmatter: dict[str, Any]) -> bool:
    """True when the skill's ``platforms:`` list (absent = all) matches this OS."""
    return skill_matches_platform_list(frontmatter.get("platforms"))


# Never disableable: `hermes-agent` is the agent's own operating manual and the
# system prompt points at it unconditionally.
ESSENTIAL_SKILLS: frozenset = frozenset({"hermes-agent"})


def parse_config_string_list(value) -> list[str]:
    """Normalize a config value that may hold a JSON-array string into a list.
    ``hermes config set`` stores lists as quoted JSON/Python-literal strings;
    treating one as a single name would silently filter nothing. A scalar
    string still means one name.

    See #13026, #86661.
    """
    if isinstance(value, str):
        if value.strip().startswith("["):
            try:
                parsed = ast.literal_eval(value.strip())
            except (ValueError, SyntaxError):
                parsed = None
            if isinstance(parsed, list):
                return [str(item) for item in parsed]
        return [value]
    return [str(item) for item in value] if isinstance(value, (list, tuple, set, frozenset)) else []


def _hermes_metadata(frontmatter: dict[str, Any]) -> dict[str, Any]:
    """``metadata.hermes`` mapping from frontmatter, or ``{}`` when malformed."""
    metadata = frontmatter.get("metadata")
    hermes = metadata.get("hermes") if isinstance(metadata, dict) else None
    return hermes if isinstance(hermes, dict) else {}


# ``session_platforms`` is the gateway-channel gate: session platforms the skill
# is FOR (hidden from the index elsewhere), unlike ``platforms:`` (host OS).
_CONDITION_KEYS = ("fallback_for_toolsets", "requires_toolsets", "fallback_for_tools", "requires_tools", "session_platforms")


def extract_skill_conditions(frontmatter: dict[str, Any]) -> dict[str, list]:
    """Extract conditional activation fields from parsed frontmatter (absent = ``[]``)."""
    hermes = _hermes_metadata(frontmatter)
    return {key: hermes.get(key, []) for key in _CONDITION_KEYS}


def _is_ancestor_or_same(candidate: str, path: str) -> bool:
    if candidate == path:
        return True
    try:
        return os.path.commonpath((candidate, path)) == candidate
    except ValueError:  # different drives on Windows
        return False


def _is_dir_redirect(path: str) -> bool:
    if os.path.islink(path):
        return True
    is_junction = getattr(os.path, "isjunction", None)
    return is_junction is not None and is_junction(path)


def iter_skill_index_files(skills_dir: Path, filename: str):
    """Walk skills_dir yielding sorted paths matching *filename*; prunes
    EXCLUDED_SKILL_DIRS, support dirs of skill roots, and symlink/junction loops."""
    matches: list[str] = []
    # Logical dir path -> real ancestor targets collected across symlink jumps along the active
    # DFS branch. Prunes self-loops, upward links, and mutual cycles without hiding sibling links.
    ancestors: dict[str, tuple[str, ...]] = {}
    for root, dirs, files in os.walk(str(skills_dir), followlinks=True):
        chain = ancestors.pop(root, ())
        has_skill_md = "SKILL.md" in files
        kept: list[str] = []
        real_root: Optional[str] = None
        for d in dirs:
            if d in EXCLUDED_SKILL_DIRS or (has_skill_md and d in SKILL_SUPPORT_DIRS):
                continue
            child = os.path.join(root, d)
            if _is_dir_redirect(child):
                if real_root is None:
                    real_root = os.path.normcase(os.path.realpath(root))
                real_child = os.path.normcase(os.path.realpath(child))
                check = chain if real_root in chain else (*chain, real_root)
                if any(_is_ancestor_or_same(real_child, anc) for anc in check):
                    continue
                ancestors[child] = (*check, real_child)
            elif chain:
                ancestors[child] = chain
            kept.append(d)
        dirs[:] = kept
        if filename in files:
            matches.append(os.path.join(root, filename))
    yield from map(Path, sorted(matches))

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
