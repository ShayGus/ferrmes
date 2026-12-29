# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""The plugins that the catalog of Hermes took back. `loader.py` calls it.

`ferrmes_library` has to be imported before.
"""

import json
import os
import re
from pathlib import Path
from typing import NamedTuple
from urllib.parse import urlsplit

from hermes_cli.plugins_cmd import PluginOperationError, _read_install_metadata
from hermes_cli.plugins_manifest import PluginManifest
from hermes_constants import get_hermes_home


class RemovedEntry(NamedTuple):
    name: str
    repo: str
    reason: str
    date: str = ""


# plugin-catalog/removed.yaml of Hermes v1.0.8.
REMOVED = [
    RemovedEntry("or-picker", "", "Folded into openrouter-picker. Installing the provider alone left the picker broken. "
                                  "Install openrouter-picker.", "2026-09-28"),
    RemovedEntry("flowcanvas", "", "Renamed to arachne-flow (the plugin id changed in 1.1.0). Install arachne-flow; flows "
                                   "stay in plugin-data/flowcanvas/ and can be copied to plugin-data/arachne-flow/.", "2026-11-19"),
]
_SCP_URL_RE = re.compile(r"^(?:[^@/\s]+@)?([^:/\s]+):(?!//)(.+)$")  # git@host:owner/repo


def removal_error(manifest: PluginManifest) -> str | None:
    """Why the catalog refuses an installed plugin. Hermes: gate_manifest in hermes_cli/plugins_discovery.py."""
    removed = _installed_plugin_removal(manifest.name, Path(manifest.path))
    if removed is None:
        return None
    return f"removed from the Hermes plugin catalog: {removed.reason or 'no reason recorded'}"


def _installed_plugin_removal(name: str, plugin_dir: Path) -> RemovedEntry | None:
    """Hermes: hermes_cli/plugins_cmd_catalog.py."""
    record = _install_record(plugin_dir) or {}
    if record.get("allow_removed") is True:
        return None
    block = record.get("catalog") if isinstance(record.get("catalog"), dict) else {}
    source = str(record.get("source") or "").split("#", 1)[0]
    entries = REMOVED + _live_removed_entries()
    for candidate in (name, source, block.get("name"), block.get("repo"), plugin_dir.name):
        removed = _match_removed(str(candidate), entries) if candidate else None
        if removed is not None:
            return removed
    return None


def _install_record(plugin_dir: Path) -> dict | None:
    """What the installation noted about a plugin of this home. Hermes: hermes_cli/plugins_cmd_catalog.py."""
    plugins_dir = get_hermes_home() / "plugins"
    # A profile can be a link: then the plugin has the path without the link.
    if plugin_dir.parent != plugins_dir and os.path.realpath(plugin_dir.parent) != os.path.realpath(plugins_dir):
        return None
    try:
        record = _read_install_metadata().get(plugin_dir.name)
    except PluginOperationError:
        return None
    return record if isinstance(record, dict) else None


def _live_removed_entries() -> list[RemovedEntry]:
    """The list in the copy of the catalog that Hermes fetched last. Its age does not count.

    Hermes: _stale_live_cache and _removed_from_list in hermes_cli/plugin_catalog.py.
    """
    try:
        data = json.loads((get_hermes_home() / "cache" / "plugin-catalog.json").read_text(encoding="utf-8-sig"))
    except Exception:
        return []
    rows = data.get("removed") if isinstance(data, dict) else None
    return [RemovedEntry(str(row["name"]), str(row.get("repo") or ""), str(row.get("reason") or ""),
                         str(row.get("date") or ""))
            for row in (rows if isinstance(rows, list) else ()) if isinstance(row, dict) and row.get("name")]


def _match_removed(candidate: str, entries: list[RemovedEntry]) -> RemovedEntry | None:
    """Hermes: hermes_cli/plugin_catalog.py."""
    text = candidate.strip()
    repo = _normalize_repo(text)
    return next((entry for entry in entries
                 if text == entry.name or entry.repo and repo == _normalize_repo(entry.repo)), None)


def _normalize_repo(url: str) -> str:
    """Canonical ``host/path`` for a repo URL: scheme, user, ``www.``, ``.git`` and trailing slashes are
    spelling, not identity. Hermes: hermes_cli/plugin_catalog.py."""
    text = url.strip()
    scp = _SCP_URL_RE.match(text)
    if scp:
        host, path = scp.group(1), scp.group(2)
    else:
        try:
            parts = urlsplit(text) if "://" in text else None
        except ValueError:  # a malformed URL (``https://[bad``) is compared as plain text
            parts = None
        host, path = (parts.hostname or "", parts.path) if parts else ("", text)
    host = host.lower().removeprefix("www.")
    path = path.strip("/").removesuffix(".git").rstrip("/").lower()
    return f"{host}/{path}" if host else path
