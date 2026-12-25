# Copied from Hermes Agent v1.0.8, file tools/results.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""A tool's output: size limits, trimming, saving large output to disk, classifying failures.

**Budget.** How many characters one result and one turn may put into context. Per-tool resolution:
pinned > config overrides > registry > default.

**Output limits.** The ``tool_output`` section of config.yaml:
``max_bytes`` (terminal output cap), ``max_lines`` (read_file pagination cap),
``max_line_length`` (per-line cap before '... [truncated]'). Defaults equal the
constants once hardcoded in terminal_tool / file_operations and the reader never
raises, so behaviour is unchanged when the section is absent or malformed.

**Truncation.** Head/tail truncation for oversized tool output (terminal, execute_code, MCP results).
One algorithm and one notice wording: 40% head (errors surface early) / 60% tail (the most
recent lines matter most) around a single ``... [<LABEL> TRUNCATED - N <unit> omitted out of
T total] ...`` marker, so downstream code that recognises the marker sees one shape. The limits
are the ones above; line-snapped, path-bearing footers (web/browser,
read_file pagination) are different products and stay separate.

**Storage.** Tool result persistence -- preserves large outputs instead of truncating. Layers against
context overflow: (1) per-tool caps inside each tool; (2) ``maybe_persist_tool_result`` —
output over the tool's threshold is persisted and replaced by a preview + path; canonical home
is ALWAYS host-side ``$HERMES_HOME/cache/spillover/{id}.txt`` (works for sessions that never
ran a terminal), remote backends get the translated in-sandbox path (probed for readability)
else a copy in the sandbox temp dir; (3) ``enforce_turn_budget``.

**Classification.** Shared helpers for classifying tool result payloads.
"""

from __future__ import annotations

import re

ARCHIVE_POINTER_SEP = " — full result: "
_ARCHIVE_POINTER_RE = re.compile(r" — full result: \S*cache/pruned/[A-Za-z0-9_.-]+")


def has_archive_pointer(content: str) -> bool:
    """True for a prune stub that names its archived original: already shortened, never re-summarized
    (the pointer is the only way back to the body)."""
    return len(content) < 2_000 and ARCHIVE_POINTER_SEP in content and _ARCHIVE_POINTER_RE.search(content) is not None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
