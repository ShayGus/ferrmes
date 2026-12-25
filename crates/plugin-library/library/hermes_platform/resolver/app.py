# Copied from Hermes Agent v1.0.8, file hermes_platform/resolver/app.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Desktop-application resolver over an `AppDef` (parsed from an MCP manifest's `app:` block).

`locate` stats every declared location in order (fixed paths, PATH, uninstall entries, the flatpak,
snap and Applications directories) and lists directories for a `*` path segment; the first present
one wins. `inspect` reads the version source in-process.
`probe` re-reads the vendor's runtime file on every call; its bearer token is only ever
attached to endpoint URLs that re-verify as plain loopback http.
"""

from __future__ import annotations

import os
import sys
from dataclasses import dataclass
from typing import Any, Callable, Iterator, Literal
from hermes_platform.resolver import known_dirs
from hermes_platform.resolver.core import Candidate, Kind, LookupContext, locate_command

PresenceKind = Literal["executable", "bundle"]
VersionKind = Literal["pe_resource", "plist", "uninstall_registry", "none"]
LivenessKind = Literal["server_json", "none"]


@dataclass(frozen=True)
class AppLocation:
    """One place to look. `kind` is `path` or a key of `LOCATION_KINDS`. `value` is the path, or the
    value of that kind's `key`. `file` is joined onto an uninstall entry's `InstallLocation`."""

    kind: str
    value: str
    file: str = ""


@dataclass(frozen=True)
class AppDef:
    """One application on one OS. Paths use `%VAR%` and `~`; expansion happens at lookup."""

    app_id: str
    os_family: str
    presence: PresenceKind
    locations: tuple[AppLocation, ...]
    version_kind: VersionKind = "none"
    version_arg: str = ""
    liveness_kind: LivenessKind = "none"
    liveness_path: str = ""
    liveness_pid_key: str = "pid"
    liveness_url_key: str = "http"
    liveness_token_key: str = "token"
    endpoint_path: str = "/mcp"


def _expand(path: str) -> str:
    return os.path.expandvars(os.path.expanduser(path))


_Hit = tuple[Candidate, Kind]
_Locator = Callable[[AppDef, AppLocation, LookupContext | None], list[_Hit]]


def _present(presence: PresenceKind, path: str) -> bool:
    if presence == "bundle":
        return os.path.isdir(path) and os.path.isfile(os.path.join(path, "Contents", "Info.plist"))
    return os.path.isfile(path)


def _hit(d: AppDef, source: str, path: str) -> _Hit:
    present = os.path.isabs(path) and _present(d.presence, path)
    return Candidate(path, source, present), "known_path"


def _command_hits(d: AppDef, loc: AppLocation, ctx: LookupContext | None) -> list[_Hit]:
    res = locate_command(loc.value, ctx)
    return [(Candidate(c.value, f"app:{d.app_id}:{loc.kind}", c.present), "path_executable") for c in res.candidates]


def _uninstall_hits(d: AppDef, loc: AppLocation, ctx: LookupContext | None) -> list[_Hit]:
    if sys.platform != "win32":
        return []
    # A UNC InstallLocation is skipped so a presence check never touches the network.
    return [_hit(d, f"app:{d.app_id}:{loc.kind}", os.path.join(entry["InstallLocation"], loc.file))
            for entry in _uninstall_entries(loc.value)
            if entry.get("InstallLocation") and not entry["InstallLocation"].startswith(("\\\\", "//"))]


def _in_dirs(dirs: Callable[[], tuple[str, ...]]) -> _Locator:
    def hits(d: AppDef, loc: AppLocation, ctx: LookupContext | None) -> list[_Hit]:
        return [_hit(d, f"app:{d.app_id}:{loc.kind}", os.path.join(_expand(root), loc.value)) for root in dirs()]
    return hits


@dataclass(frozen=True)
class LocationSpec:
    """A location kind a declaration names in a mapping. `only_on` is the one OS family it is valid
    under (None: any), `key` names the mapping field holding what to find, `yields` is the presence
    it finds, and `needs_file` says the mapping also carries a relative `file`."""

    only_on: str | None
    key: str
    yields: PresenceKind
    locate: _Locator
    needs_file: bool = False


LOCATION_KINDS: dict[str, LocationSpec] = {
    "command": LocationSpec(None, "name", "executable", _command_hits),
    "uninstall_registry": LocationSpec("win32", "display_name_prefix", "executable", _uninstall_hits, needs_file=True),
    "app_bundle": LocationSpec("darwin", "name", "bundle", _in_dirs(known_dirs.mac_application_dirs)),
    "flatpak": LocationSpec("linux", "app_id", "executable", _in_dirs(known_dirs.flatpak_export_dirs)),
    "snap": LocationSpec("linux", "name", "executable", _in_dirs(known_dirs.snap_bin_dirs)),
}


def _uninstall_values(entry: Any) -> dict[str, str]:
    """The uninstall entry's values that exist; any of them may be missing."""
    import winreg

    values: dict[str, str] = {}
    for value_name in ("DisplayName", "DisplayVersion", "InstallLocation"):
        try:
            values[value_name] = str(winreg.QueryValueEx(entry, value_name)[0])
        except OSError:
            continue
    return values


def _uninstall_entry(key: Any, index: int) -> dict[str, str]:
    """One child entry's values; an entry can vanish between EnumKey and OpenKey, which reads as no values."""
    import winreg

    try:
        with winreg.OpenKey(key, winreg.EnumKey(key, index)) as entry:
            return _uninstall_values(entry)
    except OSError:
        return {}


def _uninstall_entries(display_name_prefix: str) -> Iterator[dict[str, str]]:
    """Each uninstall entry whose `DisplayName` starts with the prefix, machine-wide before per-user."""
    import winreg

    roots = (
        (winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
        (winreg.HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    )
    for hive, root in roots:
        try:
            with winreg.OpenKey(hive, root) as key:
                count = winreg.QueryInfoKey(key)[0]
                for i in range(count):
                    values = _uninstall_entry(key, i)
                    if values.get("DisplayName", "").startswith(display_name_prefix):
                        yield values
        except OSError:
            continue

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
