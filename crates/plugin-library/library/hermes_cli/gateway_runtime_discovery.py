# Copied from Hermes Agent v1.0.8, file hermes_cli/gateway_runtime_discovery.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Bounded local-control discovery without diagnostic fallback or mutation (the one exception: an
upgraded same-owner ``gateway.lock`` is narrowed to 0600, see :func:`_private_lock`)."""

from __future__ import annotations

import errno
import os
from pathlib import Path
import shlex
import stat


class DiscoveryError(ValueError):
    def __init__(self, reason: str, detail: str | None = None, fix: str | None = None):
        # The stable code callers match on stays in ``reason``; ``detail`` is what the user reads,
        # ending in the shell command that repairs the node (``fix``) when there is one.
        self.reason, self.cause, self.fix = reason, detail, fix
        self.detail = f"{detail}; {fix}" if detail and fix else detail
        super().__init__(f"{reason}: {self.detail}" if self.detail else reason)

    def bounded_detail(self, limit: int) -> str | None:
        """``detail`` within ``limit`` characters, never with a cut-off command: a repair command
        that does not fit is dropped with a notice, and an overlong description is cut visibly."""
        if self.detail is None or len(self.detail) <= limit:
            return self.detail
        notice = "; repair command omitted (path too long to print)" if self.fix else ""
        room, marker, cause = limit - len(notice), "… [truncated]", self.cause or ""
        cause = cause if len(cause) <= room else cause[:room - len(marker)] + marker
        return cause + notice


def _may_have_access_acl(path: Path) -> bool:
    """A Linux POSIX access ACL is present, or its absence cannot be established. Python has no
    os.listxattr on macOS (whose chmod +a ACLs are separate); mode bits stay the policy there."""
    if not hasattr(os, "listxattr"):
        return False
    try:
        return "system.posix_acl_access" in os.listxattr(path, follow_symlinks=False)
    except OSError as exc:
        if exc.errno in {errno.ENOTSUP, errno.EOPNOTSUPP}:
            return False  # filesystem without xattrs cannot carry an ACL
        return True


def home_mode_unsafe(node: os.stat_result, path: Path) -> bool:
    """The profile home keeps the operator's mode (main's home policy: symlinked homes,
    HERMES_HOME_MODE 0701/0750). Only write by another user lets them swap the socket; read/search
    bits grant nothing against our 0600 socket, and group-write is harmless when the group is the
    owner's private group (the umask-002 user-private-group default). What we create stays 0700."""
    mode = stat.S_IMODE(node.st_mode)
    if mode & 0o002:
        return True
    if not mode & 0o020:
        return False
    # With an access ACL the group bits are the mask: a named user (setfacl u:other:rwx) may
    # hold write even though the owning group is private.
    if _may_have_access_acl(path):
        return True
    # ``gr_mem`` never lists accounts whose PRIMARY gid is the group, so privacy also needs the
    # passwd scan; membership we cannot establish is treated as shared.
    try:
        import grp
        import pwd
        user, group = pwd.getpwuid(node.st_uid), grp.getgrgid(node.st_gid)
        primary_members = {p.pw_uid for p in pwd.getpwall() if p.pw_gid == group.gr_gid}
    except (ImportError, KeyError, OSError):
        return True
    return not (group.gr_gid == user.pw_gid and group.gr_name == user.pw_name
                and set(group.gr_mem) <= {user.pw_name} and primary_members <= {node.st_uid})


def _private_node(path: Path, *, kind: str, home: bool = False) -> os.stat_result:
    node = path.lstat()
    predicates = {"socket": stat.S_ISSOCK, "file": stat.S_ISREG, "directory": stat.S_ISDIR}
    if not predicates[kind](node.st_mode):
        raise DiscoveryError(
            "unsafe_control_path",
            f"{path} is {stat.filemode(node.st_mode)}, expected {kind}",
        )
    expected_uid = os.getuid()  # windows-footgun: ok — POSIX socket path only
    if node.st_uid != expected_uid:  # windows-footgun: ok — POSIX socket path only
        raise DiscoveryError(
            "unsafe_control_path",
            f"{path} is owned by uid {node.st_uid}, expected uid {expected_uid} (gateway user); "
            "chown it to the gateway user",
        )
    mode = stat.S_IMODE(node.st_mode)
    if home and home_mode_unsafe(node, path):
        raise DiscoveryError("unsafe_control_permissions", f"{path} has mode {mode:04o}, writable by another user",
                             f"chmod go-w {shlex.quote(str(path))}")
    if not home and mode & 0o077:
        raise _open_mode(path, mode, 0o700 if kind == "directory" else 0o600)
    return node


def _open_mode(path: Path, mode: int, expected: int) -> DiscoveryError:
    return DiscoveryError("unsafe_control_permissions", f"{path} has mode {mode:04o}, expected {expected:04o}",
                          f"chmod {expected:o} {shlex.quote(str(path))}")


def resolve_private_socket_path(home: Path) -> Path:
    """Validated control socket for ``home``: the direct socket when it is a private socket this user
    owns; the validated pointer's target when the direct node is absent or is an owned socket with
    group/other access. Any other direct-node failure raises."""
    _private_node(home, kind="directory", home=True)
    direct = home / "gateway.sock"
    if os.path.lexists(direct):
        try:
            _private_node(direct, kind="socket")
        except DiscoveryError as exc:
            if exc.reason != "unsafe_control_permissions":
                raise
            # A mount can leave an owned, unprivate inode that cannot be removed.
            # Only the fully validated private pointer may replace that path.
            try:
                return _pointer_socket_path(home)
            except (OSError, ValueError):
                raise exc from None
        return direct
    return _pointer_socket_path(home)


def _pointer_socket_path(home: Path) -> Path:
    pointer = home / "gateway.sock.path"
    # Reject non-regular metadata before a FIFO can wait for a writer.
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK  # windows-footgun: ok — POSIX socket discovery only
    with os.fdopen(os.open(pointer, flags), "rb") as stream:  # windows-footgun: ok — binary POSIX descriptor
        metadata = os.fstat(stream.fileno())
        if (not stat.S_ISREG(metadata.st_mode) or metadata.st_uid != os.getuid()  # windows-footgun: ok — POSIX pointer only
                or stat.S_IMODE(metadata.st_mode) & 0o077):
            raise DiscoveryError("unsafe_control_pointer")
        data = stream.read(4097)
    if len(data) > 4096:
        raise DiscoveryError("invalid_control_pointer")
    target = Path(data.decode("utf-8").strip())
    if not target.is_absolute():
        raise DiscoveryError("invalid_control_pointer")
    from gateway.control_socket import _home_hash
    # The owner may have a different TMPDIR (notably launchd/native apps).
    # Authenticate its private pointer and profile-specific directory, not our
    # process-local temporary-root preference.
    if target.name != "control.sock" or target.parent.name != f"hermes-gw-{_home_hash(home)}":
        raise DiscoveryError("invalid_control_pointer")
    _private_node(target.parent, kind="directory")
    _private_node(target, kind="socket")
    return target

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
