# Copied from Hermes Agent v1.0.8, file hermes_cli/env_loader.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Helpers for loading Hermes .env files consistently across entrypoints."""

from __future__ import annotations

import os
import sys
from pathlib import Path
from hermes_cli.dotenv_parser import (
    parse_dotenv_file as _parse_dotenv_file,
    resolve_dotenv_assignments as _resolve_dotenv_assignments,
)
from hermes_cli.profile_env import load_env_file

# The ONLY env vars sanitized on load: credentials must be pure ASCII (they become HTTP header values);
# arbitrary user env vars are never silently altered.
_CREDENTIAL_SUFFIXES = ("_API_KEY", "_TOKEN", "_SECRET", "_KEY")
# Once-per-process guards: load_hermes_dotenv() runs repeatedly (user + project env, gateway hot-reload,
# lazy imports mid-turn, tests) so warnings/logs fire once per key/path/home.
_WARNED_KEYS: set[str] = set()          # credential names already given the non-ASCII warning
# Per-process credentials a parent mints and injects into the child's environment (the Desktop shell /
# a link-style launcher spawns `hermes dashboard` with a fresh HERMES_DASHBOARD_SESSION_TOKEN and keeps
# the same token for its own /api probes). They are never .env configuration, so a persisted value in
# ~/.hermes/.env must not replace an injected one — the parent would then 401 against its own child
# (#115955). A value an earlier dotenv pass published is still reloaded normally.
_SPAWN_CREDENTIAL_KEYS: frozenset[str] = frozenset({"HERMES_DASHBOARD_SESSION_TOKEN"})


def _format_offending_chars(value: str, limit: int = 3) -> str:
    """Compact ``U+XXXX ('c'), ...`` summary of non-ASCII codepoints."""
    seen: list[str] = []
    for ch in value:
        if ord(ch) > 127:
            label = f"U+{ord(ch):04X}"
            if ch.isprintable():
                label += f" ({ch!r})"
            if label not in seen:
                seen.append(label)
            if len(seen) >= limit:
                break
    return ", ".join(seen)


def cleaned_credential(key: str, value: str) -> str:
    """*value* as ``_sanitize_loaded_credentials`` leaves it: non-ASCII stripped from a credential name."""
    if value.isascii() or not any(key.endswith(suffix) for suffix in _CREDENTIAL_SUFFIXES):
        return value
    return value.encode("ascii", errors="ignore").decode("ascii")


def _sanitize_loaded_credentials() -> None:
    """Strip non-ASCII from credential env vars (``_CREDENTIAL_SUFFIXES``) so the codebase never sees them.

    Emits a one-line warning to stderr when characters are stripped. Silent stripping would mask copy-paste
    corruption (Unicode lookalike glyphs from PDFs / rich-text editors, ZWSP from web pages) as opaque
    provider-side "invalid API key" errors (see #6843).
    """
    for key, value in list(os.environ.items()):
        cleaned = cleaned_credential(key, value)
        if cleaned == value:
            continue
        os.environ[key] = cleaned
        if key in _WARNED_KEYS:
            continue
        _WARNED_KEYS.add(key)
        stripped = len(value) - len(cleaned)
        detail = _format_offending_chars(value) or "non-printable"
        print(f"  Warning: {key} contained {stripped} non-ASCII character"
              f"{'s' if stripped != 1 else ''} ({detail}) — stripped so the "
              f"key can be sent as an HTTP header.", file=sys.stderr)
        print(
            "  This usually means the key was copy-pasted from a PDF, "
            "rich-text editor, or web page that substituted lookalike\n"
            "  Unicode glyphs for ASCII letters. If authentication fails "
            "(e.g. \"API key not valid\"), re-copy the key from the\n"
            "  provider's dashboard and run `hermes setup` (or edit the "
            ".env file in a plain-text editor).",
            file=sys.stderr,
        )


def _dotenv_assignments(path: Path) -> list:
    """``(name, raw value)`` pairs of one dotenv file as the loader will see it once
    ``_sanitize_env_file_if_needed`` has run: :func:`_parse_dotenv_file` plus the sanitizer's UTF-16
    rewrite and NUL strip, for the pre-boot bootstrap reads that run before the sanitizer."""
    return _parse_dotenv_file(path, decode_utf16=True, strip_nul=True)


def _home_runs_elsewhere(home: Path) -> bool:
    """Whether a plugin runs the profile at *home* elsewhere (``hermes_cli.profiles_run_elsewhere``).

    That backend writes the home, so no dotenv load on this host takes anything from it: no
    ``.env``, no ``.op.env``, no ``secrets:`` source. The load at the import of every ``hermes``
    start is one of them, and it runs before any command can refuse. The backend itself is denied
    the marker folder and loads its own files as before. A marker folder that cannot be read counts
    as marked for every home, as it does for running a profile. For a home that is not marked this
    is one path resolve and one listing of a folder that is not there.
    """
    from hermes_cli.profiles_run_elsewhere import run_elsewhere_for_home

    return run_elsewhere_for_home(home) is not None


def _bootstrap_env(home: Path | None = None, project_env: Path | None = None, *,
                   home_elsewhere: bool | None = None) -> dict:
    """The process env as ``load_hermes_dotenv`` leaves it for the names its dotenv layers define:
    the home's ``.env`` (override), ``.op.env`` (fills gaps, only without a process
    ``OP_SERVICE_ACCOUNT_TOKEN``), the caller's *project_env* (fills gaps when the home has a
    ``.env``, else overrides) and the managed ``.env`` (override, last); ``${VAR}`` resolved, the
    loader's parser. A home whose profile a plugin runs elsewhere has no layer of its own here
    (*home_elsewhere* is a caller's answer to that; None asks).
    Read-only: nothing is published and no file is rewritten (sanitizing imports
    hermes_cli.config, whose import-time config read must not run before the backend is decided)."""
    home = Path(home) if home is not None else _process_hermes_home()
    env = dict(os.environ)
    user_env = home / ".env"
    elsewhere = _home_runs_elsewhere(home) if home_elsewhere is None else home_elsewhere
    layers: list[tuple[Path, bool]] = [] if elsewhere else [(user_env, True)]
    if not elsewhere and not os.environ.get("OP_SERVICE_ACCOUNT_TOKEN"):
        layers.append((home / ".op.env", False))
    if project_env is not None:
        layers.append((Path(project_env), elsewhere or not user_env.exists()))
    try:
        from hermes_cli import managed_scope

        managed_dir = managed_scope.get_managed_dir()
    except Exception:  # health: allow BLE001 -- managed scope never blocks startup, as in _apply_managed_env
        managed_dir = None
    if managed_dir is not None:
        layers.append((managed_dir / ".env", True))
    for path, override in layers:
        try:
            assignments = _dotenv_assignments(path)
        except OSError:
            continue
        resolved = _resolve_dotenv_assignments(assignments, env, override=override)
        for name, value in resolved.items():
            if value is not None and (override or name not in env):
                env[name] = value
    return env


def apply_config_bootstrap_env(backend_names, home: Path | None = None, project_env: Path | None = None, *,
                               home_elsewhere: bool | None = None) -> None:
    """Publish ``backend_names(kind)`` (the selected backend's deployment and credential, D26/D32) from the
    launch home's ``.env`` and the managed ``.env``, with the values ``load_hermes_dotenv`` gives
    them. Called before the first config read of a process, which can come before
    ``load_hermes_dotenv`` (``hermes_cli.config`` reads config at import time): the backend is
    selected and authenticated from the same deployment either way. A file deployment gets only its
    selector (the file backend needs nothing else before boot); values the process env holds and
    no file defines are left alone; ``load_hermes_dotenv`` later publishes the same values."""
    from agent.safe_worker_policy import worker_config_snapshot
    from hermes_cli.config_backend import BACKEND_ENV

    # A frozen-policy worker reads no profile dotenv (``load_hermes_dotenv`` returns early there):
    # its bootstrap supplied the process env explicitly, so nothing is published from the files.
    if worker_config_snapshot() is not None:
        return
    env = _bootstrap_env(home, project_env, home_elsewhere=home_elsewhere)
    # The selector itself always, so a file deployment is not read as another kind meanwhile.
    names = {BACKEND_ENV} | set(backend_names((env.get(BACKEND_ENV) or "").strip().lower() or "file"))
    for name in names:
        value = env.get(name)
        if value is not None and os.environ.get(name) != value:
            os.environ[name] = value


def _process_hermes_home() -> Path:
    """The HERMES_HOME the running process was launched under.

    Must be the *true* process home, ignoring any context-local
    ``set_hermes_home_override`` a per-request task has installed. Both
    callers depend on that:

    * ``_reapply_terminal_config_bridge`` guards "only re-bridge config into
      the shared ``os.environ`` when THIS load is for the process's own
      profile". If this followed the task override, a per-turn handler scoped
      to a *secondary* profile (the multiplex dashboard serving every profile
      from one process) would satisfy the guard and bridge that profile's
      ``terminal.backend`` into the shared env — e.g. a ``local`` sibling
      profile clobbering the launch profile's ``TERMINAL_ENV=ssh`` while
      leaving its ``TERMINAL_SSH_*`` untouched, so the session silently runs
      commands locally (cross-profile terminal-backend leak).
    * ``_load_secrets_config`` uses it to decide whether the shared
      (mtime,size)-keyed config cache is safe to reuse; under an override it
      must fall through to an isolated parse of the scoped profile.

    ``hermes_constants.get_routing_process_hermes_home()`` is the override-immune
    resolver built for exactly this; delegate to it. It is also immune to a host
    that mirrors the served profile into the live ``HERMES_HOME`` env var
    (``pin_process_hermes_home``): without that, the mirrored profile satisfied
    the guard above and bridged ITS ``terminal.*`` into the shared env.
    """
    try:
        from hermes_constants import get_routing_process_hermes_home

        return get_routing_process_hermes_home()
    except Exception:
        return Path.home() / ".hermes"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
