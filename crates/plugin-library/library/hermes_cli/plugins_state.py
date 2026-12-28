# Copied from Hermes Agent v1.0.8, file hermes_cli/plugins_state.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Plugin-owned durable state and namespaced settings helpers (split out of hermes_cli.plugins)."""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/hermes_cli/plugins_state.py.
# The function is from Hermes Agent v1.0.8, with small changes. Copyright (c) 2025 Nous Research. MIT License: see
# HERMES-LICENSE.
def save_plugin_setting(plugin_id, segments, value):
    """Atomically write one value under ``plugins.entries.<plugin_id>.settings``.

    THE writer for plugin settings: managed-install and administrator-managed-key refusals, the cross-process lock and the
    fail-closed raw read are enforced once. ``segments`` must already be validated by :func:`_plugin_relative_segments`.

    Hermes: hermes_cli/plugins_state.py, and `save_config` of hermes_cli/config.py for this one call. The steps of
    `save_config` that this call cannot reach are not here: a worker with frozen settings, a save after a failed or an empty
    read, the first `_config_version`, the copy of a file that gets smaller, and the count for the metrics of Hermes.
    """
    from hermes_cli import managed_scope
    from hermes_cli.config import (
        _CONFIG_LOCK, _LAST_EXPANDED_CONFIG_BY_PATH, DEFAULT_CONFIG, _canonicalize_config, _commented_sections_for_save,
        _explicit_config_paths, _preserve_env_ref_templates, _secure_file, _strip_default_values,
        _strip_managed_keys_for_save, atomic_config_replace, ensure_hermes_home, get_config_path, is_managed,
        read_user_config_raw, require_readable_config_before_write)
    from hermes_cli.config_backend import path_write_lock
    from hermes_cli.config_worker_save import merge_partial_save
    from hermes_cli.plugins_state import _locked_plugin_state, _nested_plugin_mapping

    if is_managed():
        raise PermissionError("Plugin settings cannot be changed in a managed install")
    full_path = ("plugins", "entries", plugin_id, "settings", *segments)
    dotted_path = ".".join(full_path)
    if managed_scope.is_key_managed(dotted_path):
        raise PermissionError(f"Plugin setting {dotted_path!r} is administrator-managed")
    config = _nested_plugin_mapping(full_path[:4], _nested_plugin_mapping(segments, value))
    config_path = get_config_path()
    # The lock covers merge-read plus atomic save so sibling plugin writes (threads or processes) cannot race between the
    # two steps. The second lock of the file is the one that each writer of config.yaml in Hermes takes.
    with _locked_plugin_state(config_path), _CONFIG_LOCK:
        # Fail closed on malformed YAML, with the error of the parser. The strict read below has an error of its own.
        read_user_config_raw()
        with path_write_lock(config_path, "config"):
            config = _strip_managed_keys_for_save(config)
            ensure_hermes_home()
            raw = require_readable_config_before_write(config_path)
            if raw:
                config = merge_partial_save(raw, config)
            normalized = expanded = _canonicalize_config(config)
            if raw:
                normalized = _preserve_env_ref_templates(
                    normalized, _canonicalize_config(raw), _LAST_EXPANDED_CONFIG_BY_PATH.get(str(config_path)))
            normalized = _strip_default_values(
                normalized, DEFAULT_CONFIG, preserve_keys=_explicit_config_paths(raw) | {full_path})
            atomic_config_replace(
                config_path, normalized, extra_content_on_create=_commented_sections_for_save(normalized))
            _secure_file(config_path)
            _LAST_EXPANDED_CONFIG_BY_PATH[str(config_path)] = expanded
# ----------------------------------------------------------------------------------------------------

import json
import os
import re
import threading
from contextlib import contextmanager
from pathlib import Path
from typing import Any, Mapping
from hermes_constants import get_hermes_home
from hermes_cli.plugins_manifest import _portable_data_namespace

_PLUGIN_SETTING_SEGMENT_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$")
_PLUGIN_SETTING_RESERVED_ROOTS = frozenset({"model", "plugins", "security", "settings"})
_PLUGIN_STATE_KEY_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.:-]{0,127}$")
_PLUGIN_STATE_QUOTA_BYTES = 10 * 1024 * 1024
_PLUGIN_STATE_LOCKS: dict[str, threading.RLock] = {}
_PLUGIN_STATE_LOCKS_GUARD = threading.Lock()


def _plugin_relative_segments(key: str) -> tuple[str, ...]:
    """Validate/split a plugin-relative settings key; global paths, traversal, and core roots are rejected
    before any config read.

    The public API accepts only relative keys (``endpoint`` or ``retry.policy``). See #64227.
    """
    if not isinstance(key, str):
        raise ValueError("Expected a plugin-relative config key string")
    segments = tuple(key.split("."))
    invalid = not key or "/" in key or "\\" in key or segments[0].lower() in _PLUGIN_SETTING_RESERVED_ROOTS
    if invalid or not all(_PLUGIN_SETTING_SEGMENT_RE.fullmatch(segment) for segment in segments):
        raise ValueError(
            "Expected a plugin-relative config key such as 'endpoint' or "
            "'retry.policy'; global, cross-plugin, and traversal paths are forbidden"
        )
    return segments


def _nested_plugin_value(root: object, segments: tuple[str, ...], default: Any) -> Any:
    """Walk ``segments`` through nested mappings; ``default`` on the first miss."""
    current = root
    for segment in segments:
        if not isinstance(current, Mapping) or segment not in current:
            return default
        current = current[segment]
    return current


def _nested_plugin_mapping(segments: tuple[str, ...], value: Any) -> dict[str, Any]:
    """Wrap ``value`` in nested single-key dicts, outermost first."""
    nested: Any = value
    for segment in reversed(segments):
        nested = {segment: nested}
    return nested


def _plugin_settings_entry(config: object, plugin_id: str) -> Mapping[str, Any] | None:
    """``plugins.entries.<plugin_id>`` as a mapping, else ``None``."""
    entry = _nested_plugin_value(config, ("plugins", "entries", plugin_id), None)
    return entry if isinstance(entry, Mapping) else None


def _plugin_data_namespace(plugin_id: str, data_namespace: str) -> str:
    """Return one Windows-safe directory component for plugin-owned data. Portable Agent Plugins already
    receive this exact PLUGIN_DATA path; otherwise the fixed prefix avoids Windows reserved device names and
    the digest prevents fold collisions."""
    candidate = data_namespace or plugin_id
    portable = data_namespace and candidate.startswith("agent-plugin-")
    if portable and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,191}", candidate):
        return candidate
    return _portable_data_namespace(candidate)


@contextmanager
def _locked_plugin_state(path: Path):
    """Serialize state read-modify-write across threads/processes (fcntl / msvcrt). The lock lives in a
    sibling file because atomic replacement changes the target's inode."""
    lock_path = path.with_name(f".{path.name}.lock")
    with _PLUGIN_STATE_LOCKS_GUARD:
        thread_lock = _PLUGIN_STATE_LOCKS.setdefault(str(lock_path.resolve(strict=False)), threading.RLock())
    with thread_lock:
        lock_path.parent.mkdir(parents=True, exist_ok=True)
        with open(lock_path, "a+b") as handle:
            if os.name == "nt":  # pragma: no cover - exercised on Windows CI
                import msvcrt
                if handle.seek(0, os.SEEK_END) == 0:
                    handle.write(b"\0")
                    handle.flush()
                handle.seek(0)
                msvcrt.locking(handle.fileno(), msvcrt.LK_LOCK, 1)
            else:
                import fcntl
                fcntl.flock(handle.fileno(), fcntl.LOCK_EX)
            try:
                yield
            finally:
                if os.name == "nt":  # pragma: no cover - exercised on Windows CI
                    handle.seek(0)
                    msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
                else:
                    fcntl.flock(handle.fileno(), fcntl.LOCK_UN)


class PluginState:
    """Atomic, quota-bounded JSON key/value state owned by one plugin."""

    def __init__(self, plugin_id: str, data_namespace: str = "") -> None:
        self._data_namespace = _plugin_data_namespace(plugin_id, data_namespace)

    @property
    def data_dir(self) -> Path:
        """Profile-scoped directory matching portable plugins' PLUGIN_DATA."""
        return get_hermes_home() / "plugin-data" / self._data_namespace

    @property
    def path(self) -> Path:
        return self.data_dir / "state.json"

    @property
    def quota_bytes(self) -> int:
        return _PLUGIN_STATE_QUOTA_BYTES

    @staticmethod
    def _validate_key(key: str) -> None:
        if not isinstance(key, str) or not _PLUGIN_STATE_KEY_RE.fullmatch(key) or ".." in key:
            raise ValueError(
                "Plugin state keys must be 1-128 characters using letters, "
                "numbers, '_', '-', '.', or ':' (without '..')"
            )

    def _read_unlocked(self) -> dict[str, Any]:
        try:
            with open(self.path, encoding="utf-8-sig") as handle:
                data = json.load(handle)
        except FileNotFoundError:
            return {}
        except (OSError, ValueError) as exc:
            raise RuntimeError(f"Cannot parse plugin state {self.path}: {exc}") from exc
        if not isinstance(data, dict):
            raise RuntimeError(f"Cannot parse plugin state {self.path}: root must be an object")
        return data

    def get(self, key: str, default: Any = None) -> Any:
        """Read a JSON value, returning *default* when the key is absent."""
        self._validate_key(key)
        with _locked_plugin_state(self.path):
            return self._read_unlocked().get(key, default)

    def set(self, key: str, value: Any) -> None:
        """Atomically set one JSON value without dropping concurrent updates."""
        self._validate_key(key)
        with _locked_plugin_state(self.path):
            data = self._read_unlocked()
            data[key] = value
            try:
                encoded = json.dumps(data, ensure_ascii=False, indent=2).encode("utf-8")
            except (TypeError, ValueError) as exc:
                raise ValueError(f"Plugin state value for {key!r} is not JSON-serializable") from exc
            if len(encoded) > self.quota_bytes:
                raise ValueError(
                    f"Plugin state quota exceeded: {len(encoded)} bytes is greater "
                    f"than the {self.quota_bytes}-byte per-plugin quota"
                )
            from utils import atomic_json_write
            atomic_json_write(self.path, data, mode=0o600)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
