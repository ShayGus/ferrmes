# Copied from Hermes Agent v1.0.8, file providers/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Provider module registry.

Provider profiles can live in three places:

1. Bundled plugins: ``plugins/model-providers/<name>/`` (shipped with hermes-agent)
2. User plugins: ``$HERMES_HOME/plugins/model-providers/<name>/``
3. Pip-installed plugins: distributions exposing a ``hermes_agent.plugins``
   entry point (``module:func`` callable or a self-registering ``module``)

Each plugin directory contains:
  - ``__init__.py`` — calls ``register_provider(profile)`` at import
  - ``plugin.yaml`` — manifest (name, kind: model-provider, version, description)

Discovery is lazy: the first call to ``get_provider_profile()`` or
``list_providers()`` imports the bundled and pip-installed plugins once per
process; the ``$HERMES_HOME`` plugins of the profile home bound at lookup time
load into that home's own layer, so one process serving several profiles
(multiplex gateway, Desktop ``serve``) resolves each profile's installs. User
plugins override bundled plugins on name collision, so third parties can
monkey-patch or replace any built-in profile without editing the repo.

For backward compatibility, ``providers/*.py`` files (other than ``base.py``
and ``__init__.py``) are still discovered via ``pkgutil.iter_modules``.
This lets out-of-tree users drop a single-file profile into an editable
install without the plugin dir structure. New profiles should prefer the
plugin layout.

Usage::

    from providers import get_provider_profile
    profile = get_provider_profile("nvidia")   # ProviderProfile or None
    profile = get_provider_profile("kimi")     # checks name + aliases
"""

from __future__ import annotations

import logging
from pathlib import Path
from hermes_cli.plugins import get_bundled_plugins_dir
from providers.model import ApiEndpoint, ExternalProcess

logger = logging.getLogger(__name__)


def _manifest_field(plugin_dir: Path, key: str) -> str | None:
    """Top-level ``key`` of ``plugin_dir``'s manifest, or None. Parsed with ruamel.yaml when available,
    falling back to a line scan so provider discovery never hard-depends on it."""
    for filename in ("plugin.yaml", "plugin.yml"):
        manifest = plugin_dir / filename
        if not manifest.is_file():
            continue
        try:
            text = manifest.read_text(encoding="utf-8", errors="replace")
        except OSError:
            return None
        from hermes_yaml import YAMLError
        from utils import fast_safe_load
        try:
            data = fast_safe_load(text)
        except YAMLError:
            data = None  # malformed third-party manifest: the line scan below recovers the field
        if isinstance(data, dict):
            value = data.get(key)
            return None if value is None else str(value).strip()
        for line in text.splitlines():
            stripped = line.strip()
            if stripped.startswith("#") or ":" not in stripped:
                continue
            name, _, value = stripped.partition(":")
            if name.strip() == key:
                return value.strip().strip("\"'")
        return None
    return None


def _declares_model_provider_kind(plugin_dir: Path) -> bool:
    """Whether the manifest declares ``kind: model-provider``: only that kind is imported from the flat
    install directory; every other plugin there belongs to ``PluginManager``."""
    return _manifest_field(plugin_dir, "kind") == "model-provider"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
