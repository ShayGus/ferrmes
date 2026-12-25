# Copied from Hermes Agent v1.0.8, file tools/toolsets.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Named groups of tools, and which of them a session and a platform get.

**Toolsets.** The static ``TOOLSETS`` plus the toolsets plugins and MCP servers register: get, resolve,
validate.

**Selection.** ``_select_tool_names``: the tool names a session's enabled and disabled toolset lists come
to, before availability checks.

**Platform resolver.** ``_get_platform_tools``: the toolsets a platform gets from config.yaml (a saved
list, the platform's composite, plugin toolsets, MCP servers, ``agent.disabled_toolsets``).
"""

from hermes_cli.platforms import PLATFORMS as _PLATFORMS_REGISTRY

# Platform display config derived from the canonical registry (dict-of-dicts for ``PLATFORMS[key]["label"]``).
PLATFORMS = {k: {"label": info.label, "default_toolset": info.default_toolset} for k, info in _PLATFORMS_REGISTRY.items()}


def _platform_default_toolset(platform: str) -> str:
    """Composite toolset a platform falls back to (plugin platforms derive ``hermes-<platform>``)."""
    return PLATFORMS[platform]["default_toolset"] if platform in PLATFORMS else f"hermes-{platform}"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
