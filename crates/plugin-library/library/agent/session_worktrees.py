# Copied from Hermes Agent v1.0.8, file agent/session_worktrees.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Which git worktrees a conversation and its subagents work in.

The session row stores one ``cwd`` (where the chat started), and a delegated child's row stores the
same repo root: nothing follows a ``cd``, a ``workdir`` or a ``git -C``. A session that fans out to
twenty subagents, each in its own ``.worktrees/<lane>`` checkout, therefore looks like one branch.

Each terminal / ``write_file`` / ``patch`` call names directories (the command's ``workdir`` or the
directory the terminal's last ``cd`` left it in, the directory the command ended in, ``git -C``
operands, the edited file's folder). Their
git toplevel (the nearest ancestor holding a ``.git`` entry, so a linked worktree is its own row)
is recorded once per lane on the delegation tree's ROOT session, under the ``_worktrees`` key of its
``model_config``: a compression rotation copies that key to the continuation, and writes land on the
live tip. One root row answers "every branch this conversation touched" without a scan for children.

A call made from an ``execute_code`` script records like the same call made directly: the turn loop binds
the calling agent for its tool's dispatch (``recording_nested_calls``) and the sandbox bridge reports each
call it runs (``note_nested_tool_call``).

Local terminal backend only: a container or remote path cannot be resolved from this host. Nothing here
touches the system prompt or tool schemas; the record is read by ``session.worktrees``.
"""

from __future__ import annotations

import os
from pathlib import Path
from typing import Iterable, Optional


def git_toplevel(path: str) -> Optional[str]:
    """The checkout *path* belongs to: the nearest ancestor (itself included) with a ``.git`` entry, a
    directory for a main checkout and a file for a linked worktree. None outside any checkout."""
    try:
        current = Path(os.path.realpath(os.path.expanduser(path)))
    except (OSError, ValueError):
        return None
    if not current.is_dir():
        current = current.parent
    for candidate in (current, *current.parents):
        if (candidate / ".git").exists():
            return str(candidate)
    return None


def _git_dir(root: str) -> Path:
    """Checkout *root*'s own git dir: ``.git`` itself, or the ``gitdir: <path>`` a linked worktree's
    ``.git`` file points at. Raises ``OSError`` / ``ValueError`` when unreadable."""
    marker = Path(root) / ".git"
    if not marker.is_file():
        return marker
    pointer = marker.read_text(encoding="utf-8-sig").strip()
    if not pointer.startswith("gitdir:"):
        raise ValueError(f"not a gitdir pointer: {marker}")
    git_dir = Path(pointer[len("gitdir:"):].strip())
    return git_dir if git_dir.is_absolute() else (Path(root) / git_dir).resolve()


def _registered_checkout(common_dir: Path, folders: Iterable[str]) -> Optional[str]:
    """A separate git dir has no backlink to its checkout. Only a main checkout's
    .git file points directly there; a linked tree points to its own worktrees/<id>."""
    for folder in folders:
        top = git_toplevel(folder)
        if top and (Path(top) / ".git").is_file():
            try:
                if _git_dir(top).resolve() == common_dir:
                    return top
            except (OSError, ValueError, RuntimeError):
                continue
    return None


def main_checkout(root: str, *, folders: Iterable[str] = ()) -> str:
    """Main checkout for a linked worktree, else *root*. Prefer an explicit checkout
    pointer over inferring the checkout from the name of the metadata directory."""
    try:
        git_dir = _git_dir(root)
        common = (git_dir / "commondir").read_text(encoding="utf-8-sig").strip()
        common_dir = (git_dir / common).resolve()
    except (OSError, ValueError, RuntimeError):
        return root
    registered = _registered_checkout(common_dir, folders)
    if registered:
        return registered
    return str(common_dir.parent) if common_dir.name == ".git" else root

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
