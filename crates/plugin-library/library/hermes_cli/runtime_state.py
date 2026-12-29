# Copied from Hermes Agent v1.0.8, file hermes_cli/runtime_state.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Stdlib-only recovery and lifetime protection for dependency generations."""

from __future__ import annotations

import base64
from collections.abc import Iterable
from contextlib import ExitStack, contextmanager
import hashlib
import json
import logging
import os
from pathlib import Path
from pm.environments import dependency_home_root, install_state_dir, runtime_facts_path
from pm.filesystem import (
    durable_write_bytes as _atomic_bytes,
    file_digest as _digest,
    lock_fd as _lock,
    lock_matches_path,
    long_root,
    moved_lock,
    read_bytes_or_none as _bytes,
)

LOG = logging.getLogger(__name__)
# How long a process that only needs to READ the install state waits for a writer. The holder can
# be another profile's backend rebuilding the whole dependency environment (measured: tens of
# seconds on a bundle, minutes when a sync falls back to an sdist build), and a backend that never
# binds its port is worse than one that binds against the previous generation. Losers skip — the
# same rule boot_bootstrap._RecordLock states for home maintenance.
INSTALL_LOCK_TIMEOUT_SECONDS = 10.0


# A lease file younger than this is never a prune candidate: its creator may still sit between
# ``O_CREAT|O_EXCL`` and ``flock`` (two syscalls; the window is microseconds, the margin generous).
@contextmanager
def runtime_lock(project: Path, *, timeout: float | None = INSTALL_LOCK_TIMEOUT_SECONDS):
    """Hold the per-install dependency lock; yields True when held, False when the wait expired.

    Callers decide what a lost race means: readers skip the work the lock guards and carry on
    (``activate_dependencies`` still selects and leases the committed generation, unless it is
    built for another Python), writers that cannot be skipped pass ``timeout=None`` — an install
    the user asked for is theirs to wait on.
    """
    old, new = install_lock_paths(install_state_dir(project))
    with moved_lock(old, new, timeout=timeout) as held:
        if not held:
            LOG.warning("dependency lock still held after %ss; continuing without it (%s)", timeout, new)
        yield held


def install_lock_paths(state: Path) -> tuple[Path, Path]:
    """The install lock where releases before ``locks/`` existed take it, and where it lives now."""
    return state / ".install.lock", state / "locks" / "install.lock"


def _recover_plugin_publication(project: Path, row: dict, journal: Path) -> None:
    from hermes_cli.fs_utils import rmtree_force

    target, backup, metadata = (Path(row[key]) for key in ("target", "backup", "metadata"))
    home = dependency_home_root().resolve()
    if (not target.resolve().is_relative_to(home) or target.parent.name != "plugins"
            or backup.parent != target.parent or not backup.name.startswith(".previous-")
            or metadata != target.parent / ".install-metadata.json"):
        raise ValueError("plugin publication paths escape their home")
    committed = row.get("committed") or _digest(runtime_facts_path(project)) != row["facts_before"]
    if committed:
        if backup.exists():
            rmtree_force(long_root(backup))
    else:
        old = base64.b64decode(row["metadata_before"], validate=True) if row["metadata_before"] is not None else None
        current = _bytes(metadata)
        new = base64.b64decode(row["metadata_after"], validate=True)
        if current not in (old, new):
            raise ValueError("plugin metadata changed after publication; preserve it for manual recovery")
        if backup.exists():
            if target.exists():
                rmtree_force(long_root(target))
            os.replace(backup, target)
        elif not row["target_existed"] and target.exists():
            rmtree_force(long_root(target))
        if current != old:
            if old is None:
                metadata.unlink(missing_ok=True)
            else:
                _atomic_bytes(metadata, old)
    journal.unlink()


@contextmanager
def config_write_locks(configs: Iterable[Path]):
    """Take the local config writers' locks under runtime_lock, without importing the application.

    Several profiles may share one file. Acquire each lock once, in the same order across installs.
    """
    from hermes_cli.auth_store_paths import open_lock_file, store_lock_path

    def identity(config: Path) -> tuple[Path, Path, Path]:
        entry = config.parent.resolve() / config.name
        # Publication replaces a config symlink. Hold both locks through rollback.
        current = store_lock_path(entry, append_suffix=True).resolve()
        replacement = entry.with_name(entry.name + ".lock").resolve()
        return entry, current, replacement

    expected = {config: identity(config) for config in configs}
    locks = {lock for _, current, replacement in expected.values() for lock in (current, replacement)}
    with ExitStack() as stack:
        held: dict[Path, int] = {}
        for path in sorted(locks):
            handle = stack.enter_context(open_lock_file(path, "a+"))
            if not _lock(handle.fileno(), wait=True, timeout=INSTALL_LOCK_TIMEOUT_SECONDS):
                raise TimeoutError(f"Timed out waiting for the config file lock ({path})")
            held[path] = handle.fileno()
        # A profile can redirect to another locked home, or a new directory can take
        # the same name while we wait for a later lock. Check the entire set here.
        if (any(identity(config) != original for config, original in expected.items())
                or any(not lock_matches_path(fd, path) for path, fd in held.items())):
            raise OSError("config lock path changed while waiting; retry")
        yield


def _rollback_configs(configs: list[tuple[Path, bytes | None, str | None]]) -> None:
    rollback = []
    for config, previous, after in configs:
        current = _digest(config)
        prior = hashlib.sha256(previous).hexdigest() if previous is not None else None
        if current not in (prior, after):
            raise ValueError("config changed after publication began; preserve it for manual recovery")
        if current != prior:
            rollback.append((config, previous, after))
    # Untouched (possibly read-only) homes need no lock file. Check every target again after waiting.
    with config_write_locks(config for config, _, _ in rollback):
        restore_configs_locked(rollback)


def restore_configs_locked(rollback: list[tuple[Path, bytes | None, str | None]]) -> None:
    """Undo only our own writes while still holding every affected config lock."""
    if any(_digest(config) != after for config, _, after in rollback):
        raise ValueError("config changed during rollback; preserve it for manual recovery")
    for config, previous, _ in rollback:
        if previous is None:
            config.unlink(missing_ok=True)
        else:
            _atomic_bytes(config, previous)


def recover_publication(project: Path) -> None:
    """Recover while holding runtime_lock, before activation or another write."""
    journal = install_state_dir(project) / "publication.json"
    data = _bytes(journal)
    if data is None:
        return
    try:
        row = json.loads(data)
        if row.get("kind") == "plugin":
            _recover_plugin_publication(project, row, journal)
            return
        # One row may carry several configs (a plugin eviction edits every home that enables it).
        entries = row["configs"] if "configs" in row else [row]
        configs = []
        for entry in entries:
            config = Path(entry["config"])
            if config.name != "config.yaml" or not config.resolve().is_relative_to(dependency_home_root().resolve()):
                raise ValueError("config path is outside Hermes state")
            previous = base64.b64decode(entry["previous"], validate=True) if entry["previous"] is not None else None
            configs.append((config, previous, entry.get("config_after")))
        if not row.get("committed") and _digest(runtime_facts_path(project)) == row["facts_before"]:
            _rollback_configs(configs)
        journal.unlink()
    except (ValueError, KeyError, TypeError, OSError) as exc:
        raise RuntimeError(f"cannot recover dependency publication: {journal}: {exc}") from exc


def finish_publication(project: Path) -> None:
    """Persist a commit even when code/config changed without a new generation."""
    journal = install_state_dir(project) / "publication.json"
    row = json.loads(journal.read_bytes())
    row["committed"] = True
    _atomic_bytes(journal, json.dumps(row).encode())
    recover_publication(project)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
