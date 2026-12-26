# Copied from Hermes Agent v1.0.8, file hermes_cli/kanban_constants.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Pure data constants shared by ``kanban_parser`` and the Kanban DB stack.

Kept stdlib-only so building the ``hermes kanban`` CLI parser (including
``hermes --help``) never imports ``kanban_db``, SQLite, ``hermes_cli.config``,
or ``tools.toolsets``.
"""

from __future__ import annotations

from hermes_cli.kanban_workflow import DEFAULT_STATUSES as VALID_STATUSES

# Canonical sort-order mappings for ``hermes kanban list --sort``.
# Each value is a raw SQL fragment appended after ``ORDER BY``.
VALID_SORT_ORDERS: dict[str, str] = {
    "created": "created_at ASC, id ASC",
    "created-desc": "created_at DESC, id DESC",
    "priority": "priority DESC, created_at ASC",
    "priority-desc": "priority ASC, created_at ASC",
    "status": "status ASC, created_at ASC",
    "assignee": "assignee ASC, created_at ASC",
    "title": "title ASC, id ASC",
    "updated": "started_at DESC NULLS LAST, created_at DESC",
    "completed-desc": "completed_at DESC NULLS LAST, id DESC",
}

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
