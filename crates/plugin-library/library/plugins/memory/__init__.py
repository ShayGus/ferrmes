# Copied from Hermes Agent v1.0.8, file plugins/memory/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Memory provider plugin discovery: bundled ``plugins/memory/<name>/``, user
``$HERMES_HOME/plugins/<name>/``, project ``./.hermes/plugins/<name>/`` (opt-in via
HERMES_ENABLE_PROJECT_PLUGINS), then ``hermes_agent.memory_providers`` entry points.
Precedence is deliberately the REVERSE of PluginManager's later-source-wins:
bundled wins, then user, project, entry point — a provider is activated by name
(``memory.provider``, one at a time), so a directory dropped into the working tree
must never shadow a shipped provider. Changing this order is a breaking change.
"""

from __future__ import annotations

import ast
import logging
from pathlib import Path
from typing import Optional
from plugins import plugin_loader as _loader

logger = logging.getLogger(__name__)
_get_user_plugins_dir = _loader.user_plugins_dir


def _get_project_plugins_dir() -> Optional[Path]:
    """``./.hermes/plugins/`` or None. Gated on HERMES_ENABLE_PROJECT_PLUGINS like the
    PluginManager scan: a repo you merely ``cd`` into must not offer a memory backend."""
    try:
        from hermes_cli.plugins import _env_enabled

        if not _env_enabled("HERMES_ENABLE_PROJECT_PLUGINS"):
            return None
        d = Path.cwd() / ".hermes" / "plugins"
        return d if d.is_dir() else None
    except Exception:
        return None


def _is_memory_provider_dir(path: Path) -> bool:
    """Cheap text heuristic (no import): ``__init__.py`` mentions the memory provider contract.
    A miss in the first 8 KB falls back to parsing, so a long module docstring cannot hide a provider."""
    init_file = path / "__init__.py"
    try:
        if not init_file.exists():
            return False
        source = init_file.read_text(errors="replace", encoding="utf-8-sig")[:8192]
        return "register_memory_provider" in source or "MemoryProvider" in source or _defines_memory_provider(path)
    except OSError as exc:  # one mode-000 / ACL-denied child must not abort discovery
        logger.warning("Skipping unreadable plugin directory %s: %s", path, exc)
        return False


def _defines_memory_provider(path: Path) -> bool:
    """Parse (never import) the package's top-level modules for what ``_load_provider_from_dir`` can load:
    a ``register_memory_provider(...)`` call or a ``MemoryProvider`` subclass. Unlike the discovery
    heuristic, a docstring or comment naming the contract does not count."""
    for module in sorted(path.glob("*.py")):
        try:
            tree = ast.parse(module.read_text(errors="replace", encoding="utf-8-sig"))
        except (OSError, SyntaxError, ValueError):
            continue
        bases = {"MemoryProvider"} | {a.asname for n in ast.walk(tree) if isinstance(n, ast.ImportFrom)
                                      for a in n.names if a.name == "MemoryProvider" and a.asname}
        for node in ast.walk(tree):
            if isinstance(node, ast.Call) and "register_memory_provider" in (
                    getattr(node.func, "attr", None), getattr(node.func, "id", None)):
                return True
            if isinstance(node, ast.ClassDef) and any(
                    (getattr(b, "attr", None) or getattr(b, "id", None)) in bases for b in node.bases):
                return True
    return False


def _external_source_dirs() -> list[Path]:
    """User then project plugin roots that exist (precedence order)."""
    return [d for d in (_get_user_plugins_dir(), _get_project_plugins_dir()) if d]

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
