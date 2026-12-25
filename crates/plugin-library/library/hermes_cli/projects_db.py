# Copied from Hermes Agent v1.0.8, file hermes_cli/projects_db.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Per-profile first-class Projects store.

The schema is small and additive: column additions go through ``add_column_if_missing`` so
opening an old DB is always safe.
"""

from __future__ import annotations

import os
import re
import secrets
import sqlite3
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Iterable, Optional
from agent.session_worktrees import git_toplevel, main_checkout
from hermes_cli import profiles
from hermes_cli.sqlite_util import write_txn
from hermes_constants import get_hermes_home, profile_layout_name, profile_layout_root


def shared_projects_root(home: Path | str | None = None) -> tuple[Path, str]:
    """``(host_root, profile_name)`` for *home* (the current Hermes home by default).

    A profile home is ``<root>/profiles/<name>``; every profile on that host shares
    ``<root>/projects.db``. A plain home (the default profile, a standalone test home, or a
    custom deployment) is its own host root and therefore keeps its DB exactly where it was.
    """
    base = Path(home) if home is not None else get_hermes_home()
    return profile_layout_root(base), profile_layout_name(base) or "default"


def current_profile() -> str:
    """The profile (agent) this process's Hermes home is bound to."""
    return shared_projects_root()[1]


def _profile_name(profile: Optional[str] = None) -> str:
    """Canonical profile id for *profile* (the current Hermes home when omitted)."""
    return profiles.normalize_profile_name(profile) if profile else current_profile()


# Lowercase alphanumerics, hyphens, underscores; 1-64 chars; no leading separator. Strict enough to
# stop traversal/path separators, loose enough for kebab-case. Display formatting lives in ``name``.
_SLUG_RE = re.compile(r"^[a-z0-9][a-z0-9\-_]{0,63}$")
# Nullable TEXT columns that may be absent from a legacy row.
_OPTIONAL_ROW_FIELDS = ("description", "icon", "color", "board_slug", "primary_path")


def _slugify(name: str) -> str:
    """Derive a slug candidate from a human name (best-effort)."""
    s = re.sub(r"[^a-z0-9]+", "-", str(name or "").strip().lower()).strip("-_")
    return s[:64].strip("-_") or "project"


def normalize_slug(slug: Optional[str]) -> Optional[str]:
    """Lowercase + strip a slug; validate; return ``None`` for empty."""
    s = str(slug).strip().lower() if slug is not None else ""
    if not s:
        return None
    if not _SLUG_RE.match(s):
        raise ValueError(
            f"invalid project slug {slug!r}: must be 1-64 chars, lowercase "
            f"alphanumerics / hyphens / underscores, not starting with "
            f"'-' or '_'"
        )
    return s


def _now() -> int:
    return int(time.time())


def _normalize_path(path: str) -> str:
    """Absolute, user-expanded, separator-normalized path (no trailing sep)."""
    p = os.path.abspath(os.path.expanduser(str(path).strip()))
    return p.rstrip("/\\") or p


@dataclass
class ProjectFolder:
    path: str
    label: Optional[str] = None
    is_primary: bool = False
    added_at: int = 0

    def to_dict(self) -> dict:
        return {"path": self.path, "label": self.label, "is_primary": bool(self.is_primary), "added_at": self.added_at}


@dataclass
class Project:
    id: str
    slug: str
    name: str
    created_at: int
    description: Optional[str] = None
    icon: Optional[str] = None
    color: Optional[str] = None
    board_slug: Optional[str] = None
    primary_path: Optional[str] = None
    archived: bool = False
    folders: list[ProjectFolder] = field(default_factory=list)
    agents: list[str] = field(default_factory=list)

    def to_dict(self) -> dict:
        d = {k: getattr(self, k) for k in ("id", "slug", "name", *_OPTIONAL_ROW_FIELDS)}
        return {**d, "archived": bool(self.archived), "created_at": self.created_at,
                "folders": [f.to_dict() for f in self.folders], "agents": list(self.agents)}


def _project_agents(conn: sqlite3.Connection, project_id: str) -> list[str]:
    """Canonical agent names attached to *project_id*, sorted for a deterministic wire value."""
    return [
        row["profile"] for row in conn.execute(
            "SELECT profile FROM project_agents WHERE project_id = ? ORDER BY profile ASC", (project_id,),
        ).fetchall()
    ]


def _load_project(conn: sqlite3.Connection, row: sqlite3.Row) -> Project:
    """Materialize a ``projects`` row together with its folders and attached agents."""
    keys = row.keys()
    folders = conn.execute(
        "SELECT path, label, is_primary, added_at FROM project_folders WHERE project_id = ? ORDER BY is_primary DESC, added_at ASC",
        (row["id"],),
    ).fetchall()
    return Project(
        id=row["id"], slug=row["slug"], name=row["name"], created_at=row["created_at"],
        archived=bool(row["archived"]) if "archived" in keys else False,
        folders=[ProjectFolder(r["path"], r["label"], bool(r["is_primary"]), r["added_at"]) for r in folders],
        agents=_project_agents(conn, row["id"]),
        **{f: row[f] for f in _OPTIONAL_ROW_FIELDS if f in keys},
    )


def _unique_slug(conn: sqlite3.Connection, candidate: str) -> str:
    """Return ``candidate`` or ``candidate-2``, ``-3`` ... if taken."""
    n, slug = 1, candidate
    while conn.execute("SELECT 1 FROM projects WHERE slug = ?", (slug,)).fetchone() is not None:
        n += 1
        slug = candidate[: 64 - len(f"-{n}")].rstrip("-_") + f"-{n}"
    return slug


def _primary_path_key(path: str) -> str:
    """Comparison key for primary-path dedup (absolute + case/sep-normalized)."""
    return os.path.normcase(_normalize_path(path))


def find_by_primary_path(
    conn: sqlite3.Connection, path: str, *, include_archived: bool = False, profile: Optional[str] = None,
) -> Optional[Project]:
    """The first (oldest) project *profile* sees whose primary path matches ``path`` (separator/case
    normalized so equivalent Windows spellings don't slip past the dedup check), else None."""
    key = _primary_path_key(path)
    for proj in list_projects(conn, include_archived=include_archived, profile=profile) if key else ():
        primary = proj.primary_path or next(
            (f.path for f in proj.folders if f.is_primary), proj.folders[0].path if proj.folders else None
        )
        if primary and _primary_path_key(primary) == key:
            return proj
    return None


def _canonical_agent_names(agents: Iterable[str]) -> list[str]:
    if isinstance(agents, (str, bytes)):
        raise ValueError("agents must be a sequence of profile names, not a single string")
    names: list[str] = []
    for agent in agents:
        name = profiles.normalize_profile_name(agent)
        profiles.validate_profile_name(name)
        if name not in names:
            names.append(name)
    return sorted(names)


def create_project(
    conn: sqlite3.Connection, *, name: str, slug: Optional[str] = None, folders: Optional[Iterable[str]] = None,
    primary_path: Optional[str] = None, description: Optional[str] = None, icon: Optional[str] = None,
    color: Optional[str] = None, board_slug: Optional[str] = None, allow_duplicate_path: bool = False,
    agents: Optional[Iterable[str]] = None, profile: Optional[str] = None,
) -> str:
    """Create a project and return its id. ``folders`` are normalized to absolute paths; ``primary_path``
    is added to the folder set (if absent) and marked primary, else the first folder becomes primary.

    ``agents`` attaches the project to those profiles; omitted it attaches only the current one.
    """
    name = str(name or "").strip()
    if not name:
        raise ValueError("project name must not be empty")
    caller = _profile_name(profile)
    attached = [caller] if agents is None else _canonical_agent_names(agents)
    if not attached:
        raise ValueError("a project must be attached to at least one agent")
    if caller not in attached:
        raise ValueError(f"the creating agent '{caller}' must be one of the project's agents")
    slug_candidate = normalize_slug(slug) if slug else _slugify(name)
    pid = "p_" + secrets.token_hex(4)
    now = _now()
    folder_paths = list(dict.fromkeys(p for p in map(_normalize_path, folders or []) if p))
    primary = _normalize_path(primary_path) if primary_path else None
    if primary and primary not in folder_paths:
        folder_paths.insert(0, primary)
    if primary is None and folder_paths:
        primary = folder_paths[0]
    existing = None
    if primary and not allow_duplicate_path:
        for agent in attached:
            existing = find_by_primary_path(conn, primary, profile=agent)
            if existing is not None:
                break
    if existing is not None:
        raise ValueError(
            f"folder already belongs to project '{existing.slug}' ({existing.id}); "
            "switch to it instead of creating a duplicate"
        )
    with write_txn(conn):
        conn.execute(
            "INSERT INTO projects (id, slug, name, description, icon, color, board_slug,  primary_path, created_at, archived) "
            "VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 0)",
            (pid, _unique_slug(conn, slug_candidate), name, description, icon, color,
             normalize_slug(board_slug) if board_slug else None, primary, now),
        )
        conn.executemany(
            "INSERT INTO project_folders (project_id, path, label, is_primary, added_at) VALUES (?, ?, ?, ?, ?)",
            [(pid, path, None, 1 if path == primary else 0, now) for path in folder_paths],
        )
        conn.executemany(
            "INSERT OR IGNORE INTO project_agents (project_id, profile, added_at) VALUES (?, ?, ?)",
            [(pid, agent, now) for agent in attached],
        )
    return pid


def list_projects(
    conn: sqlite3.Connection, *, include_archived: bool = False, profile: Optional[str] = None,
) -> list[Project]:
    """Projects *profile* is attached to, oldest first (the current profile when omitted)."""
    name = _profile_name(profile)
    sql = (
        "SELECT p.* FROM projects p WHERE EXISTS ("
        "SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id AND pa.profile = ?)"
        + ("" if include_archived else " AND p.archived = 0")
        + " ORDER BY p.created_at ASC"
    )
    return [_load_project(conn, r) for r in conn.execute(sql, (name,)).fetchall()]


def get_project(
    conn: sqlite3.Connection, id_or_slug: str, *, profile: Optional[str] = None,
) -> Optional[Project]:
    """Look up a project by id first, then by slug, among those *profile* is attached to."""
    name = _profile_name(profile)
    row = (
        conn.execute(
            "SELECT p.* FROM projects p WHERE p.id = ? AND EXISTS ("
            "SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id AND pa.profile = ?)",
            (id_or_slug, name),
        ).fetchone()
        or conn.execute(
            "SELECT p.* FROM projects p WHERE p.slug = ? AND EXISTS ("
            "SELECT 1 FROM project_agents pa WHERE pa.project_id = p.id AND pa.profile = ?)",
            (str(id_or_slug).lower(), name),
        ).fetchone()
    )
    return None if row is None else _load_project(conn, row)


def update_project(
    conn: sqlite3.Connection, project_id: str, *, name: Optional[str] = None, description: Optional[str] = None,
    icon: Optional[str] = None, color: Optional[str] = None, board_slug: Optional[str] = None,
    profile: Optional[str] = None,
) -> bool:
    """Patch top-level project fields; only provided (non-None) fields change. ``icon``, ``color`` and
    ``board_slug`` take ``""`` to clear (store NULL) — ``None`` leaves the field untouched."""
    if get_project(conn, project_id, profile=profile) is None:
        return False
    if name is not None:
        name = str(name).strip()
        if not name:
            raise ValueError("project name must not be empty")
    if board_slug is not None:
        board_slug = normalize_slug(board_slug) if board_slug.strip() else ""
    # (column, provided value, stored value) — "" clears icon/color/board_slug to NULL.
    fields = [
        (col, given, stored) for col, given, stored in (
            ("name", name, name), ("description", description, description), ("icon", icon, icon or None),
            ("color", color, color or None), ("board_slug", board_slug, board_slug or None),
        ) if given is not None
    ]
    if not fields:
        return False
    sets = ", ".join(f"{col} = ?" for col, _, _ in fields)
    return _execute_rowcount(conn, f"UPDATE projects SET {sets} WHERE id = ?", [f[2] for f in fields] + [project_id]) > 0


def _execute_rowcount(conn: sqlite3.Connection, sql: str, params) -> int:
    """Run one write statement in its own txn and return the affected row count."""
    with write_txn(conn):
        cur = conn.execute(sql, params)
    return cur.rowcount


def archive_project(conn: sqlite3.Connection, project_id: str, *, profile: Optional[str] = None) -> bool:
    if get_project(conn, project_id, profile=profile) is None:
        return False
    return _execute_rowcount(conn, "UPDATE projects SET archived = 1 WHERE id = ?", (project_id,)) > 0


def restore_project(conn: sqlite3.Connection, project_id: str, *, profile: Optional[str] = None) -> bool:
    if get_project(conn, project_id, profile=profile) is None:
        return False
    return _execute_rowcount(conn, "UPDATE projects SET archived = 0 WHERE id = ?", (project_id,)) > 0


def _main_clone_path(target: str, folders: Iterable[str]) -> Optional[str]:
    """``target`` translated into its repository's main clone when it sits in a linked worktree
    (``<main>/<same relative path>``), else None. Read from the worktree's own git metadata (its
    ``commondir``), never from a remote URL, so a separate clone of the same remote never maps here."""
    top = git_toplevel(target)
    if top is None:
        return None
    main = main_checkout(top, folders=folders)
    if os.path.normcase(main) == os.path.normcase(top):
        return None
    rel = os.path.relpath(os.path.realpath(target), top)
    return _normalize_path(main if rel == os.curdir else os.path.join(main, rel))


def project_for_path(
    conn: sqlite3.Connection, path: str, *, include_archived: bool = False, profile: Optional[str] = None,
) -> Optional[Project]:
    """Return the project owning ``path`` that *profile* can see: a folder owns it when equal or an
    ancestor, and the longest folder wins so nested projects resolve to the innermost one. A linked
    git worktree outside every folder resolves as the same path inside its main clone, so a project
    keeps its chats across ``git worktree add``/``remove`` wherever the worktree lives."""
    if not str(path or "").strip():
        return None
    name = _profile_name(profile)
    rows = conn.execute(
        "SELECT pf.project_id AS pid, pf.path AS folder, p.archived FROM project_folders pf "
        "JOIN projects p ON p.id = pf.project_id "
        "WHERE EXISTS (SELECT 1 FROM project_agents pa "
        "WHERE pa.project_id = pf.project_id AND pa.profile = ?)",
        (name,),
    ).fetchall()
    folders = [(r["folder"], r["pid"]) for r in rows if include_archived or not r["archived"]]

    def owner(target: str, candidates: Iterable[tuple[str, str]]) -> Optional[str]:
        matches = ((folder, pid) for folder, pid in candidates
                   if target == folder or target.startswith(folder.rstrip("/\\") + os.sep))
        return max(matches, key=lambda match: len(match[0]), default=("", None))[1]

    target = _normalize_path(path)
    pid = owner(target, folders)
    if not pid and folders:
        # Archived checkout pointers still identify the repo, but cannot win the lookup.
        main_path = _main_clone_path(target, (r["folder"] for r in rows))
        if main_path:
            pid = owner(main_path, ((os.path.realpath(folder), pid) for folder, pid in folders))
    return get_project(conn, pid, profile=profile) if pid else None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
