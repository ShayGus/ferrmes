# Copied from Hermes Agent v1.0.8, file agent/file_safety.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Shared file safety rules used by both tools and ACP shims.

Every guard here is defense-in-depth, NOT a security boundary: the terminal
tool runs as the same OS user and can read/write anything. The value is a
clear denial for models that respect tool errors plus a visible audit trail.
"""

from __future__ import annotations

import os
from contextlib import suppress
from pathlib import Path
from typing import Optional
from hermes_cli.home_data_layout import HOME_ENV_FILES, PROXY_TOKEN_FILE, SECRET_CACHE_STORES
from hermes_platform.host.facts import os_family

# The google-workspace skill's OAuth stores at the HERMES_HOME root: the live refresh token,
# the OAuth client secret and the in-flight PKCE exchange state. Only the skill's own scripts touch
# them (direct file I/O, never through these guards); terminal_backends.credential_files still mounts the two
# the skill declares in required_credential_files.
GOOGLE_WORKSPACE_CREDENTIAL_FILES = ("google_token.json", "google_client_secret.json", "google_oauth_pending.json")


def _constants_path(getter_name: str) -> Path:
    """Call ``hermes_constants.<getter_name>()`` (local import avoids cycles); ``~/.hermes`` on any failure."""
    try:
        import hermes_constants

        return getattr(hermes_constants, getter_name)()
    except Exception:
        return Path(os.path.expanduser("~/.hermes"))


def _hermes_home_path() -> Path:
    """Active HERMES_HOME (profile-aware). Tests monkeypatch this name."""
    return _constants_path("get_hermes_home")


def _hermes_root_path() -> Path:
    """Hermes root dir (parent of any profile, never per-profile)."""
    return _constants_path("get_default_hermes_root")


def _hermes_dirs() -> list[Path]:
    """Resolved active HERMES_HOME and global root, deduplicated.

    Both are checked so credential stores at <root>/... stay guarded when
    running under a profile (HERMES_HOME = <root>/profiles/<name>).
    """
    return list(dict.fromkeys(_resolve_each((_hermes_home_path(), _hermes_root_path()))))


def _profile_homes() -> list[Path]:
    """Resolved ``<root>/profiles/<name>`` homes, active or not."""
    with suppress(OSError):
        return _resolve_each(p for p in (_hermes_root_path() / "profiles").iterdir() if p.is_dir())
    return []


def _credential_store_dirs() -> list[Path]:
    """``_hermes_dirs()`` plus every named profile home. A sibling profile's auth.json,
    .env or mcp-tokens/ is as much a credential store as the active one's, but the agent
    has no business reading or rewriting it from this profile (#37617, #46411)."""
    return list(dict.fromkeys([*_hermes_dirs(), *_profile_homes()]))


def _resolve_each(paths) -> list[Path]:
    """``p.resolve()`` for each path, skipping ones that fail to resolve."""
    out: list[Path] = []
    for p in paths:
        with suppress(Exception):
            out.append(p.resolve())
    return out


def deny_key(path: str | Path) -> str:
    """``path`` as text for credential-DENY comparisons: casefolded on macOS and Windows, whose
    default filesystems open ``~/.ssh`` for ``~/.SSH`` while realpath/resolve keep the typed case;
    exact on Linux, where the two are different files. Never for allowlist containment (safe roots,
    cache roots): folding there would widen what is allowed."""
    text = os.fspath(path)
    return text.casefold() if os_family() in ("darwin", "win32") else text


def deny_path_under(resolved: str | Path, base: str | Path) -> bool:
    """``_is_under`` for deny lists: ``resolved`` equals ``base`` or lies below it, compared by ``deny_key``."""
    target, root = deny_key(resolved), deny_key(base)
    return target == root or target.startswith(root.rstrip(os.sep) + os.sep)


def is_nt_namespace_path(path: str) -> bool:
    """Return True if ``path`` is a Windows NT-/device-namespace path.

    Checks the raw string only — never resolves the path (resolving is the
    credential-leak trigger this guard exists to prevent).
    """
    s = str(path).replace("/", "\\")
    if s.startswith("\\??\\"):
        return True
    if s.startswith("\\\\.\\"):
        return True
    if s.startswith("\\\\?\\"):
        rest = s[4:]
        upper = rest.upper()
        if upper.startswith("UNC\\") or upper.startswith("GLOBALROOT\\"):
            return True
    return False


def get_nt_namespace_error(path: str, *, verb: str = "Access") -> Optional[str]:
    """Return an error message when ``path`` uses the NT/device namespace."""
    if not is_nt_namespace_path(path):
        return None
    return (
        f"{verb} denied: '{path}' uses a Windows NT/device namespace prefix "
        "(\\??\\, \\\\.\\, \\\\?\\UNC\\, or GLOBALROOT). These paths bypass "
        "normal path normalization and can trigger outbound SMB "
        "authentication (NTLM credential leak) merely by being resolved. "
        "Use a normal absolute path instead."
    )


def build_write_denied_paths(home: str) -> set[str]:
    """Return exact sensitive paths that must never be written."""
    # ``~/.ssh/config`` is deliberately NOT hard-denied: no key bytes, and editing
    # it is routine. It can carry ProxyCommand / Match exec, so it goes through the
    # approval gate instead (_approval_paths_by_key).
    home_files = (
        (".ssh", "authorized_keys"), (".ssh", "id_rsa"), (".ssh", "id_ed25519"),
        *((name,) for name in HOME_CREDENTIAL_FILES),
    )
    # Secret material under HERMES_HOME, on the active profile, every sibling profile
    # and the global root: overwriting the root .env leaks credentials across every profile that
    # inherits it, and the root Anthropic PKCE store is still read by default /
    # non-profile sessions when a profile is active. google_oauth.json is an OAuth
    # token store; SECRET_CACHE_STORES hold secret values and the Photon sidecar token.
    #
    # auth.json, auth.lock, config.yaml and webhook_subscriptions.json are
    # deliberately NOT here: #45947 freed those control files on purpose
    # ("true containment belongs in Docker/remote backends and OS permissions,
    # not an expanding hardcoded denylist"). They stay read-denied, not write-denied.
    hermes_files = (
        *HOME_ENV_FILES, ".anthropic_oauth.json",
        os.path.join("auth", "google_oauth.json"), *GOOGLE_WORKSPACE_CREDENTIAL_FILES,
        *SECRET_CACHE_STORES, PROXY_TOKEN_FILE,
    )
    paths = [
        *(os.path.join(home, *f) for f in home_files),
        *(str(base / f) for base in _credential_store_dirs() for f in hermes_files),
        "/etc/sudoers", "/etc/passwd", "/etc/shadow",
    ]
    return {os.path.realpath(p) for p in paths}


# Home-root single-file credential stores. Also hidden by the dashboard Files API (hermes_cli.web_routers.files);
# agent/redact.py treats a read of one as secret-bearing output. ``_netrc`` is the name curl and git use on Windows.
HOME_CREDENTIAL_FILES = (".netrc", "_netrc", ".pgpass", ".npmrc", ".pypirc", ".git-credentials")
# Home-relative credential directories (POSIX paths). Also dropped from profile exports (hermes_cli.profiles)
# and hidden by the dashboard Files API.
HOME_CREDENTIAL_DIRS = (".ssh", ".aws", ".gnupg", ".kube", ".docker", ".azure", ".codex", ".config/gh", ".config/gcloud")


def build_write_denied_prefixes(home: str) -> list[str]:
    """Return sensitive directory prefixes that must never be written."""
    paths = [
        *(os.path.join(home, *d.split("/")) for d in HOME_CREDENTIAL_DIRS),
        "/etc/sudoers.d", "/etc/systemd",
    ]
    return [os.path.realpath(p) + os.sep for p in paths]


# Login shell startup files: approval-gated for the file tools and, via
# approval.detection.patterns._SHELL_RC_FILES, for terminal writes. One inventory so the two
# gates cannot drift apart (#85321).
SHELL_RC_FILES: tuple[str, ...] = (".bashrc", ".zshrc", ".profile", ".bash_profile", ".zprofile")
# Secret-bearing project-local env file basenames, blocked anywhere on disk.
_BLOCKED_PROJECT_ENV_BASENAMES: set[str] = {
    ".env", ".env.local", ".env.development", ".env.production", ".env.test", ".env.staging", ".envrc",
}


def is_project_env_basename(name: str) -> bool:
    """True if ``name`` is a secret-bearing project env filename.

    Shared by the read guard (:func:`get_read_block_error`, which blocks reading
    these anywhere on disk) and the media-delivery denylist
    (``gateway/platforms/base.validate_media_delivery_path``) so the delivery /
    exfil side can't drift from the read side. Case-insensitive basename match, by full Unicode case folding:
    ``.lower()`` keeps ``ſ``, which APFS folds to ``s``, so ``.env.ſtaging`` opens ``.env.staging``.
    """
    return name.casefold() in _BLOCKED_PROJECT_ENV_BASENAMES

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
