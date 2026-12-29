# Copied from Hermes Agent v1.0.8, file hermes_platform/resolver/windows_package.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Where a Windows app package (MSIX) lives, and the app execution aliases that start it.

Windows runs files under ``WindowsApps`` only for processes that carry the package's identity: the
app itself and everything it starts. Task Scheduler and Explorer start a sign-in launcher without
that identity, so a launcher there must start the package through one of its app execution
aliases, which Windows activates inside the package (#154335).

Paths are Windows paths, handled with ``ntpath`` so the rules are the same on every host. The
caller passes the environment it means (including the console's ``PATH`` and ``PATHEXT``).
"""

from __future__ import annotations

from collections.abc import Mapping
import ntpath
import os
import sys

# <Name>_<Version>_<Architecture>_<ResourceId>_<PublisherId>; only the resource id may be empty.
_FULL_NAME_FIELDS = 5


def _plain(path: str) -> str:
    """``path`` normalized without its ``\\\\?\\`` / ``\\\\.\\`` prefix (``\\\\?\\UNC\\`` names a share):
    the same file, spelled the way the package roots are."""
    path = path.replace("/", "\\")
    for prefix, plain in (("\\\\?\\unc\\", "\\\\"), ("\\\\?\\", ""), ("\\\\.\\", "")):
        if path[:len(prefix)].casefold() == prefix:
            path = plain + path[len(prefix):]
            break
    return ntpath.normpath(path)


def _realpath(path: str) -> str:
    """Where a junction or symlink in ``path`` leads (Windows only; elsewhere ``path``). A seam."""
    return _plain(os.path.realpath(path)) if sys.platform == "win32" else path


def _parts(path: str) -> list[str]:
    drive, rest = ntpath.splitdrive(path)
    return [drive.casefold(), *(part.casefold() for part in rest.split("\\") if part)]


def _is_full_name(name: str) -> bool:
    fields = name.split("_")
    return len(fields) == _FULL_NAME_FIELDS and all(fields[index] for index in (0, 1, 2, 4))


def _package_roots(parts: list[str], environ: Mapping[str, str]) -> list[list[str]]:
    folders = [_plain(ntpath.join(environ[key], "WindowsApps"))
               for key in ("ProgramW6432", "ProgramFiles") if environ.get(key)]
    roots = [_parts(folder) for folder in (*folders, *map(_realpath, folders))]
    if len(parts) > 2 and parts[1] == "windowsapps" and parts[0]:
        roots.append(parts[:2])  # a moved volume: the drive's own top-level WindowsApps
    return roots


def _member(path: str, environ: Mapping[str, str]) -> tuple[str, str, str] | None:
    parts = _parts(path)
    for root in _package_roots(parts, environ):
        if len(parts) > len(root) + 1 and parts[:len(root)] == root:
            # The original spelling: the family name is matched case-insensitively, but shown as is.
            drive, rest = ntpath.splitdrive(path)
            segments = [drive, *(part for part in rest.split("\\") if part)]
            name = segments[len(root)]
            if _is_full_name(name):
                return "\\".join(segments[:len(root)]), name, "\\".join(segments[len(root) + 1:])
    return None


def package_member(path: str, environ: Mapping[str, str]) -> tuple[str, str, str] | None:
    """``(WindowsApps root, package full name, package-relative member)`` for a path inside an
    installed package, else ``None``. Every spelling of one file gives the same answer (compare
    ``member`` with ``casefold``): any case, ``/`` or ``\\``, a ``\\\\?\\`` long-path prefix, and on
    Windows a junction or symlink to the folder.

    The folder is ``%ProgramFiles%\\WindowsApps\\<full name>`` (``ProgramW6432`` too, for a 32-bit
    caller), or ``<drive>:\\WindowsApps\\<full name>`` when Settings moved new apps to another drive.
    """
    plain = _plain(path)
    found = _member(plain, environ)
    if found is None and (real := _realpath(plain)) != plain:
        found = _member(real, environ)
    return found


def package_full_name(path: str, environ: Mapping[str, str]) -> str | None:
    """The package full name when ``path`` lies inside an installed package's folder, else ``None``."""
    location = package_member(path, environ)
    return location[1] if location is not None else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
