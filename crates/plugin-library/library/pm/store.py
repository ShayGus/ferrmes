# Copied from Hermes Agent v1.0.8, file pm/store.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Machine-wide byte store: download, verify, extract, publish atomically."""

from __future__ import annotations

import os
import platform
import stat
import struct
import sys
from pathlib import Path
from pm.filesystem import is_junction

# Inert desktop metadata that must never decide a package's layout or digest.
JUNK_NAMES = frozenset({".DS_Store", "Thumbs.db", "desktop.ini", ".localized"})
ALL_TARGETS = (
    "win32-x64",
    "win32-arm64",
    "linux-x64",
    "linux-arm64",
    "linux-x64-musl",
    "linux-arm64-musl",
    "linux-arm64-bionic",
    "darwin-x64",
    "darwin-arm64",
)


def _native_machine() -> str:
    """Native host arch; PM also runs alone before the app is importable."""
    try:
        from hermes_platform.host.facts import native_arch
    except ModuleNotFoundError as exc:
        if exc.name != "hermes_platform" and not "hermes_platform".startswith(f"{exc.name}."):
            raise
    else:
        return native_arch()

    # Bootstrap's independent PM runtime contains only pm/, not the app.
    # Consult the OS for translated processes rather than trusting Python's
    # process architecture (Rosetta and WOW64 both report the wrong target).
    if sys.platform == "darwin" and platform.machine().lower() in ("x86_64", "amd64"):
        try:
            import ctypes

            value = ctypes.c_int()
            size = ctypes.c_size_t(ctypes.sizeof(value))
            if ctypes.CDLL(None).sysctlbyname(b"sysctl.proc_translated", ctypes.byref(value),
                                              ctypes.byref(size), None, 0) == 0 and value.value == 1:
                return "arm64"
        except (AttributeError, OSError):
            pass
    if sys.platform == "win32":
        try:
            import ctypes
            from ctypes import wintypes

            kernel = ctypes.WinDLL("kernel32", use_last_error=True)
            kernel.GetCurrentProcess.restype = wintypes.HANDLE
            kernel.IsWow64Process2.argtypes = [wintypes.HANDLE, ctypes.POINTER(ctypes.c_ushort),
                                                ctypes.POINTER(ctypes.c_ushort)]
            kernel.IsWow64Process2.restype = wintypes.BOOL
            process, native = ctypes.c_ushort(), ctypes.c_ushort()
            if kernel.IsWow64Process2(kernel.GetCurrentProcess(), ctypes.byref(process), ctypes.byref(native)):
                if native.value == 0xAA64:
                    return "arm64"
                if native.value == 0x8664:
                    return "x86_64"
        except (AttributeError, OSError):
            pass
        wow = os.environ.get("PROCESSOR_ARCHITEW6432", "").lower()
        if wow in ("arm64", "amd64"):
            return wow
    return platform.machine().lower()


def _is_bionic_libc() -> bool:
    """True on Android/bionic userlands (Termux and friends).

    The libc flavor is part of the target triple, not a platform runtime
    branch: a linux-arm64 glibc artifact cannot exec under bionic and vice
    versa, so the resolver must pick the right row of the lock table. This
    is the ONE place hermes probes for bionic; nothing downstream of
    current_target() needs to know how it was decided.
    """
    if sys.platform == "android":
        return True
    # Termux's pre-3.13 interpreter reports Linux but records its Android
    # build target in sysconfig. This also works in a container without
    # the phone's /system mount or a recognizable string in libc's header.
    import sysconfig

    return bool(sysconfig.get_config_var("ANDROID_API_LEVEL"))


def _elf_loader_is_musl(binary: Path) -> bool | None:
    """Read PT_INTERP directly: PIEs can store it far beyond the ELF header."""
    try:
        with binary.resolve().open("rb") as handle:
            ident = handle.read(16)
            if ident[:4] != b"\x7fELF":
                return None
            endian = {1: "<", 2: ">"}[ident[5]]
            header_format, program_format, offset_index, size_index = {
                1: ("HHIIIIIHHHHHH", "IIIIIIII", 1, 4),
                2: ("HHIQQQIHHHHHH", "IIQQQQQQ", 2, 5),
            }[ident[4]]
            header_struct = struct.Struct(endian + header_format)
            header = header_struct.unpack(handle.read(header_struct.size))
            program_struct = struct.Struct(endian + program_format)
            file_size = os.fstat(handle.fileno()).st_size
            table_offset, entry_size, count = header[4], header[8], header[9]
            if entry_size < program_struct.size or table_offset + entry_size * count > file_size:
                return None
            for index in range(count):
                handle.seek(table_offset + index * entry_size)
                program = program_struct.unpack(handle.read(program_struct.size))
                if program[0] == 3:  # PT_INTERP
                    offset, size = program[offset_index], program[size_index]
                    if offset + size > file_size:
                        return None
                    handle.seek(offset)
                    loader = handle.read(size).rstrip(b"\0")
                    if b"ld-musl-" in loader:
                        return True
                    if b"ld-linux" in loader:
                        return False
                    return None
    except (OSError, IndexError, KeyError, struct.error):
        return None
    return None


def _native_linux_uses_musl() -> bool | None:
    """libc of the native userland, independent of the Python bootstrap."""
    for candidate in (Path("/bin/sh"), Path("/bin/ls")):
        verdict = _elf_loader_is_musl(candidate)
        if verdict is not None:
            return verdict
    return None


def _is_musl_libc() -> bool:
    """True on native Linux musl userlands (Alpine, Void-musl, etc.).

    libc is part of PM's artifact identity. The native userland takes
    precedence over a bootstrap Python built for a different libc.
    Python build metadata breaks ties when native binaries cannot be inspected;
    a musl loader on disk alone is the last resort because glibc hosts may
    install musl as a secondary toolchain.
    """
    native = _native_linux_uses_musl()
    if native is not None:
        return native

    import sysconfig

    for key in ("HOST_GNU_TYPE", "MULTIARCH"):
        value = str(sysconfig.get_config_var(key) or "").lower()
        if "musl" in value:
            return True
    return any(Path("/lib").glob("ld-musl-*.so.1"))


def current_target() -> str:
    machine = _native_machine()
    if machine in ("arm64", "aarch64"):
        arch = "arm64"
    elif machine in ("x86_64", "amd64", "x64"):
        arch = "x64"
    else:
        raise RuntimeError(f"unsupported architecture: {platform.machine()}")
    if sys.platform.startswith("win"):
        return f"win32-{arch}"
    if sys.platform == "darwin":
        return f"darwin-{arch}"
    if _is_bionic_libc():
        return f"linux-{arch}-bionic"
    if _is_musl_libc():
        return f"linux-{arch}-musl"
    return f"linux-{arch}"


def hash_url(url: str) -> str:
    """sha256 of a url's content, streamed. `pm lock` uses this to pin."""
    import hashlib
    import http.client
    import urllib.request

    from pm.downloader import _OPENER, _UA
    from pm.network import retry_network

    def request():
        digest = hashlib.sha256()
        size = 0
        with _OPENER.open(
            urllib.request.Request(url, headers=_UA), timeout=600
        ) as resp:
            declared = int(resp.headers.get("Content-Length") or 0)
            for block in iter(lambda: resp.read(1024 * 1024), b""):
                digest.update(block)
                size += len(block)
            if size < declared:
                raise http.client.IncompleteRead(b"", declared - size)
        return digest.hexdigest()

    return retry_network(request)


def _is_os_metadata(path: Path) -> bool:
    """Only inert regular metadata files are excluded, never links or directories.

    A directory or executable that happens to carry one of these names is
    payload, not metadata: skipping it would hide real package bytes and let a
    tree digest change under a caller that only added a .DS_Store.
    """
    if path.name not in JUNK_NAMES and not path.name.startswith("._"):
        return False
    mode = path.lstat().st_mode
    return stat.S_ISREG(mode) and not mode & 0o111


def tree_digest(root: Path) -> str:
    return _tree_digest(root, skip_metadata=True)


def _tree_digest(root: Path, *, skip_metadata: bool) -> str:
    """Deterministic sha256 over a directory tree: walk every file, sort
    by posix relpath, hash `relpath\\0<content>` per entry. No mtimes, no
    mode bits. Symlinks contribute their LINK TARGET TEXT (os.readlink),
    not the target's bytes — the link is the data. Directory symlinks and
    junctions are not followed.

    ``__pycache__`` directories are skipped: CPython writes .pyc caches
    into them the first time the staged interpreter runs (uv venv/uv sync
    in a bundle build; first boot of a shipped app), so they are runtime
    state, not package bytes — the digest is over what pm published."""
    import hashlib

    files: list[tuple[str, Path]] = []
    for dirpath, dirnames, filenames in os.walk(root):
        descend = []
        for name in sorted(dirnames):
            path = Path(dirpath) / name
            if path.is_symlink() or is_junction(path):
                files.append((path.relative_to(root).as_posix(), path))
            elif name != "__pycache__":
                descend.append(name)
        dirnames[:] = descend
        for fname in filenames:
            path = Path(dirpath) / fname
            if skip_metadata and _is_os_metadata(path):
                continue
            files.append((path.relative_to(root).as_posix(), path))
    files.sort(key=lambda item: item[0])

    digest = hashlib.sha256()
    for rel, path in files:
        digest.update(rel.encode("utf-8"))
        digest.update(b"\0")
        if path.is_symlink() or is_junction(path):
            digest.update(os.readlink(path).encode("utf-8"))
        else:
            with open(path, "rb") as f:
                for block in iter(lambda: f.read(1024 * 1024), b""):
                    digest.update(block)
    return digest.hexdigest()

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
