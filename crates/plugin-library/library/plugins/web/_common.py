# Copied from Hermes Agent v1.0.8, file plugins/web/_common.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Shared plumbing for the bundled web-search provider plugins.

Every helper resolves patched-in-tests collaborators (``get_provider_env``,
``tools.context``, ``plugins.web.keyless_mcp``, ``tools.web_tools`` client
slots) lazily at call time so monkeypatching the source module keeps working.
"""

from __future__ import annotations

from typing import Any, Optional

SEARCH_LIMIT_CAP = 20  # every vendor here caps max_results at 20 server-side


# --- Result shapes (key order is part of the contract — it reaches the model as JSON) ---
def search_ok(web_results: list[dict[str, Any]]) -> dict[str, Any]:
    return {"success": True, "data": {"web": web_results}}


def search_fail(error: str) -> dict[str, Any]:
    return {"success": False, "error": error}


def title_hit(title: str, url: str, description: str, position: int) -> dict[str, Any]:
    """Title-first row — the historical wire shape of brave/searxng/ddgs/tavily/xai."""
    return {"title": title, "url": url, "description": description, "position": position}


def document(url: str, title: str, content: str, *, source_url: Optional[str] = None) -> dict[str, Any]:
    """Successful extract entry; ``raw_content`` mirrors ``content`` for the legacy pipeline."""
    return {
        "url": url, "title": title, "content": content, "raw_content": content,
        "metadata": {"sourceURL": url if source_url is None else source_url, "title": title},
    }


def page_error(url: str, error: str) -> dict[str, Any]:
    return {"url": url, "title": "", "content": "", "error": error}


def setup_schema(name: str, badge: str, tag: str, key_env: str = "", prompt: str = "", url: str = "",
                 *, optional: bool = False, **extra: Any) -> dict[str, Any]:
    """``hermes tools`` panel entry. ``optional`` marks a key the provider runs without
    (keyless cloud / self-hosted tiers), so readiness does not report it as missing."""
    key: dict[str, Any] = {"key": key_env, "prompt": prompt, "url": url}
    if optional:
        key["optional"] = True
    return {"name": name, "badge": badge, "tag": tag, "env_vars": [key] if key_env else [], **extra}

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
