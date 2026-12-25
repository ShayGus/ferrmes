# Copied from Hermes Agent v1.0.8, file tools/registry.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Central registry for all hermes-agent tools: each tool file calls ``registry.register()``
at import to declare schema, handler, toolset membership and availability check;
``tools/schemas.py`` and ``tools/calls.py`` query the registry instead of keeping parallel data
structures. Cycle-safe import chain: this module imports no tool file and none of the files above it;
tool files import it at module level; tools/schemas.py imports both."""

import json
import logging
from dataclasses import dataclass
from typing import Callable, Optional
from hermes_constants import hermes_home_key, normalize_scope
from tools.context import ToolNotStarted

logger = logging.getLogger(__name__)
# Cap on a tool error body; only trims runaway interpolated exceptions (static msgs are ~115 chars).
_MAX_TOOL_ERROR_CHARS = 2048
_TOOL_ERROR_TRUNCATION_MARKER = "… [truncated]"
# Logs keep more of the body than the model sees, but still a bounded amount.
_MAX_LOGGED_ERROR_CHARS = 8192


def _bound_error_text(text: str) -> str:
    """Bound an error body destined for model context; logs keep a longer prefix."""
    if len(text) <= _MAX_TOOL_ERROR_CHARS:
        return text
    logger.debug(
        "tool error body truncated for context (%d chars): %s",
        len(text), text[:_MAX_LOGGED_ERROR_CHARS])
    return text[:_MAX_TOOL_ERROR_CHARS] + _TOOL_ERROR_TRUNCATION_MARKER


@dataclass(eq=False, slots=True)
class ToolEntry:
    """Metadata for one registered tool (identity semantics: restore/CAS paths compare ``is``)."""

    name: str
    toolset: str
    schema: dict
    handler: Callable
    check_fn: Optional[Callable]
    requires_env: list
    is_async: bool
    description: str
    emoji: str
    max_result_size_chars: int | float | None = None
    # Zero-arg callable whose dict is shallow-merged onto the schema at every get_definitions()
    # — for fields tracking runtime config (delegate_task's description reflects limits).
    dynamic_schema_overrides: Optional[Callable] = None
    execution_timeout: float | None = None
    # Argument names the handler accepts that the schema does not advertise (legacy call
    # shapes, wrong-tool guards). tools/arg_validation.py never flags them, and a call that
    # carries one is left for the handler to judge instead of the required-argument check.
    compat_args: frozenset = frozenset()
    # Required arguments whose absence the handler answers with its own guidance; the generic
    # refusal leaves those to it.
    self_checked_args: frozenset = frozenset()
    # ``fn(args) -> seconds | None``: how long ONE call may legitimately block, derived from
    # its own arguments and config. The executor floors its generic tool deadline by this so a
    # tool's own timeout is the one that fires — see get_deadline_floor.
    deadline_floor: Optional[Callable] = None
    # Platforms a plugin tool's toolset defaults on for (empty: every platform). On the entry so the
    # restore path brings it back with the handler it was registered with.
    default_platforms: frozenset = frozenset()
    search_hint: str = ""


CHECK_FN_CACHE_BYPASS = ""


class CheckFnTimeout(Exception):
    """A ``check_fn`` did not answer within ``_CHECK_FN_PROBE_TIMEOUT_SECONDS``."""


def tool_error(message, **extra) -> str:
    """``'{"error": "<message>", **extra}'`` — the error body is bounded so a raw
    exception can't bloat history across retries."""
    return json.dumps({"error": _bound_error_text(str(message)), **extra}, ensure_ascii=False)


def tool_result(data=None, **kwargs) -> str:
    """JSON-encode a dict positional arg *or* keyword arguments (not both)."""
    return json.dumps(data if data is not None else kwargs, ensure_ascii=False)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
