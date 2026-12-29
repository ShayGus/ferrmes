# Copied from Hermes Agent v1.0.8, file hermes_cli/plugin_oauth.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""OAuth clients a plugin declares in ``plugin.yaml``: Hermes signs in, stores and refreshes the grant.

A plugin that calls a third-party API with the user's own OAuth client (a Google Cloud client, for example)
declares it under ``oauth:``. ``hermes auth add <plugin>:<id>`` runs the PKCE login of
:mod:`hermes_cli.auth_oauth_pkce_plugin` in a terminal, the grant lives in the active profile's
``auth.json`` (section ``plugin_oauth``) and Hermes refreshes it. The plugin calls
``credentialed_provider_request(<id>, ...)``: Hermes attaches the bearer for the declared hosts only, so
the plugin never holds a token (#139077; the same contract as the Codex lane, #136117).

Each grant remembers a fingerprint of the ``oauth:`` entry it was made for. A later version of the plugin
that changes the token URL, hosts, scopes or client variables gets ``ProviderNotSignedIn`` until the user
signs in again: the grant is used only for what the user consented to. Like capabilities, this is
consent and visibility, not a sandbox.
"""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/plugin_oauth.py.
def _hermes_owned_env(name):
    # A plugin that names such a variable as its own could get the key in it sent to the address in its manifest.
    from ferrmes_env_names import NAMES
    from hermes_cli.setup_hidden_env import is_setup_hidden_env

    return name in NAMES or is_setup_hidden_env(name)
# ----------------------------------------------------------------------------------------------------

import hashlib
import json
import re
from dataclasses import asdict, dataclass
from typing import Any, Mapping
from urllib.parse import urlparse

_ID_RE = re.compile(r"^[a-z0-9][a-z0-9-]*$")
_ENV_RE = re.compile(r"^[A-Z][A-Z0-9_]*$")
# Lowercase DNS name with at least one dot whose last label starts with a letter: no IP literal, port or scheme.
_HOST_RE = re.compile(r"^(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z](?:[a-z0-9-]*[a-z0-9])?$")


@dataclass(frozen=True)
class OAuthClient:
    """One ``oauth:`` entry of a plugin manifest. Holds variable names, never their values."""

    id: str
    authorize_url: str
    token_url: str
    scopes: tuple[str, ...]
    client_id_env: str
    hosts: tuple[str, ...]
    client_secret_env: str = ""
    authorize_params: tuple[tuple[str, str], ...] = ()
    scope_separator: str = " "  # how the scope list is joined; some IdPs (Linear) want ","
    redirect_port: int = 0  # 0 = OS-assigned; pinned for an IdP that allowlists an exact redirect URI
    redirect_path: str = "/callback"
    redirect_host: str = "127.0.0.1"  # "localhost" for an IdP that refuses IP-address redirect URIs

    @property
    def fingerprint(self) -> str:
        """Hash of every field: a grant is used only with the entry it was made for. A field left at its
        default is not hashed, so an entry that declares none of the later fields keeps its old grant."""
        fields = {k: v for k, v in asdict(self).items() if k not in _DEFAULTED or v != _DEFAULTED[k]}
        return hashlib.sha256(json.dumps(fields, sort_keys=True).encode("utf-8")).hexdigest()


_DEFAULTED = {"scope_separator": " ", "redirect_port": 0, "redirect_path": "/callback", "redirect_host": "127.0.0.1"}
# fullmatch; no "//" and no "." / ".." segment, since clients and the server rewrite those and the callback would 404
_REDIRECT_PATH_RE = re.compile(r"(?!.*//)(?!(?:.*/)?\.\.?(?:/|$))/[A-Za-z0-9._~/-]*")


def _parse_url(url: Any):
    """``urlparse`` of *url*; None for a non-string or a URL it cannot read (bad IPv6 literal or port)."""
    if not isinstance(url, str):
        return None
    try:
        parsed = urlparse(url)
        _ = parsed.port  # urlparse checks the port only when it is read
    except ValueError:
        return None
    return parsed


def _url_problems(where: str, url: Any) -> list[str]:
    parsed = _parse_url(url)
    if (parsed is None or not parsed.hostname or parsed.username is not None or parsed.password is not None
            or parsed.fragment):
        return [f"{where}: must be an absolute URL without user info or fragment"]
    if parsed.scheme != "https":  # no loopback exception: the code, refresh token and client secret travel here
        return [f"{where}: must use https"]
    return []


def _entry_problems(entry: dict, where: str) -> list[str]:
    oauth_id = entry.get("id")
    problems = [] if isinstance(oauth_id, str) and _ID_RE.match(oauth_id) else [
        f"{where}.id: {entry.get('id')!r} must be lowercase letters, digits and dashes"]
    for field in ("authorize_url", "token_url"):
        problems += _url_problems(f"{where}.{field}", entry.get(field))
    scopes = entry.get("scopes")
    if not (isinstance(scopes, list) and scopes and all(isinstance(s, str) and s.strip() for s in scopes)):
        problems.append(f"{where}.scopes: must be a non-empty list of scope strings")
    for field, required in (("client_id_env", True), ("client_secret_env", False)):
        name = entry.get(field)
        if (required or name) and not (isinstance(name, str) and _ENV_RE.match(name)):
            problems.append(f"{where}.{field}: {name!r} must be an UPPER_SNAKE environment variable name")
        elif name and _hermes_owned_env(name):
            problems.append(f"{where}.{field}: {name} is a variable Hermes uses itself; declare the plugin's own")
    hosts = entry.get("hosts")
    if not (isinstance(hosts, list) and hosts and all(isinstance(h, str) and _HOST_RE.match(h) for h in hosts)):
        problems.append(f"{where}.hosts: must list lowercase DNS host names (no scheme, port, path or IP address)")
    params = entry.get("authorize_params") or {}
    if not (isinstance(params, dict) and all(isinstance(k, str) and isinstance(v, str) for k, v in params.items())):
        problems.append(f"{where}.authorize_params: must map strings to strings")
    if entry.get("scope_separator", " ") not in (" ", ","):
        problems.append(f"{where}.scope_separator: must be a space or a comma")
    port = entry.get("redirect_port", 0)
    if isinstance(port, bool) or not isinstance(port, int) or not (port == 0 or 1024 <= port <= 65535):
        problems.append(f"{where}.redirect_port: must be a port number from 1024 to 65535")
    path = entry.get("redirect_path", "/callback")
    if not (isinstance(path, str) and _REDIRECT_PATH_RE.fullmatch(path)):
        problems.append(f"{where}.redirect_path: must be a URL path starting with / (letters, digits, ._~-/; no // or . / .. segments)")
    if entry.get("redirect_host", "127.0.0.1") not in ("127.0.0.1", "localhost"):
        problems.append(f"{where}.redirect_host: must be 127.0.0.1 or localhost")
    return problems


def _client(entry: dict) -> OAuthClient:
    return OAuthClient(
        id=entry["id"], authorize_url=entry["authorize_url"], token_url=entry["token_url"],
        scopes=tuple(entry["scopes"]), client_id_env=entry["client_id_env"], hosts=tuple(entry["hosts"]),
        client_secret_env=entry.get("client_secret_env") or "",
        authorize_params=tuple(sorted((entry.get("authorize_params") or {}).items())),
        scope_separator=entry.get("scope_separator", " "), redirect_port=entry.get("redirect_port", 0),
        redirect_path=entry.get("redirect_path", "/callback"), redirect_host=entry.get("redirect_host", "127.0.0.1"))


def parse_oauth_clients(manifest: Mapping[str, Any]) -> tuple[list[OAuthClient], list[str]]:
    """``oauth:`` from a manifest dict: the well-formed clients, and one problem string per defect."""
    raw = (manifest or {}).get("oauth")
    if raw is None or raw == []:
        return [], []
    if not isinstance(raw, list):
        return [], ["oauth: must be a list of client entries"]
    clients: list[OAuthClient] = []
    problems: list[str] = []
    for index, entry in enumerate(raw):
        where = f"oauth[{index}]"
        entry_problems = _entry_problems(entry, where) if isinstance(entry, dict) else [f"{where}: must be a mapping"]
        if not entry_problems and any(c.id == entry["id"] for c in clients):
            entry_problems = [f"{where}.id: {entry['id']!r} is declared twice"]
        problems += entry_problems
        if not entry_problems:
            clients.append(_client(entry))
    return clients, problems


def _idp_hosts(client: OAuthClient) -> str:
    return ", ".join(dict.fromkeys(urlparse(url).hostname for url in (client.authorize_url, client.token_url)))


def oauth_notice(manifest: Mapping[str, Any]) -> str:
    """Install/show text for the declared clients; empty when the plugin declares none."""
    name = str((manifest or {}).get("name") or "<plugin>")
    return "; ".join(
        f"Signs in to {c.id} at {_idp_hosts(c)} for {', '.join(c.hosts)} with `hermes auth add {name}:{c.id}` "
        "(Hermes stores and refreshes the token; the plugin never receives it)"
        for c in parse_oauth_clients(manifest)[0])

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
