# Copied from Hermes Agent v1.0.8, file hermes_cli/plugin_provider_requests.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Signed-in provider requests that core makes FOR plugins, without handing them the credential.

A plugin that needs the user's subscription sign-in (Codex / ChatGPT, or Nous Portal) must not read,
refresh or rewrite Hermes's auth store or ``~/.codex/auth.json``. Refresh tokens are single-use, so a
second refresher races Hermes's locked refresh and can sign the user out. Instead the plugin declares
``requires_auth: [openai-codex]`` (or ``[nous]``) in its ``plugin.yaml`` and calls
:func:`credentialed_provider_request`.
Hermes resolves the credential through its own locked-refresh path, attaches ``Authorization``
itself, sends only to that provider's origins, never follows a redirect, and hands back
status, headers and body. A plaintext ``http`` request (loopback only) ignores environment proxies, so
the bearer cannot reach a proxy in clear text; the Nous resolver's own token refresh and guest mint dial a
plaintext loopback Portal directly too (``auth_nous._nous_http_client``).
Hermes never hands the plugin its auth objects, and replaces the exact credential it attached with
``[REDACTED]`` wherever the response or a request error echoes it; encoded or derived forms of the
credential are not detected.

The caller is identified by file location: the nearest stack frame inside an installed plugin
directory. Like capabilities this is consent and visibility, not a sandbox. In-process plugin code
can still read any file the user can.
"""

from __future__ import annotations

import json as _json
from dataclasses import dataclass
from typing import Any, Mapping
from agent.proxy_bypass import is_loopback_host
from hermes_cli.urllib_security import url_origin


class ProviderNotSignedIn(RuntimeError):
    """The user has no usable sign-in for the provider in this Hermes profile."""


@dataclass(frozen=True)
class ProviderResponse:
    status: int
    headers: dict[str, str]
    body: bytes

    @property
    def text(self) -> str:
        return self.body.decode("utf-8", "replace")

    def json(self) -> Any:
        return _json.loads(self.body)


def declared_auth_providers(manifest: Mapping[str, Any]) -> list[str]:
    """``requires_auth`` from a manifest dict: the providers whose sign-in the plugin uses."""
    raw = (manifest or {}).get("requires_auth")
    return [str(p).strip() for p in raw if str(p).strip()] if isinstance(raw, list) else []


def requires_auth_notice(manifest: Mapping[str, Any]) -> str:
    """One line for install/show surfaces; empty when the plugin declares no sign-in use."""
    from hermes_cli.plugin_oauth import oauth_notice

    providers = declared_auth_providers(manifest)
    sign_in = (f"Uses your sign-in for: {', '.join(providers)} (Hermes sends the requests; "
               "the plugin is not handed the token)") if providers else ""
    return "; ".join(part for part in (sign_in, oauth_notice(manifest)) if part)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
