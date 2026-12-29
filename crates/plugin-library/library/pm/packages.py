# Copied from Hermes Agent v1.0.8, file pm/packages.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Package definitions for the tools hermes manages. Versions and hashes
live in pm/lock.json (written by `pm lock`), never here."""

from __future__ import annotations

# From here to the next line of dashes: the own version of ferrmes, from own/pm/packages.py.
# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
from pm.package import StatePackage
from pm.registry import register


@register
class Venv(StatePackage):
    """The environment of ferrmes and its plugins, solved together from the pyproject.toml and uv.lock of the program.

    Hermes: pm/packages.py. Here the Python is the one of the program folder, never one of the tool store. The Nix package
    of Hermes is not here.
    """

    name = "venv"
    deps = ("uv",)

    def __init__(self, project_root=None):
        self._project_root = project_root

    def project_root(self):
        from pm.paths import repo_root

        return repo_root() if self._project_root is None else self._project_root

    def venv_dir(self):
        from pm.environments import selected_venv

        return selected_venv(self.project_root())

    def expected_stamp(self, extras, *, plugin_dirs):
        import hashlib
        import json
        import platform

        from pm.packages import _layout_digest, _uv_lock_digest
        from pm.store import current_target
        from pm.workspace import members_stamp

        h = hashlib.sha256()
        h.update(_uv_lock_digest(self.project_root() / "uv.lock"))
        h.update(_layout_digest(self.project_root()))
        h.update(",".join(sorted(extras)).encode())
        h.update(json.dumps((platform.python_version(), current_target())).encode())
        h.update(members_stamp(plugin_dirs).encode())
        return h.hexdigest()

    def apply(self, extras, *, plugin_dirs=None, repair=False, explicit=False, skip_invalid_secondary=False):
        """Prepare one complete environment; the caller commits its selection."""
        import shutil
        import sys
        import uuid
        from pathlib import Path

        from pm.environment import managed_environment
        from pm.environments import install_state_dir, mark_generation, runtime_facts_path, venv_python
        from pm.filesystem import long_root
        from pm.lock import Facts
        from pm.native_build import source_build_environment
        from pm.package import InstallError
        from pm.plugins_state import enabled_plugins_ordered
        from pm.recovery import validate_environment
        from pm.workspace import CORE_LOCK_RECORD, core_lock_upgrades, lock_and_sync

        project = self.project_root()
        generation = install_state_dir(project) / "environments" / uuid.uuid4().hex
        candidate = generation / "venv"
        environment = managed_environment(candidate, env=source_build_environment(project),
                                          explicit=explicit or repair, output=sys.stderr)
        # A broken config.yaml of another profile refuses the change: without it, the members of that profile would go.
        if not repair:
            enabled_plugins_ordered(skip_invalid_secondary=skip_invalid_secondary)
        try:
            generation.mkdir(parents=True)
            mark_generation(generation, complete=False)
            environment.create()
            prior = Facts(runtime_facts_path(project), strict=repair).get("venv") or {}
            core, replay = project / "uv.lock", None
            if repair:
                if not all(isinstance(prior.get(key), str) and prior[key] for key in ("environment", "resolved_lock")):
                    raise InstallError(self.name, "recorded dependency paths are incomplete; refusing to drop plugins")
                recorded = Path(prior["resolved_lock"]).resolve()
                previous = Path(prior["environment"]).resolve().parent
                if (previous.parent != generation.parent.resolve() or recorded != previous / "workspace" / "uv.lock"
                        or not recorded.is_file()):
                    raise InstallError(self.name, "recorded dependency lock is missing; refusing to drop plugins")
                replay = recorded.parent
            seed = Path(prior["resolved_lock"]) if not repair and prior.get("resolved_lock") else core
            upgrade = core_lock_upgrades(core, seed, python=environment.python) if seed != core else []
            lock_and_sync(plugin_dirs or [], extras, root=generation / "workspace", seed_lock=seed, frozen=repair,
                          replay=replay, source=project, environment=environment, upgrade=upgrade)
            resolved_lock = generation / "workspace" / "uv.lock"
            if not repair:
                shutil.copyfile(core, resolved_lock.with_name(CORE_LOCK_RECORD))
            environment.check(resolved_lock)
            if repair:
                validate_environment([str(venv_python(candidate)), "-I"], env=dict(environment.env),
                                     cwd=resolved_lock.parent)
            mark_generation(generation, complete=True)
        except BaseException:
            shutil.rmtree(long_root(generation), ignore_errors=True)
            raise
        return {"environment": candidate, "resolved_lock": resolved_lock}
# ----------------------------------------------------------------------------------------------------

import logging
import os
import shutil
import subprocess
import sys
import tempfile
import uuid
from collections.abc import Callable, Iterable, Iterator
from functools import partial
from pathlib import Path
from typing import Literal, Optional
from pm.elf import ElfError, runpath, set_runpath
from pm.filesystem import long_root, native, retry_held
from pm.package import DebPackage, InstallError, Package, StatePackage, _probe_reason, probe_base_env
from pm.registry import register
from pm.store import MUSL_TARGETS, Store, current_target, flatten_single_dir
from pm.update import github_release_tags, node_latest_versions, npm_dist_tags, pbs_versions

LOG = logging.getLogger(__name__)
_RUST_TRIPLE = {
    "win32-x64": "x86_64-pc-windows-msvc",
    "win32-arm64": "aarch64-pc-windows-msvc",
    "linux-x64": "x86_64-unknown-linux-gnu",
    "linux-arm64": "aarch64-unknown-linux-gnu",
    "linux-x64-musl": "x86_64-unknown-linux-musl",
    "linux-arm64-musl": "aarch64-unknown-linux-musl",
    "darwin-x64": "x86_64-apple-darwin",
    "darwin-arm64": "aarch64-apple-darwin",
}
_NODE_PLAT = {
    "win32-x64": "win-x64",
    "win32-arm64": "win-arm64",
    "linux-x64": "linux-x64",
    "linux-arm64": "linux-arm64",
    "linux-x64-musl": "linux-x64-musl",
    "linux-arm64-musl": "linux-arm64-musl",
    "darwin-x64": "darwin-x64",
    "darwin-arm64": "darwin-arm64",
}


class BinaryPackage(Package):
    """A downloaded archive exposing one binary. Covers most tools."""

    binary_rel: dict[str, str] = {}
    flatten = True
    probe_version = True
    # argv after the binary for the smoke probe. A package whose binary
    # rejects the GNU double-dash form (ffmpeg's BtbN autobuild) overrides.
    probe_args: list[str] = ["--version"]
    # Run the probe with cwd=binary.parent: dlopen'd backends (llama.cpp's
    # cudart) resolve their shared libraries from the working directory.
    probe_cwd = False

    def _rel(self, target: str) -> Optional[str]:
        win = target.startswith("win32")
        return self.binary_rel.get(target) or self.binary_rel.get(
            "win32" if win else "posix"
        )

    def stage(self, store: Store, staged: Path, version: str, target: str) -> None:
        if self.flatten:
            flatten_single_dir(staged)

    def binary(self, entry: Path, target: str) -> Optional[Path]:
        rel = self._rel(target)
        return entry / rel if rel else None

    def verify(self, entry: Path, target: str) -> str:
        """Check file/architecture evidence for every target, plus a smoke
        probe only on the native target. Never execute cross-staged bytes."""
        binary = self.binary(entry, target)
        if binary is None:
            return "no binary_rel for this target"
        reason = self._binary_reason(binary, entry, target) or self.native_abi_reason(target)
        if reason:
            return reason
        if not self.probe_version or target != current_target():
            return ""
        try:
            proc = subprocess.run(
                [native(binary), *self.probe_args],
                capture_output=True,
                timeout=60,
                cwd=native(binary.parent) if self.probe_cwd else None,
                env=self._probe_env(),
                check=False,
            )
        except OSError as e:
            return f"could not exec {native(binary)} {' '.join(self.probe_args)}: {e}"
        except subprocess.TimeoutExpired:
            return f"{native(binary)} {' '.join(self.probe_args)} timed out after 60s"
        if proc.returncode != 0:
            return _probe_reason(binary, proc)
        return ""

    def _probe_env(self) -> dict:
        """Deps' env composed in: npm's shim is `#!/usr/bin/env node` and
        must find the node it extends on PATH."""
        if not self.deps:
            return probe_base_env()
        from pm.install import env_for

        return env_for(*self.deps, base_env=probe_base_env())


class _BionicDebArm:
    """Shared bionic-arm behavior for the termux tool packages: extract as a
    .deb on the bionic target (DebPackage's hardened ar+tar), as the binary
    package otherwise, and never host-exec-probe a bionic binary (it cannot
    run on the staging host)."""

    def unpack(self, archive: Path, staged: Path, target: str) -> None:
        if target == "linux-arm64-bionic":
            DebPackage.unpack(self, archive, staged, target)
        else:
            BinaryPackage.unpack(self, archive, staged, target)

    def stage(self, store: Store, staged: Path, version: str, target: str) -> None:
        if target != "linux-arm64-bionic":
            BinaryPackage.stage(self, store, staged, version, target)

    def binary(self, entry: Path, target: str) -> Optional[Path]:
        if target == "linux-arm64-bionic":
            # File evidence, not exec: the staged .deb's main binary.
            # Cross-target verify() never probes it; consumers (env PATH,
            # bundle layout) need the real path.
            return entry / self.prefix_rel / self.main_rel(target)
        return BinaryPackage.binary(self, entry, target)

    def verify(self, entry: Path, target: str) -> str:
        # MRO order puts BinaryPackage.verify (exec-probe semantics) ahead of
        # DebPackage.verify (file-evidence semantics); bionic needs the
        # latter -- one dispatch here replaces the per-class copies.
        if target == "linux-arm64-bionic":
            return DebPackage.verify(self, entry, target)
        return BinaryPackage.verify(self, entry, target)


@register
class Uv(_BionicDebArm, BinaryPackage, DebPackage):
    """astral's prebuilt tarballs for glibc/musl/mac/win; the Termux main-repo
    uv .deb for bionic (termux builds uv from source -- no astral bionic
    artifact exists). The bionic arm is a runtime tool on the phone (lazy
    plugin installs) and the wheelhouse's resolver in the build container."""

    name = "uv"
    deps = ("python",)
    internal = True
    on_path = False
    binary_rel = {"win32": "uv.exe", "posix": "uv"}
    # The staged .deb's main binary: DebPackage.verify checks it.
    main_bin_rel = "bin/uv"

    def main_rel(self, target: str) -> str:
        return self.main_bin_rel

    deb_package = "uv"

    def fetch_url(self, version: str, target: str) -> str:
        if target == "linux-arm64-bionic":
            return f"https://packages.termux.dev/apt/termux-main/pool/main/u/uv/uv_{version}_aarch64.deb"
        triple = _RUST_TRIPLE[target]
        ext = "zip" if target.startswith("win32") else "tar.gz"
        return f"https://github.com/astral-sh/uv/releases/download/{version}/uv-{triple}.{ext}"

    def latest_versions(self, target: str, locked=None) -> list[str]:
        return github_release_tags("astral-sh/uv")


# The POSIX interpreter name the pinned Windows Python also answers to (see Python.stage).
WINDOWS_PYTHON3 = "python3.exe"


@register
class Python(_BionicDebArm, BinaryPackage, DebPackage):
    """The pinned interpreter for launchers and every PM-managed uv command.

    Optional when provisioning unrelated tools; required by uv's closure.
    """

    name = "python"
    optional = True
    probe_version = False
    binary_rel = {"win32": "python.exe", "posix": "bin/python3"}
    # The staged .deb's main binary: DebPackage.verify checks it.
    main_bin_rel = "bin/python3.14"

    def main_rel(self, target: str) -> str:
        return self.main_bin_rel

    # termux-main (official termux repo) python deb. It lags python-build-
    # standalone by one patch (3.14.6-1 vs 3.14.7), so the bionic row is a
    # manual pin -- never derived from the node version, and pm update leaves
    # it alone (no bionic resolver).
    deb_package = "python"
    _BIONIC_URL = (
        "https://packages.termux.dev/apt/termux-main/pool/main/p/python/"
        "python_3.14.6-1_aarch64.deb"
    )
    # Termux links its interpreter for the one place Termux installs it: the RUNPATH is
    # $PREFIX/lib, where a phone keeps Termux's own libpython, often another patch release under
    # the same file name. Staged with its own lib folder first, the interpreter loads the
    # libpython it shipped with from wherever the tree sits, so no launcher has to name that
    # folder in LD_LIBRARY_PATH, where every child process inherits it (#158261).
    _BIONIC_RUNPATH = f"$ORIGIN/../lib:/{DebPackage.prefix_rel}/lib"

    def stage(self, store: Store, staged: Path, version: str, target: str) -> None:
        super().stage(store, staged, version, target)
        binary = self.binary(staged, target)
        # Host and target both: signing needs codesign, and a bionic tree staged on a Mac is not ours to sign.
        if binary is not None and sys.platform == "darwin" and target.startswith("darwin"):
            from hermes_cli.macos_signing import sign_managed_python

            sign_managed_python(binary)
        # A .deb without the interpreter is verify()'s finding, not this step's.
        if target == "linux-arm64-bionic" and binary is not None and binary.is_file():
            try:
                set_runpath(binary, self._BIONIC_RUNPATH)
            except ElfError as exc:
                raise InstallError(self.name, f"{self.main_bin_rel} cannot be given its own lib folder: {exc}")
        # python-build-standalone ships the x64 VC runtime (vcruntime140_1.dll)
        # beside ARM64 Windows Python; it cannot load on ARM64 and would fail
        # the arch guard. Drop it HERE, before publish: the tree digest is
        # recorded over the shipped bytes, so a post-publish deletion (as the
        # old bundle-time drop did) makes doctor's re-hash mismatch.
        if target == "win32-arm64":
            retry_held(lambda: (staged / "vcruntime140_1.dll").unlink(missing_ok=True))
        # python-build-standalone's Windows build ships python.exe only, so `python3` (npm and
        # vitest helpers, POSIX-minded scripts) resolves past the activated PATH to the Microsoft
        # Store's App Execution Alias stub, which installs nothing and fails. python.exe is a
        # small launcher of pythonXY.dll that finds its home from its own directory, so a copy
        # under the POSIX name is the same interpreter. Staged before publish, so the recorded
        # tree digest covers it.
        if target.startswith("win32"):
            shutil.copy2(staged / "python.exe", staged / WINDOWS_PYTHON3)

    def verify(self, entry: Path, target: str) -> str:
        reason = super().verify(entry, target)
        if not reason and target == "linux-arm64-bionic":
            # An entry staged before the RUNPATH was rewritten fails here and restages once.
            try:
                found = runpath(self.binary(entry, target))
            except (OSError, ElfError) as exc:
                return f"{self.main_bin_rel} has no readable RUNPATH: {exc}"
            return "" if found == self._BIONIC_RUNPATH else f"{self.main_bin_rel} looks for libpython in {found}"
        if reason or not target.startswith("win32"):
            return reason
        # An entry staged before python3.exe existed fails here, so an explicit install
        # (activation's setup) restages it once; startup's facts check never calls verify.
        alias = entry / WINDOWS_PYTHON3
        try:
            if alias.read_bytes() == (entry / "python.exe").read_bytes():
                return ""
        except OSError:
            return f"{WINDOWS_PYTHON3} is missing beside python.exe"
        return f"{WINDOWS_PYTHON3} differs from python.exe"

    def fetch_url(self, version: str, target: str) -> str:
        if target == "linux-arm64-bionic":
            return self._BIONIC_URL
        # lock version is "<python>+<release tag>", e.g. "3.14.7+20260901"
        pyver, _, tag = version.partition("+")
        if not tag:
            raise InstallError(self.name, f"version {version!r} needs the +<release> tag")
        triple = _RUST_TRIPLE[target]
        return (
            "https://github.com/astral-sh/python-build-standalone/releases/download/"
            f"{tag}/cpython-{pyver}+{tag}-{triple}-install_only.tar.gz"
        )

    def latest_versions(self, target: str, locked=None) -> list[str]:
        # Keep the locked minor line. The advertised asset owns patch and build.
        # Bionic remains a manual pin from a separate supplier.
        if target == "linux-arm64-bionic" or not locked or "+" not in locked:
            return []
        pyver = locked.partition("+")[0]
        minor = ".".join(pyver.split(".")[:2])
        return pbs_versions(minor, _RUST_TRIPLE[target])


def _uv_lock_digest(path: Path) -> bytes:
    """sha256 of uv.lock, cached on (mtime_ns, size) — check() runs at
    every startup and uv.lock is megabyte-class."""
    import hashlib

    stat = path.stat()
    key = (stat.st_mtime_ns, stat.st_size)
    cached = _uv_lock_digest_cache.get(path)
    if cached and cached[0] == key:
        return cached[1]
    digest = hashlib.sha256(path.read_bytes()).digest()
    _uv_lock_digest_cache[path] = (key, digest)
    return digest


_uv_lock_digest_cache: dict[Path, tuple] = {}


def _layout_digest(root: Path) -> bytes:
    """sha256 of the packaging files, which decide how the core project installs beyond its lock
    (uv's default ``cache-keys``). A change that moves packages (a new ``packages.find`` ``where``)
    and leaves uv.lock alone still gets a new environment."""
    import hashlib

    h = hashlib.sha256()
    for name in ("pyproject.toml", "setup.py", "setup.cfg"):
        path = root / name
        h.update(name.encode() + b"\0" + (path.read_bytes() if path.is_file() else b"") + b"\0")
    return h.digest()


def _copy_seed_file(src: str | os.PathLike, dst: str | os.PathLike) -> str | os.PathLike:
    """Copy one payload cache file unless an earlier seed already copied it whole.

    A copy cut short leaves the file in place with too few bytes, so a matching
    size is what counts as done; a finished file is not rewritten.
    """
    try:
        if os.stat(dst).st_size == os.stat(src).st_size:
            return dst
    except FileNotFoundError:
        pass
    # Other profiles share this cache: publish only a complete copy, without
    # truncating the live entry or leaving a failed copy visible to readers.
    fd, staging = tempfile.mkstemp(prefix=".seed-", dir=Path(dst).parent)
    os.close(fd)
    try:
        shutil.copy2(src, staging)
        os.replace(staging, dst)
    finally:
        Path(staging).unlink(missing_ok=True)
    return dst


def _copy_seed_link(src: str | os.PathLike, dst: str | os.PathLike) -> None:
    """Recreate one payload cache symlink, healing a directory left by an older seed.

    uv caches a wheel as a symlink into ``archive-v0/``; following it (the
    ``copytree`` default) leaves a directory where uv later renames its own
    entry into place, which fails with EISDIR. The payload's targets are
    relative, so the target is copied verbatim, never resolved.
    """
    linkto = os.readlink(src)
    dst = Path(dst)
    staging = dst.parent / f".seed-link-{uuid.uuid4().hex}"
    os.symlink(linkto, staging)
    try:
        if dst.is_dir() and not dst.is_symlink():
            # A pre-fix seed copied the link target's contents here; uv cannot replace it.
            shutil.rmtree(dst)
        os.replace(staging, dst)  # atomic: replaces a file or an existing symlink
    finally:
        staging.unlink(missing_ok=True)


def _seed_entry(src: Path, dst: Path, root: Path) -> None:
    """Merge one payload cache entry, preserving uv's link entries.

    ``is_symlink()`` must be tested before ``is_dir()``: ``is_dir()`` follows
    links, and following them is exactly the bug this walker replaced. A link
    out of the cache is an unpacked-wheel file the bundle ships once, in its
    venv; recreated verbatim it would dangle, so its bytes are copied.
    """
    if src.is_symlink() and Path(os.path.realpath(src)).is_relative_to(root):
        _copy_seed_link(src, dst)
    elif src.is_symlink() or not src.is_dir():
        _copy_seed_file(src, dst)
    else:
        _seed_tree(src, dst, root)


def _seed_tree(src: Path, dst: Path, root: Path) -> None:
    """Merge one payload directory of the cache rooted at ``root``."""
    dst.mkdir(parents=True, exist_ok=True)
    for child in src.iterdir():
        _seed_entry(child, dst / child.name, root)


UvCacheScope = Literal["full", "sdists"]
_SEED_MARKER_FULL = ".seeded"
_SEED_MARKER_SDISTS = ".seeded-sdists"
_SEED_MARKERS = frozenset({_SEED_MARKER_FULL, _SEED_MARKER_SDISTS})
_SDIST_NON_POINTER_SUFFIXES = frozenset({
    ".whl", ".lock", ".http", ".msgpack", ".rev", ".json", ".toml", ".txt", ".gitignore", ".git",
})


def uv_cache_path() -> Path:
    """Where the hermes-owned uv cache lives; unlike uv_cache_dir(), never seeds or writes."""
    from hermes_constants import get_default_hermes_root

    return get_default_hermes_root() / "cache" / "uv"


def _write_seed_marker(marker: Path, value: str) -> None:
    """Atomically publish a cache seed marker so concurrent profiles never read a partial token."""
    marker.parent.mkdir(parents=True, exist_ok=True)
    fd, staging = tempfile.mkstemp(prefix=".seed-marker-", dir=marker.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(value)
        os.replace(staging, marker)
    finally:
        Path(staging).unlink(missing_ok=True)


def _read_seed_marker(marker: Path) -> str:
    try:
        return marker.read_text(encoding="utf-8-sig").strip()
    except OSError:
        return ""


class _UnresolvedPointerError(Exception):
    """A pointer-shaped sdist entry whose ``archive-v0`` target the payload cache does not hold."""


def _pointer_text_bucket(name: str, size: int, read: Callable[[], bytes],
                         has_bucket: Callable[[str], bool]) -> str | None:
    """The ``archive-v0`` bucket a uv pointer file's text names, or ``None`` if it is not a pointer.

    The one text rule for both payload formats: a loose ``uv-cache/`` file and a ``uv-cache.hpkg``
    member. Raises ``_UnresolvedPointerError`` for a bucket *has_bucket* rejects.
    """
    if Path(name).suffix.lower() in _SDIST_NON_POINTER_SUFFIXES or not 0 < size <= 256:
        return None
    try:
        text = read().decode("utf-8-sig").strip()
    except (OSError, UnicodeDecodeError):
        return None
    if not text.startswith("archive-v0/"):
        return None
    bucket = text[len("archive-v0/"):]
    if not bucket or "/" in bucket or "\\" in bucket or bucket in (".", "..") or not has_bucket(bucket):
        raise _UnresolvedPointerError(name)
    return bucket


def _sdist_tree_buckets(revisions: Iterable[tuple[int, list[str | None]]]) -> set[str] | None:
    """The ``archive-v0`` buckets one ``sdists-v*`` tree's non-editable revisions reference.

    Each revision is its wheel count and each entry's bucket (``None`` for a non-pointer). A
    revision holding wheels must name one bucket per wheel, and a tree holding files must hold a
    wheel revision. Returns ``None`` when the layout is unrecognized or a pointer cannot be
    resolved, so the caller falls back to a full merge instead of risking a compiler-free source
    build. Both payload formats judge each tree with this rule.
    """
    buckets: set[str] = set()
    saw_revision = saw_whl_revision = False
    try:
        for whl_count, pointers in revisions:
            saw_revision = True
            found = {bucket for bucket in pointers if bucket is not None}
            if whl_count:
                saw_whl_revision = True
                if len(found) != whl_count:
                    return None
            buckets |= found
    except _UnresolvedPointerError:
        return None
    if saw_revision and not saw_whl_revision:
        return None
    return buckets


def _parse_archive_pointer(path: Path, payload_cache: Path, root: Path) -> str | None:
    """The validated ``archive-v0`` bucket name *path* references, or ``None`` if it is not a pointer.

    Raises ``_UnresolvedPointerError`` when a pointer-shaped entry cannot resolve inside
    *payload_cache*: seeding it would publish a pointer to nothing.
    """
    archive_root = root / "archive-v0"
    if path.is_symlink():
        target = Path(os.path.realpath(path))
        if target.parent == archive_root and target.is_dir():
            return target.name
        if "archive-v0" in Path(os.readlink(path)).parts:
            raise _UnresolvedPointerError(path)
        return None
    if not path.is_file():
        return None
    try:
        size = path.stat().st_size
    except OSError:
        return None
    return _pointer_text_bucket(path.name, size, path.read_bytes,
                                lambda bucket: (payload_cache / "archive-v0" / bucket).is_dir())


def _sdist_dir_revisions(sdist_dir: Path, payload_cache: Path,
                         root: Path) -> Iterator[tuple[int, list[str | None]]]:
    """Each non-editable revision directory under one loose ``sdists-v*`` dir, for ``_sdist_tree_buckets``."""
    for child in sdist_dir.iterdir():
        if child.name == "editable" or not child.is_dir():
            continue
        for dirpath, dirnames, filenames in os.walk(child):
            current = Path(dirpath)
            candidates = [*filenames, *(name for name in dirnames if (current / name).is_symlink())]
            if candidates:
                yield (sum(name.endswith(".whl") for name in filenames),
                       [_parse_archive_pointer(current / name, payload_cache, root) for name in candidates])


def _plan_sdist_seed(payload_cache: Path) -> tuple[list[str], list[Path]] | None:
    """Plan a selective seed covering bundled sdist builds, git checkouts, interpreter metadata,
    and root files.

    Returns ``(archive_buckets, relative_entries)`` where ``archive_buckets`` must be published
    under ``archive-v0/`` before ``relative_entries``, or ``None`` if the layout is unrecognized
    and the caller should fall back to a full merge.
    """
    root = Path(os.path.realpath(payload_cache))
    buckets: set[str] = set()
    entries: list[Path] = []
    for entry in sorted(payload_cache.iterdir(), key=lambda item: item.name):
        name = entry.name
        if name in _SEED_MARKERS:
            continue
        if name.startswith("sdists-v") and entry.is_dir() and not entry.is_symlink():
            found = _sdist_tree_buckets(_sdist_dir_revisions(entry, payload_cache, root))
            if found is None:
                return None
            buckets.update(found)
            for child in sorted(entry.iterdir(), key=lambda item: item.name):
                if child.name == "editable":
                    continue
                entries.append(Path(name) / child.name)
        elif (
            (name.startswith(("git-v", "interpreter-v")) and entry.is_dir() and not entry.is_symlink())
            or entry.is_symlink()
            or not entry.is_dir()
        ):
            entries.append(Path(name))
    return sorted(buckets), entries


UV_CACHE_ARCHIVE_NAME = "uv-cache.hpkg"


def _payload_uv_cache() -> tuple[Path | None, bool]:
    """Return ``(payload_cache_path, is_archive)`` for a sealed payload, or ``(None, False)``."""
    from pm.paths import store_root

    payload_root = store_root().parent
    archive = long_root(payload_root / UV_CACHE_ARCHIVE_NAME)
    if archive.is_file():
        return archive, True
    directory = long_root(payload_root / "uv-cache")
    if directory.is_dir():
        return directory, False
    return None, False


def _safe_archive_member_parts(filename: str) -> tuple[str, ...]:
    """Validate and split one ``uv-cache.hpkg`` member path; reject escapes and drive prefixes."""
    normalized = filename.replace("\\", "/")
    if not normalized or normalized.startswith("/"):
        raise OSError(f"unsafe uv-cache archive member: {filename!r}")
    parts = tuple(part for part in normalized.split("/") if part)
    if not parts or any(part in (".", "..") or ":" in part for part in parts):
        raise OSError(f"unsafe uv-cache archive member: {filename!r}")
    return parts


def _extract_seed_member(archive, info, dst: Path) -> Path:
    """Atomically extract one member from ``uv-cache.hpkg`` unless already complete on disk."""
    try:
        if os.stat(dst).st_size == info.file_size:
            return dst
    except FileNotFoundError:
        pass
    dst.parent.mkdir(parents=True, exist_ok=True)
    fd, staging = tempfile.mkstemp(prefix=".seed-", dir=dst.parent)
    os.close(fd)
    try:
        with archive.open(info, "r") as src, open(staging, "wb") as out:
            shutil.copyfileobj(src, out, length=1024 * 1024)
        os.replace(staging, dst)
    finally:
        Path(staging).unlink(missing_ok=True)
    return dst


def _archive_sdist_revisions(archive, revisions: dict[tuple[str, ...], list],
                             present_buckets: set[str]) -> Iterator[tuple[int, list[str | None]]]:
    """Each revision directory of one archived ``sdists-v*`` tree (``(name, ZipInfo)`` entries),
    for ``_sdist_tree_buckets``."""
    for entries in revisions.values():
        yield (sum(name.endswith(".whl") for name, _ in entries),
               [_pointer_text_bucket(name, info.file_size, partial(archive.read, info), present_buckets.__contains__)
                for name, info in entries])


def _plan_sdist_archive_seed(archive, members: list[tuple[tuple[str, ...], object]]) -> tuple[list[tuple[tuple[str, ...], object]], list[tuple[tuple[str, ...], object]]] | None:
    """Plan selective ``scope="sdists"`` extraction directly from ``uv-cache.hpkg``.

    The rules are ``_plan_sdist_seed``'s: each ``sdists-v*`` tree is judged on its own by
    ``_sdist_tree_buckets``, and every pointer by ``_pointer_text_bucket``.
    """
    present_buckets = {parts[1] for parts, _ in members if len(parts) >= 3 and parts[0] == "archive-v0"}
    trees: dict[str, dict[tuple[str, ...], list[tuple[str, object]]]] = {}
    for parts, info in members:
        if len(parts) >= 3 and parts[0].startswith("sdists-v") and parts[1] != "editable":
            trees.setdefault(parts[0], {}).setdefault(parts[:-1], []).append((parts[-1], info))

    referenced_buckets: set[str] = set()
    for revisions in trees.values():
        found = _sdist_tree_buckets(_archive_sdist_revisions(archive, revisions, present_buckets))
        if found is None:
            return None
        referenced_buckets |= found

    bucket_members: list[tuple[tuple[str, ...], object]] = []
    other_members: list[tuple[tuple[str, ...], object]] = []
    for parts, info in members:
        top = parts[0]
        if len(parts) == 1 and top in _SEED_MARKERS:
            continue
        if top == "archive-v0" and len(parts) >= 3 and parts[1] in referenced_buckets:
            bucket_members.append((parts, info))
        elif (
            (top.startswith("sdists-v") and (len(parts) < 2 or parts[1] != "editable"))
            or top.startswith(("git-v", "interpreter-v"))
            or len(parts) == 1
        ):
            other_members.append((parts, info))
    return bucket_members, other_members


def _validated_archive_members(archive) -> list[tuple[tuple[str, ...], object]]:
    members: list[tuple[tuple[str, ...], object]] = []
    for info in archive.infolist():
        if info.is_dir():
            continue
        parts = _safe_archive_member_parts(info.filename)
        if len(parts) == 1 and parts[0] in _SEED_MARKERS:
            continue
        members.append((parts, info))
    members.sort(key=lambda item: (item[0][0] != "archive-v0", item[0]))
    return members


def _extract_archive_members(archive, members: list[tuple[tuple[str, ...], object]], seeded: Path) -> None:
    for parts, info in members:
        _extract_seed_member(archive, info, seeded.joinpath(*parts))


def _uv_cache_seed(scope: UvCacheScope = "full") -> tuple[Path, str, Path | None, bool]:
    """The marker, the seed token still to merge ("" once merged), payload path, and archive flag."""
    from pm.paths import repo_root

    machine_cache = uv_cache_path()
    full_marker = machine_cache / _SEED_MARKER_FULL
    # The marker names the lock whose payload was merged. An update ships a new payload cache for
    # a new lock; a bare "done" marker skipped it forever, so plugin rebuilds fetched the new pins
    # from the network (and built sdists where the index has no wheel for the target).
    lock = repo_root() / "uv.lock"
    lock_digest = _uv_lock_digest(lock).hex() if lock.is_file() else "1"
    # The marker also records whether a payload cache was present. An image without one still
    # writes the marker for its lock, and a later image with the same lock must still merge its
    # seed. Do not drop the suffix: the lock alone cannot tell those two images apart.
    payload_cache, is_archive = _payload_uv_cache()
    has_payload = payload_cache is not None
    full_seed = lock_digest
    if has_payload:
        # The suffix names the seed's format/copy semantics: ``payload2`` for loose directories
        # (recreating symlinks), ``hpkg1`` for Windows ZIP_STORED ``uv-cache.hpkg`` archives.
        full_seed += "+hpkg1" if is_archive else "+payload2"
    full_current = _read_seed_marker(full_marker) == full_seed
    if scope == "full":
        return full_marker, ("" if full_current else full_seed), payload_cache, is_archive
    if full_current or not has_payload:
        return full_marker, "", payload_cache, is_archive
    sdist_marker = machine_cache / _SEED_MARKER_SDISTS
    sdist_seed = lock_digest + ("+sdists-hpkg1" if is_archive else "+sdists1")
    sdist_current = _read_seed_marker(sdist_marker) == sdist_seed
    return sdist_marker, ("" if sdist_current else sdist_seed), payload_cache, is_archive


def uv_cache_full_seed_pending() -> bool:
    """True when a shipped payload cache has not yet completed a full merge for the current lock."""
    _, pending, payload_cache, _ = _uv_cache_seed("full")
    return bool(pending and payload_cache is not None)


def _merge_full_payload_cache(payload_cache: Path, seeded: Path, root: Path) -> None:
    """Merge the full payload cache, publishing ``archive-v0/`` before wheel links/pointers."""
    for entry in sorted(payload_cache.iterdir(), key=lambda entry: entry.name != "archive-v0"):
        if entry.name in _SEED_MARKERS:
            continue
        # Merge into whatever an earlier failed or killed seed left: skipping
        # an existing directory would record that partial copy as complete.
        _seed_entry(entry, seeded / entry.name, root)


def _merge_sdist_payload_cache(payload_cache: Path, seeded: Path, root: Path,
                               buckets: list[str], entries: list[Path]) -> None:
    """Merge planned sdist entries, publishing referenced ``archive-v0/`` buckets first."""
    if buckets:
        (seeded / "archive-v0").mkdir(parents=True, exist_ok=True)
        for bucket in buckets:
            _seed_entry(payload_cache / "archive-v0" / bucket, seeded / "archive-v0" / bucket, root)
    for rel in entries:
        target = seeded / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        _seed_entry(payload_cache / rel, target, root)


def _seed_payload_cache_archive(payload_cache: Path, seeded: Path, scope: UvCacheScope,
                                marker: Path, seed: str) -> tuple[Path, str]:
    """Merge a Windows ``uv-cache.hpkg`` archive; return the marker/token to record."""
    import zipfile

    with zipfile.ZipFile(payload_cache, "r") as archive:
        members = _validated_archive_members(archive)
        if scope == "sdists":
            plan = _plan_sdist_archive_seed(archive, members)
            if plan is None:
                LOG.warning("uv cache sdist layout unrecognized; falling back to full payload seed")
                marker, seed, _, _ = _uv_cache_seed("full")
                if seed:
                    _extract_archive_members(archive, members, seeded)
                return marker, seed
            bucket_members, other_members = plan
            _extract_archive_members(archive, bucket_members, seeded)
            _extract_archive_members(archive, other_members, seeded)
            return marker, seed
        _extract_archive_members(archive, members, seeded)
        return marker, seed


def _seed_payload_cache_dir(payload_cache: Path, seeded: Path, scope: UvCacheScope,
                            marker: Path, seed: str) -> tuple[Path, str]:
    """Merge a loose ``uv-cache/`` directory; return the marker/token to record."""
    root = Path(os.path.realpath(payload_cache))
    if scope == "sdists":
        plan = _plan_sdist_seed(payload_cache)
        if plan is None:
            LOG.warning("uv cache sdist layout unrecognized; falling back to full payload seed")
            marker, seed, _, _ = _uv_cache_seed("full")
            if seed:
                _merge_full_payload_cache(payload_cache, seeded, root)
            return marker, seed
        _merge_sdist_payload_cache(payload_cache, seeded, root, *plan)
        return marker, seed
    _merge_full_payload_cache(payload_cache, seeded, root)
    return marker, seed


def uv_cache_dir(*, scope: UvCacheScope = "full") -> Path:
    """The hermes-owned uv cache: machine-scoped and shared (keyed by
    content — two profiles reuse one cache), anchored to the DEFAULT
    hermes root like partials_root(). A bundle ships a seeded copy at
    the payload root (uv-cache/ on POSIX, uv-cache.hpkg on Windows); the
    first call under each uv.lock merges it into the writable machine
    cache (the read-only payload can't serve uv's working cache).
    ``scope="sdists"`` merges only source-built sdist entries and their
    referenced archive buckets (falling back to a full merge if the
    layout is unrecognized) so online Windows syncs avoid copying ~35k
    unpacked wheel files under real-time AV while keeping prebuilt
    native sdists available. uv's default cache location is
    per-user/platform-opinionated and never used by pm."""
    import zipfile

    machine_cache = uv_cache_path()
    marker, seed, payload_cache, is_archive = _uv_cache_seed(scope)
    if not seed:
        return machine_cache
    # Seed from a shipped bundle cache when present (payload root =
    # store_root().parent on a sealed install). Record completion ONLY after a clean copy: a
    # partial seed that marked itself done would never be retried, and every later offline
    # sync that needs the missing entries fails closed.
    try:
        # uv's cache trees run deep; both roots get the long spelling so
        # the copy is not cut at MAX_PATH. The returned path stays ordinary.
        if payload_cache is not None:
            seeded = long_root(machine_cache)
            seeded.mkdir(parents=True, exist_ok=True)
            seeder = _seed_payload_cache_archive if is_archive else _seed_payload_cache_dir
            marker, seed = seeder(payload_cache, seeded, scope, marker, seed)
    except (OSError, zipfile.BadZipFile) as exc:
        LOG.warning("uv cache seed incomplete, retrying on the next install: %s", exc)
    else:
        if seed:
            try:
                _write_seed_marker(marker, seed)
            except OSError:
                pass
    return machine_cache


@register
class Nodejs(_BionicDebArm, BinaryPackage, DebPackage):
    """nodejs.org tarballs for glibc/mac/win, unofficial-builds for musl;
    the Termux main-repo nodejs .deb for bionic (same major line, termux-built)."""

    name = "node"
    binary_rel = {"win32": "node.exe", "posix": "bin/node"}
    # The staged .deb's main binary: DebPackage.verify checks it.
    main_bin_rel = "bin/node"

    def main_rel(self, target: str) -> str:
        return self.main_bin_rel

    deb_package = "nodejs"

    def fetch_url(self, version: str, target: str) -> str:
        if target == "linux-arm64-bionic":
            # termux's deb carries a -1 revision after the upstream version
            return f"https://packages.termux.dev/apt/termux-main/pool/main/n/nodejs/nodejs_{version}-1_aarch64.deb"
        plat = _NODE_PLAT[target]
        ext = "zip" if target.startswith("win32") else "tar.xz"
        base = (
            "https://unofficial-builds.nodejs.org/download/release"
            if target in MUSL_TARGETS
            else "https://nodejs.org/dist"
        )
        return f"{base}/v{version}/node-v{version}-{plat}.{ext}"

    def latest_versions(self, target: str, locked=None) -> list[str]:
        # Keep one Node version across targets. If unofficial musl publication
        # lags nodejs.org, the later artifact pin/download fails before the
        # lockfile is written rather than selecting glibc bytes on musl.
        return node_latest_versions()

    def repair_staged_verification(self, entry: Path, target: str, reason: str) -> tuple[str, str]:
        """Repair the host library needed by official Linux Node, then re-probe.

        Keep this out of verify(): doctor/status checks call verify and must
        never gain permission to install host packages.
        """
        if target != current_target() or not target.startswith("linux") or "libatomic.so.1" not in reason:
            return reason, ""
        from pm.libatomic import try_install_libatomic

        installed, remedy = try_install_libatomic()
        if not installed:
            return reason, remedy
        retried = self.verify(entry, target)
        if "libatomic.so.1" in retried:
            return retried, "the libatomic package installed, but Node still cannot load libatomic.so.1; check the loader path"
        return retried, ""


def npm_env(cache_dir: Path, base_env: Optional[dict] = None) -> dict[str, str]:
    """Keep ambient Node and npm options out of PM's child process."""
    env = {
        key: value
        for key, value in (os.environ if base_env is None else base_env).items()
        if not key.lower().startswith("npm_config_")
        and key.upper() not in ("NODE_OPTIONS", "NODE_PATH", "NODE_ENV")
    }
    env["npm_config_cache"] = str(cache_dir)
    return env


def npm_global_root(prefix: Path, target: str) -> Path:
    """The global root npm installs into under ``--prefix``. npm resolves this path
    while building the ideal tree, before reify creates anything, so it has to
    exist when the self-install starts (npm >= 11.19 realpaths it and exits ENOENT
    lstat <prefix>/lib on a bare prefix tree)."""
    return prefix / "node_modules" if target.startswith("win32") else prefix / "lib" / "node_modules"


@register
class Npm(BinaryPackage):
    name = "npm"
    deps = ("node",)
    binary_rel = {"win32": "npm.cmd", "posix": "bin/npm"}
    flatten = False
    probe_version = False
    url = "https://registry.npmjs.org/npm/-/npm-{version}.tgz"

    def unpack(self, archive: Path, staged: Path, target: str) -> None:
        """npm installs itself using the node it extends: a plain unpack
        resolves the cli from dirname(process.execPath) and finds node's
        bundled npm instead. --offline pins the bytes to the verified
        tarball; --ignore-scripts + a sanitized env keep user npm/node
        config out of the staging."""
        if target == "linux-arm64-bionic":
            from pm.store import extract

            unpacked = staged / ".unpacked"
            extract(archive, unpacked)
            package = unpacked / "package"
            lib = staged / "lib/node_modules/npm"
            lib.parent.mkdir(parents=True, exist_ok=True)
            package.rename(lib)
            unpacked.rmdir()
            bindir = staged / "bin"
            bindir.mkdir()
            for name in ("npm", "npx"):
                wrapper = bindir / name
                wrapper.write_text(
                    "#!/data/data/com.termux/files/usr/bin/sh\n"
                    'here="$(cd "$(dirname "$0")" && pwd)"\n'
                    f'exec node "$here/../lib/node_modules/npm/bin/{name}-cli.js" "$@"\n',
                    encoding="utf-8",
                )
                wrapper.chmod(0o755)
            return
        from pm.install import _installed_location, _lockfile
        from pm.registry import get_package

        node = get_package("node")
        location = _installed_location(node, _lockfile(), target)
        if location is None:
            raise InstallError(self.name, "npm extends node, which is not installed")
        facts, store = location
        node_fact = facts.get("node")
        if node_fact is None:
            raise InstallError(self.name, "npm extends node, which is not installed")
        node_bin = node.binary(store.entry(node_fact["entry"]), target)
        if node_bin is None or not node_bin.is_file():
            raise InstallError(self.name, "node's entry is missing its binary")
        win = target.startswith("win32")
        bundled_cli = (
            node_bin.parent / "node_modules" / "npm" / "bin" / "npm-cli.js"
            if win
            else node_bin.parent.parent / "lib" / "node_modules" / "npm" / "bin" / "npm-cli.js"
        )
        if not bundled_cli.is_file():
            raise InstallError(self.name, "node's entry is missing its bundled npm-cli.js")

        staged.mkdir(parents=True, exist_ok=True)
        npm_global_root(staged, target).mkdir(parents=True, exist_ok=True)
        # npm caches the tarball it installs. The archive's directory is the
        # store's download entry, which must hold only the archive: a cache
        # there turns its removal into a tree delete that fails on Windows
        # while Defender still holds the fresh copy (WinError 145). Cleanup
        # of this throwaway cache must never fail the install.
        with tempfile.TemporaryDirectory(prefix="hermes-npm-cache-", ignore_cleanup_errors=True) as cache:
            proc = subprocess.run(
                [
                    native(node_bin), native(bundled_cli), "install", "--global",
                    "--prefix", native(staged), "--offline", "--ignore-scripts",
                    "--no-audit", "--no-fund", native(archive),
                ],
                capture_output=True,
                text=True,
                timeout=900,
                env=npm_env(Path(cache)),
                check=False,
            )
        if proc.returncode != 0:
            raise InstallError(
                self.name, f"self-install exited {proc.returncode}: {proc.stderr[-400:]}"
            )

    def latest_versions(self, target: str, locked=None) -> list[str]:
        latest = npm_dist_tags("npm").get("latest")
        return [latest] if latest else []


# The pinned git artifact is a self-extracting 7z: only hosts where PE images
# execute can stage it (tests patch this flag).
_HOST_IS_WINDOWS = os.name == "nt"


@register
class Git(BinaryPackage):
    """Windows only: Git for Windows carries the bash.exe contract. POSIX
    uses the system git - a deliberate gap, not an oversight. The pin is the
    PortableGit self-extracting 7z: it carries its own extractor (stock
    Windows 10 tar.exe has no bzip2), shows a progress window (-y only drops
    prompts), and runs the vendor post-install, so the staged tree is
    post-install output."""

    name = "git"
    optional = True
    binary_rel = {"win32": "cmd/git.exe"}
    flatten = False
    gaps = {
        "linux-x64": "POSIX uses system git by choice",
        "linux-arm64": "POSIX uses system git by choice",
        "linux-x64-musl": "POSIX uses system git by choice",
        "linux-arm64-musl": "POSIX uses system git by choice",
        "darwin-x64": "POSIX uses system git by choice",
        "darwin-arm64": "POSIX uses system git by choice",
    }

    def fetch_url(self, version: str, target: str) -> str:
        tag, build = version.split("+")
        arch = "arm64" if target.endswith("arm64") else "64-bit"
        # Git for Windows drops the revision from the artifact name on the
        # first build of a tag (PortableGit-2.56.0, not 2.56.0.1); the
        # release directory keeps it (v2.56.0.windows.1).
        file_rev = "" if build == "1" else f".{build}"
        return (
            f"https://github.com/git-for-windows/git/releases/download/"
            f"v{tag}.windows.{build}/PortableGit-{tag}{file_rev}-{arch}.7z.exe"
        )

    def latest_versions(self, target: str, locked=None) -> list[str]:
        # Tag is v2.53.0.windows.3; the lock version is 2.53.0+3.
        out = []
        for tag in github_release_tags("git-for-windows/git", strip_prefix="v"):
            if ".windows." in tag:
                base, _, build = tag.partition(".windows.")
                out.append(f"{base}+{build}")
        return out

    def unpack(self, archive: Path, staged: Path, target: str) -> None:
        if not _HOST_IS_WINDOWS:
            raise InstallError(
                self.name,
                "the pinned artifact is a PortableGit self-extracting 7z, which "
                "only runs on Windows",
                "stage win32 git on a Windows host; POSIX hosts use the system git",
            )
        shutil.rmtree(staged, ignore_errors=True)
        staged.mkdir(parents=True)
        # Execute a scratch copy, never the cached fetch-<sha> bytes: an executed
        # PE can stay handle-held (on-execute AV scan, the RunProgram children)
        # past pm's download-cleanup retry and fail the install (WinError 32).
        with tempfile.TemporaryDirectory(
            prefix=".sfx-", dir=staged.parent, ignore_cleanup_errors=True
        ) as work:
            exe = Path(work) / archive.name
            shutil.copy2(archive, exe)
            # No pipes: RunProgram children would inherit them and hold run()
            # open past the stub's exit. Under -y the stub prints nothing anyway.
            try:
                proc = subprocess.run(
                    [native(exe), f"-o{native(staged)}", "-y"],
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                    timeout=600,
                    check=False,
                )
            except subprocess.TimeoutExpired:
                raise InstallError(
                    self.name, "PortableGit self-extractor did not finish in 600 s"
                ) from None
        if proc.returncode:
            raise InstallError(
                self.name,
                f"PortableGit self-extractor exited {proc.returncode} (it reports "
                "nothing under -y; usual causes: disk full, path-length limit, "
                "antivirus lock)",
            )

    def env(self, entry: Path, target: str) -> dict:
        return {"PATH": [str(entry / "cmd"), str(entry / "usr" / "bin")]}


def _github_release_digests(repo: str, tag: str) -> dict[str, str]:
    from pm.update import _get_json

    cached = _release_digest_cache.get((repo, tag))
    if cached is not None:
        return cached
    url = f"https://api.github.com/repos/{repo}/releases/tags/{tag}"
    try:
        release = _get_json(url)
    except Exception:
        return {}
    digests = {}
    for asset in release.get("assets", []):
        digest = (asset.get("digest") or "").partition("sha256:")[2]
        if digest:
            digests[asset["name"]] = digest
    _release_digest_cache[(repo, tag)] = digests
    return digests


_release_digest_cache: dict[tuple, dict] = {}

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
