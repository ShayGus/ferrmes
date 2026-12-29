# Copied from Hermes Agent v1.0.8, file hermes_cli/profiles.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Profile management for multiple isolated Hermes instances."""

import contextlib
import json
import logging
import os
import re
import shlex
import shutil
import stat
import sys
from pathlib import Path
from typing import Optional
from agent.file_safety import HOME_CREDENTIAL_DIRS
from hermes_cli.home_data_layout import CREDENTIAL_STORE_DIRS, HOME_ENV_FILES, SECRET_CACHE_STORES
from hermes_cli.profiles_remove import delete_incomplete_message
from hermes_cli.profiles_export_scrub import GATEWAY_CONNECTION_STORES as _GATEWAY_CONNECTION_STORES
from hermes_cli.profiles_run_elsewhere import own_profile_dir_when_unlistable, without_profiles_run_elsewhere
from hermes_constants import (
    PROFILE_ID_RE,
    named_profile_delete_incomplete,
    named_profile_is_deleted,
    named_profile_is_live,
    profile_layout_root,
)
from hermes_cli.config_backend import config_cache_version
from hermes_cli.profiles_cache import _cached_profile_read, json_safe_dumps

logger = logging.getLogger(__name__)
_PROFILE_ID_RE = PROFILE_ID_RE  # legacy alias; hermes_constants.PROFILE_ID_RE is canonical
# OS credential dirs (file_safety.HOME_CREDENTIAL_DIRS) + direnv .envrc (_BLOCKED_PROJECT_ENV_BASENAMES).
_OS_CREDENTIAL_STORES = (*HOME_CREDENTIAL_DIRS, ".envrc")
# Credential stores in a profile home, as paths relative to it, plus the directories where Hermes
# keeps recovery copies of them. Never shipped in a profile export, and user-owned (never
# overwritten) on a distribution install. Add a store here when a writer or loader starts using one.
PROFILE_CREDENTIAL_PATHS = frozenset({
    "auth.json", "auth/google_oauth.json",
    *HOME_ENV_FILES,                # .env + the 1Password service-account token (env_loader)
    "npmrc",                        # npm registry auth (source_build)
    ".anthropic_oauth.json",        # Anthropic OAuth tokens (credential_sources)
    "google_token.json", "google_oauth_pending.json", "google_client_secret.json",
    "google_chat_user_tokens", "google_chat_user_client_secret.json", "google_chat_user_oauth_pending.json",
    "google_chat_user_token.json", "google_chat_user_oauth_pending",  # legacy single-user layouts
    "slack_tokens.json",
    "honcho.json",                  # Honcho apiKey + OAuth grant (oauth.refreshToken)
    "mem0.json",                    # Mem0 api_key (self-hosted server key) next to its settings
    "webhook_subscriptions.json",   # per-route HMAC secrets
    "teams_pipeline_store.json",    # teams-pipeline catalog plugin: Graph subscription client_state (webhook shared secret)
    *CREDENTIAL_STORE_DIRS,         # MCP OAuth tokens, vault, pairing, messaging sessions (both layouts)
    "browser-profile", "browser_auth", "bot-desktop", "webapp",  # browser cookies / logins, Webapp sign-in
    "browser-profiles", "browser_profiles",  # live CDP profiles, Browser Use CLI dir (Cookies, Login Data)
    "feishu_comment_pairing.json",
    *SECRET_CACHE_STORES,           # Bitwarden / 1Password value caches, Photon sidecar token
    "workspace/meetings/node_token.json",  # google-meet catalog plugin: node RPC secret
    "weixin/accounts",              # WeChat bot tokens + per-peer context tokens
    ".copilot_jwt.json",            # exchanged Copilot API token
    "proxy", "proxy_token",         # iron-proxy CA key + proxy tokens; `hermes proxy` caller token
    "chrome-debug",                 # /browser connect Chrome profile (cookies, logins)
    "home",                         # subprocess HOME: gh, git, ssh, npm and skill-CLI credentials
    "backups", "state-snapshots", "backend_migration", "backend_migration.json",  # update/migration store copies
    *_GATEWAY_CONNECTION_STORES,    # saved gateways' session tokens + OAuth sign-ins (sidecars: _STORE_COPY_RE)
    *_OS_CREDENTIAL_STORES,
})
_CREDENTIAL_PATH_PARTS = tuple(tuple(p.casefold().split("/")) for p in PROFILE_CREDENTIAL_PATHS)
# Copies Hermes' writers leave beside a store at the profile root, matched case-folded. Any
# ``auth.json.*`` / ``.env.bak*`` is a credential store whoever named it, as is the proxy token's ``.proxy_token.*.tmp`` staging file; for config.yaml only the
# writers' formats match (post_update ``.bak-<stamp>[.N]``, config_backups' legacy siblings), because a
# hand-named ``config.yaml.bak-my-note`` is the user's and ships through the export scrub instead.
_STORE_COPY_RE = re.compile(
    r"auth\.json\..+|\.env\.bak.*|gateway-connections?(?:-tokens)?\.json\..+|\.proxy_token\..+\.tmp"
    r"|config\.yaml\.(?:bak-\d{8}t\d{6}z(?:\.\d+)?|bak\.\d+|corrupt\..*|bak-pre-migrate-.*)"
)


def _fold(parts: tuple[str, ...]) -> tuple[str, ...]:
    return tuple(part.casefold() for part in parts)


def profile_path_is_private(parts: tuple[str, ...]) -> bool:
    """True for a PROFILE_CREDENTIAL_PATHS store, anything below one, or a root copy of one.
    Case-folded: on a case-insensitive filesystem ``Platforms/Pairing`` IS the pairing store."""
    folded = _fold(parts)
    if len(folded) == 1 and _STORE_COPY_RE.fullmatch(folded[0]):
        return True
    return any(folded[:len(store)] == store for store in _CREDENTIAL_PATH_PARTS)


# Names that cannot be used as profile aliases
_RESERVED_NAMES = frozenset({"hermes", "default", "test", "tmp", "root", "sudo"})


def _get_profiles_root() -> Path:
    """Named-profiles root, anchored to the hermes root (NOT the current HERMES_HOME, which
    may itself be a profile) so ``coder profile list`` sees all profiles."""
    return _get_default_hermes_home() / "profiles"


def _get_default_hermes_home() -> Path:
    """Default (pre-profile) HERMES_HOME: ``~/.hermes``, or HERMES_HOME itself in
    Docker/custom deployments (e.g. ``/opt/data``)."""
    from hermes_constants import get_default_hermes_root
    return get_default_hermes_root()


def _get_active_profile_path() -> Path:
    return _get_default_hermes_home() / "active_profile"


def _get_wrapper_dir() -> Path:
    return Path.home() / ".local" / "bin"


def _wrapper_path(alias: str) -> Path:
    """Wrapper script path for *alias*: ``<alias>.bat`` on Windows, bare name elsewhere."""
    return _get_wrapper_dir() / (f"{alias}.bat" if sys.platform == "win32" else alias)


def _missing_profile_error(canon: str, profile_dir: Path | None = None) -> FileNotFoundError:
    missing = f"Profile '{canon}' does not exist. Create it with: hermes profile create {canon}"
    return FileNotFoundError(delete_incomplete_message(canon, profile_dir) or missing)


_PROFILE_NAME_RULE = (
    "Use lowercase letters, numbers, '-' or '_', starting with a letter or number, "
    "up to 64 characters"
)


def _suggest_profile_name(name: str) -> str:
    """Best-effort valid id derived from *name* (``'My Work'`` -> ``'my-work'``); ``my-work`` if nothing usable."""
    candidate = re.sub(r"[^a-z0-9_-]+", "-", name.strip().lower()).strip("-_")[:64]
    return candidate if _PROFILE_ID_RE.match(candidate) else "my-work"


def _invalid_profile_name_error(name: str) -> ValueError:
    suggestion = _suggest_profile_name(name)
    return ValueError(
        f"{name!r} is not a valid profile name. {_PROFILE_NAME_RULE} (for example: {suggestion}). "
        f"Then run `hermes profile create {suggestion}`."
    )


def normalize_profile_name(name: str) -> str:
    """Canonical profile id used on disk and in ``-p`` argv: lowercase, ``default`` matched
    case-insensitively. Dashboards/tools may pass title-cased labels — normalize before
    validation, assignment, and subprocess spawn.

    Named profiles are stored lowercase under ``profiles/<id>/``. The special
    alias ``default`` is matched case-insensitively (``Default`` → ``default``).
    Dashboards and tools may pass title-cased display labels; normalize before
    validation, assignment, and subprocess spawn (see issue #18498).

    Raises ``ValueError`` for non-string input: a numeric profile id (e.g. a
    DB row id or a falsy sentinel) silently coerced via ``str()`` becomes a
    real on-disk profile directory (``profiles/0/``, #88842). Callers that
    hold a numeric id must resolve it to an actual profile name first.
    """
    if not isinstance(name, str):
        raise ValueError(
            "profile name must be a string, got "
            f"{type(name).__name__}: {name!r}"
        )
    stripped = name.strip()
    if not stripped:
        raise ValueError("profile name cannot be empty")
    if stripped.casefold() == "default":
        return "default"
    return stripped.lower()


def validate_profile_name(name: str) -> None:
    """Raise ``ValueError`` unless *name* is a valid profile id (strict as-given lowercase —
    normalize mixed-case input first) and not in ``_RESERVED_NAMES``; ``default`` passes.

    Callers that accept mixed-case or title-cased input from users (dashboard UI, CLI args) should call
    :func:`normalize_profile_name` first. This separation keeps validate honest about what the on-disk
    directory name must look like, while ingress-point normalization handles UX flexibility (see #18498).
    """
    if name == "default":
        return  # special alias for ~/.hermes
    if not _PROFILE_ID_RE.match(name):
        raise _invalid_profile_name_error(name)
    if name in _RESERVED_NAMES:
        raise ValueError(
            f"Profile name {name!r} is reserved — it collides with either "
            f"the Hermes installation itself or a common system binary.  "
            f"Pick a different name."
        )


def validate_alias_name(name: str) -> None:
    """Raise ``ValueError`` unless *name* is a safe wrapper filename: it is used verbatim
    under ``~/.local/bin``, so ``../../.bashrc`` must never escape the wrapper dir."""
    if not _PROFILE_ID_RE.match(name):
        raise ValueError(f"Invalid alias name {name!r}. {_PROFILE_NAME_RULE}.")


def _canon_valid(name: str) -> str:
    """normalize + validate in one step; returns the canonical id."""
    canon = normalize_profile_name(name)
    validate_profile_name(canon)
    return canon


def get_profile_dir(name: str) -> Path:
    """Resolve a profile name to its HERMES_HOME directory."""
    canon = normalize_profile_name(name)
    if canon == "default":
        return _get_default_hermes_home()
    # The name becomes a path component under profiles/; refuse anything that
    # is not a valid profile id so every caller (WS params, /p/<profile>/
    # prefixes, tool args) fails closed instead of escaping the root. The
    # regex only, not _RESERVED_NAMES: a pre-reserved-list dir like
    # profiles/hermes may still exist and must keep resolving.
    if not _PROFILE_ID_RE.match(canon):
        raise _invalid_profile_name_error(canon)
    return _get_profiles_root() / canon


def profile_exists(name: str) -> bool:
    """Check whether a live (non-tombstoned) profile directory exists."""
    try:
        canon = normalize_profile_name(name)
        profile_dir = get_profile_dir(canon)
    except ValueError:
        return False
    if canon == "default":
        return True
    return named_profile_is_live(profile_dir)


def profile_matches_home(name: str, home: Path | None = None) -> bool:
    """True when *name* refers to the profile served from *home* (default: current home).

    Lets single-profile gateways decide whether a ``/p/<profile>/`` URL prefix is
    self-referential (safe on the bare route) or names a different profile, which must fail
    closed rather than silently resolve the owner's config. Invalid names return False."""
    try:
        target = get_profile_dir(name)
        if home is None:
            from hermes_constants import get_hermes_home
            home = get_hermes_home()
        return Path(target).expanduser().resolve(strict=False) == Path(home).expanduser().resolve(strict=False)
    except Exception:
        return False


def _iter_named_profile_dirs(*, incomplete_only: bool = False) -> list[Path]:
    """Sorted valid named-profile dirs, either live or left by incomplete deletes.

    A dir is a profile only when it carries an identity marker (``named_profile_has_identity``):
    cron/logging side-effects and pre-tombstone ghost shells leave marker-less dirs that must
    not be listed, served, ticked, or ``.env``-seeded — that seeding is what turned a ghost
    shell into a "real" profile on the next ``hermes update`` (#95188, #94823, #99392).
    Incomplete deletes are shown only as recovery notices (CLI list, unfinished_deletes), never served.
    A named profile's process denied the profiles folder (a backend a plugin runs elsewhere) sees
    only its own, and none in the recovery list; any other process gets the error."""
    eligible = named_profile_delete_incomplete if incomplete_only else named_profile_is_live
    profiles_root = _get_profiles_root()
    try:
        if not profiles_root.is_dir():
            return []
        entries = sorted(profiles_root.iterdir())
    except PermissionError as denied:
        # A denied backend sees the profile it runs; the recovery list of unfinished deletes is the host's.
        own = own_profile_dir_when_unlistable(profiles_root, denied, live_only=True)
        return [] if incomplete_only else own
    return [
        entry for entry in entries
        if entry.name != "default" and _PROFILE_ID_RE.match(entry.name) and eligible(entry)
    ]


def list_profile_names() -> list[str]:
    """Cheap name-only listing (``default`` + LIVE profile dirs). Unlike :func:`list_profiles` this
    reads NO per-profile config — safe for hot paths (cron target listings, create validation).
    Tombstoned shells are skipped like everywhere else: a stale process that re-mkdirs a deleted
    profile's directory must not resurface it as a ``bot-chat:<name>`` cron target."""
    names = ["default"]
    with contextlib.suppress(OSError):
        names.extend(entry.name for entry in _iter_named_profile_dirs())
    return names


def create_wrapper_script(name: str, target: Optional[str] = None) -> Optional[Path]:
    """Create ``~/.local/bin/<name>`` activating profile *target* (default: *name*), so a
    custom alias can point at a differently-named profile without a post-hoc rewrite."""
    canon = normalize_profile_name(name)
    profile = normalize_profile_name(target) if target else canon
    validate_alias_name(canon)  # alias is a verbatim filename: no traversal
    wrapper_dir = _get_wrapper_dir()
    try:
        wrapper_dir.mkdir(parents=True, exist_ok=True)
    except OSError as e:
        print(f"⚠ Could not create {wrapper_dir}: {e}")
        return None
    wrapper_path = _wrapper_path(canon)
    try:
        if sys.platform == "win32":
            wrapper_path.write_text(f"@echo off\r\nhermes -p {profile} %*\r\n", encoding="utf-8")
        else:
            hermes_exe = shutil.which("hermes") or "hermes"
            wrapper_path.write_text(f'#!/bin/sh\nexec {shlex.quote(hermes_exe)} -p {profile} "$@"\n', encoding="utf-8")
            wrapper_path.chmod(wrapper_path.stat().st_mode | stat.S_IEXEC | stat.S_IXGRP | stat.S_IXOTH)
        return wrapper_path
    except OSError as e:
        print(f"⚠ Could not create wrapper at {wrapper_path}: {e}")
        return None


def _load_yaml_dict(path: Path) -> Optional[dict]:
    """Return the mapping in a YAML file, or None when missing/unreadable/not a mapping."""
    if not path.is_file():
        return None
    try:
        import hermes_yaml as yaml
        data = yaml.safe_load(path.read_text(encoding="utf-8-sig")) or {}
    except Exception:
        return None
    return data if isinstance(data, dict) else None


def read_profile_meta(profile_dir: Path) -> dict:
    """Read ``profile.yaml`` -> ``{description, description_auto, display_name, bot_title,
    ui_meta, previous_names}`` (empty defaults when missing/unreadable). Never raises — a
    corrupt file on one profile must not break ``hermes profile list``."""
    def _read() -> dict:
        data = _load_yaml_dict(profile_dir / "profile.yaml") or {}
        ui_meta = data.get("ui_meta") if isinstance(data.get("ui_meta"), dict) else {}
        bots = ui_meta.get("hermes-bots") if isinstance(ui_meta.get("hermes-bots"), dict) else {}
        return {
            "description": str(data.get("description") or "").strip(),
            "description_auto": bool(data.get("description_auto", False)),
            "display_name": str(data.get("display_name") or "").strip(),
            "bot_title": str(bots.get("title") or "").strip(),
            "ui_meta": json_safe_dumps({"hermes-bots": bots} if bots else {}),
            "previous_names": _clean_previous_names(data.get("previous_names")),
        }

    # A copy per caller (list and ui_meta included): the cached value is shared, and a caller that
    # mutates its result must not poison the next reader.
    meta = dict(_cached_profile_read(profile_dir / "profile.yaml", "profile-meta", _read))
    meta["previous_names"] = list(meta["previous_names"])
    meta["ui_meta"] = json.loads(meta["ui_meta"])
    return meta


def _clean_previous_names(raw) -> list[str]:
    """Normalize the ``previous_names`` list from ``profile.yaml``: strings only,
    stripped, de-duplicated preserving order. Never raises."""
    if not isinstance(raw, list):
        return []
    cleaned: list[str] = []
    seen = set()
    for item in raw:
        name = str(item or "").strip()
        if name and name not in seen:
            seen.add(name)
            cleaned.append(name)
    return cleaned


def write_profile_meta(
    profile_dir: Path, *, description: Optional[str] = None, description_auto: Optional[bool] = None,
    display_name: Optional[str] = None, previous_names: Optional[list[str]] = None,
) -> None:
    """Update ``profile.yaml`` in place: only passed fields are overwritten; the file is
    created if missing. The profile directory itself must exist."""
    if not profile_dir.is_dir():
        raise FileNotFoundError(f"profile directory does not exist: {profile_dir}")
    path = profile_dir / "profile.yaml"
    existing: dict = _load_yaml_dict(path) or {}
    if description is not None:
        existing["description"] = description.strip()
    if description_auto is not None:
        existing["description_auto"] = bool(description_auto)
    if display_name is not None:
        # Empty string clears the key (falls back to the canonical id).
        if display_name.strip():
            existing["display_name"] = display_name.strip()
        else:
            existing.pop("display_name", None)
    if previous_names is not None:
        # Rename history for group-chat member sync (#110200): consumers match
        # stale persisted handles against the live roster via these names.
        cleaned = _clean_previous_names(previous_names)
        if cleaned:
            existing["previous_names"] = cleaned
        else:
            existing.pop("previous_names", None)
    # Atomic write: bare open("w") truncates before the dump, and the read path swallows
    # parse errors as {}, so a crashed write would silently drop unspecified fields.
    # See #51356.
    from utils import atomic_yaml_write
    atomic_yaml_write(path, existing, sort_keys=False)


#: One signature/result per home: the webhook and
#: api-server callers run :func:`profiles_to_serve` per inbound request, so the reader
#: must not re-parse a profile's config.yaml every time.
_STANDALONE_MEMO: dict[str, tuple[Optional[tuple], Optional[bool]]] = {}
_STANDALONE_WARNED = False
_STANDALONE_DEFAULT_WARNING = (
    "gateway.standalone is ignored on the default profile: it is the host gateway")


def profile_is_standalone(home: Path) -> bool:
    """Does ``home``'s own config.yaml opt this profile out of the host multiplexer
    (``gateway.standalone: true``)? Memoised by file signature. The DEFAULT profile is
    never standalone — it IS the host — and warns once per process if the key is set there."""
    global _STANDALONE_WARNED
    from hermes_yaml import YAMLError

    home = Path(home)
    cfg_path = home / "config.yaml"
    key = str(home)
    try:
        signature = config_cache_version(cfg_path)
    except FileNotFoundError:
        signature = None
    except OSError as exc:
        signature = ("stat-error", exc.errno)
        if _STANDALONE_MEMO.get(key) != (signature, False):
            logger.warning("Cannot read gateway.standalone from %s (%s); treating as not standalone",
                           cfg_path, type(exc).__name__)
        _STANDALONE_MEMO[key] = (signature, False)
        return False
    cached = _STANDALONE_MEMO.get(key)
    if cached is not None and cached[0] == signature and cached[1] is not None:
        return cached[1]
    value = None
    if signature is not None:
        from hermes_cli.config import read_user_config_raw
        try:
            cfg = read_user_config_raw(cfg_path) or {}
        except (YAMLError, OSError, UnicodeError) as exc:
            if cached is None or cached[0] != signature:
                logger.warning("Cannot read gateway.standalone from %s (%s); treating as not standalone",
                               cfg_path, type(exc).__name__)
            # Access can recover without changing the signature. None retains the
            # warning receipt without caching a transient failure as config.
            _STANDALONE_MEMO[key] = (signature, False if isinstance(exc, YAMLError) else None)
            return False
        if isinstance(cfg.get("gateway"), dict):
            value = cfg["gateway"].get("standalone")
    result = _standalone_truthy(value)
    if home == _get_default_hermes_home():
        if result and not _STANDALONE_WARNED:
            logger.warning(_STANDALONE_DEFAULT_WARNING)
            _STANDALONE_WARNED = True
        result = False
    _STANDALONE_MEMO[key] = (signature, result)
    return result


def _standalone_truthy(value: object) -> bool:
    """``gateway.standalone`` truthiness via the shared bool parser; only the
    ``gateway:`` section's ``standalone`` key is read (no top-level alias)."""
    from utils.booleans import parse_bool_token
    if isinstance(value, str):
        return parse_bool_token(value) is True
    return bool(value)


def parked_marker_path(home: Path) -> Path:
    return Path(home) / "gateway.parked"


def profile_is_parked(home: Path) -> bool:
    """Marker contents are deliberately irrelevant, including for provisioning."""
    return parked_marker_path(home).exists()


_parked_default_warned: set[Path] = set()


def profiles_to_serve(multiplex: bool, *, include_standalone: bool = False, include_parked: bool = False,
                      include_run_elsewhere: bool = False) -> list[tuple[str, Path]]:
    """``(profile_name, hermes_home)`` pairs a gateway should serve — the single chokepoint
    for "which profiles does the inbound gateway handle".

    ``multiplex=False``: exactly one entry for the *active* profile (byte-for-byte the
    historical single-profile behavior; name is ``"default"`` or the named profile's id).
    ``multiplex=True``: default plus every live named profile under ``profiles/`` (tombstoned
    and parked profiles skipped). Pure directory read: never creates a profile dir (#94590).

    Named profiles that authored ``gateway.standalone: true`` are skipped because they opted
    out of the host multiplexer; a ``gateway.parked`` marker (``hermes -p X gateway stop``) skips
    a profile the host would otherwise serve; a profile a plugin runs elsewhere (default included,
    ``profiles_run_elsewhere``) is never served here. Callers enumerating INSTALLED profiles pass
    the ``include_*`` flags they need; serving/ticking callers pass none."""
    active = get_active_profile_name() or "default"
    default = _get_default_hermes_home()
    if profile_is_parked(default) and default not in _parked_default_warned:
        logger.warning("Ignoring gateway.parked for the default profile; stop the host gateway instead")
        _parked_default_warned.add(default)
    if not multiplex:
        return [(active, get_profile_dir(active))]
    serve: list[tuple[str, Path]] = [("default", default)]
    serve.extend((entry.name, entry) for entry in _iter_named_profile_dirs()
                 if (include_standalone or not profile_is_standalone(entry))
                 and (include_parked or not profile_is_parked(entry)))
    return serve if include_run_elsewhere else without_profiles_run_elsewhere(serve)


def get_active_profile(root: Path | None = None) -> str:
    """Read the sticky active profile name (of *root*, default: this process's Hermes root)."""
    path = root / "active_profile" if root is not None else _get_active_profile_path()
    try:
        name = path.read_text(encoding="utf-8-sig").strip()
        if not name:
            return "default"
        return name
    except (FileNotFoundError, UnicodeDecodeError, OSError):
        return "default"


def get_active_profile_name() -> str:
    """Profile name inferred from HERMES_HOME: ``"default"`` when unset or ``~/.hermes``, the
    name under ``~/.hermes/profiles/<name>``, ``"custom"`` for any other path."""
    from hermes_constants import get_hermes_home
    resolved = get_hermes_home().resolve()
    if resolved == _get_default_hermes_home().resolve():
        return "default"
    profiles_root = _get_profiles_root().resolve()
    try:
        parts = resolved.relative_to(profiles_root).parts
        if len(parts) == 1 and _PROFILE_ID_RE.match(parts[0]):
            return parts[0]
    except ValueError:
        pass
    return "custom"


def current_profile_name(default: str | None = None) -> str | None:
    """Identity of the profile the current task runs FOR: the ``HERMES_HOME`` override when one is
    bound (a multiplexed cron tick, a routed gateway turn), else a launcher-pinned
    ``HERMES_PROFILE_NAME``/``HERMES_PROFILE`` (the kanban dispatcher pins it on its workers), else
    the name derived from the process's ``HERMES_HOME``; *default* when nothing names a profile.

    The env pin is read only outside an override: ``os.environ`` is the LAUNCH profile's, so under
    an override it would re-label a served profile's board writes with the host's identity.
    """
    from hermes_constants import get_hermes_home_override
    if get_hermes_home_override() is None:
        for env_name in ("HERMES_PROFILE_NAME", "HERMES_PROFILE"):
            value = (os.environ.get(env_name) or "").strip()
            if value:
                return value
    try:
        return get_active_profile_name() or default
    except Exception:
        return default


def profile_root_for_env_home(env_home: str, default_root: Path) -> Path:
    """Hermes root named by an exported ``HERMES_HOME``: the grandparent of a profile-shaped value
    (``<root>/profiles/<name>``, mirrors ``get_default_hermes_root()``), the value itself otherwise,
    *default_root* when unset. Pure: callers pass any process's env, not only ``os.environ``."""
    env_home = env_home.strip()
    if not env_home:
        return default_root
    return profile_layout_root(Path(env_home))


def resolve_profile_env(profile_name: str) -> str:
    """Resolve a profile name to a HERMES_HOME path string. Called early in the CLI entry
    point, before hermes modules are imported, to set HERMES_HOME.

    When HERMES_HOME is already set, the configured spelling IS the launch root (it may be a
    junction/symlink alias of the platform default). Keep that spelling so profile re-home does not destroy
    the launcher's lexical provenance -- the subprocess sanitizer needs it to match Hermes-owned PYTHONPATH
    entries written in the same spelling (#82581 junction follow-up). Physically the paths are identical
    (junction-transparent); only the spelling is preserved.
    """
    canon = _canon_valid(profile_name)
    root = profile_root_for_env_home(os.environ.get("HERMES_HOME", ""), _get_default_hermes_home())
    if canon == "default":
        return str(root)
    profile_dir = root / "profiles" / canon
    if not named_profile_is_live(profile_dir):
        raise _missing_profile_error(canon, profile_dir)
    return str(profile_dir)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
