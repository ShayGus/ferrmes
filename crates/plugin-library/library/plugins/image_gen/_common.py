# Copied from Hermes Agent v1.0.8, file plugins/image_gen/_common.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Shared helpers for the bundled ``image_gen`` provider plugins. Providers are loaded by path
(``hermes_plugins.image_gen__<name>``) and resolve this via the repo root on ``sys.path``;
not a plugin itself (the scanner only looks at directories)."""

from __future__ import annotations

from typing import Any, Callable, Iterable, Optional
from agent.image_gen_provider import error_response, normalize_reference_images

ErrorFn = Callable[..., dict[str, Any]]


def collect_source_images(
    image_url: Optional[str], reference_image_urls: Optional[list[str]], limit: Optional[int] = None
) -> list[str]:
    """Primary ``image_url`` first, then normalized references, clamped to ``limit``."""
    sources: list[str] = []
    if isinstance(image_url, str) and image_url.strip():
        sources.append(image_url.strip())
    sources.extend(normalize_reference_images(reference_image_urls) or [])
    return sources[:limit] if limit is not None else sources


def catalog_rows(
    models: dict[str, dict[str, Any]],
    fields: Iterable[str] = ("display", "speed", "strengths", "price"), *,
    price: Optional[str] = None,
) -> list[dict[str, Any]]:
    """Picker rows: ``id`` + ``fields`` (missing ``display`` → id, else ``""``); ``price`` overrides."""
    rows = []
    for model_id, meta in models.items():
        row: dict[str, Any] = {"id": model_id}
        for field in fields:
            row[field] = meta.get(field, model_id if field == "display" else "")
        if price is not None:
            row["price"] = price
        rows.append(row)
    return rows


def api_key_setup_schema(
    name: str, badge: str, tag: str, *, key: str, prompt: str, url: str, aliases: Iterable[str] = ()
) -> dict[str, Any]:
    """``get_setup_schema()`` dict for a provider authenticated by one env var.

    ``aliases`` are the other env names runtime accepts for the same credential (Meta reads
    ``MODEL_API_KEY`` / ``META_API_KEY`` / ``META_MODEL_API_KEY``); readiness checks them all."""
    entry: dict[str, Any] = {"key": key, "prompt": prompt, "url": url}
    if aliases:
        entry["aliases"] = list(aliases)
    return {"name": name, "badge": badge, "tag": tag, "env_vars": [entry]}


def error_factory(provider: str, aspect: str, *, model: str = "", prompt: str = "") -> ErrorFn:
    """Return ``fail(error, error_type, **override)`` pre-bound to this call's context."""

    def fail(error: str, error_type: str, **override: Any) -> dict[str, Any]:
        kwargs = dict(provider=provider, model=model, prompt=prompt, aspect_ratio=aspect)
        kwargs.update(override)
        return error_response(error=error, error_type=error_type, **kwargs)

    return fail

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
