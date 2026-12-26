# Copied from Hermes Agent v1.0.8, file tools/builtin/files/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Built-in file tool family: read, write, patch, search, staleness ledger, and guards.

Siblings: ``tool`` (handlers and registry registration), ``state`` (staleness ledger,
baselines, and scoped path locks), ``tracking`` (read UX dedup, loops, and pagination
coverage), ``guards`` (write and patch safety guards), ``operations`` (shell-backed file
operations), ``models`` (result dataclasses and pagination normalizers), ``lint`` (syntax
and LSP diagnostics), ``search`` (ripgrep and shell search), ``native`` (direct local
reads), ``binary`` (binary and opaque document extensions), ``escapes`` (escape-drift
autocorrect), ``fuzzy`` (fuzzy match strategies), ``v4a`` (V4A patch parser and applier),
and ``extract`` (document extraction).

Exports resolve lazily (PEP 562) so importing a library sibling never triggers tool
registration in ``tool.py`` or backend imports in ``operations.py``.
"""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
