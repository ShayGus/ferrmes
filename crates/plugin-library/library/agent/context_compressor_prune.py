# Copied from Hermes Agent v1.0.8, file agent/context_compressor_prune.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The proactive tool-result prune: deterministic passes plus the in-place row commit (#124102).

Split out of :mod:`agent.context_compressor` (FILE_LINES ratchet): the prune is a self-contained
reclamation feature. The origin module keeps the ``ContextCompressor`` class; this sibling owns
``prune_tool_results_only`` and its in-place commit helper, plus the pre-compression pressure pass over the
protected tail and the head/tail excerpt it gives a tool round the model has not read yet (#137105). Log name parity with the origin
module, and every origin-module symbol is read through ``_cc()`` at call time so tests that patch
``agent.context_compressor.X`` stay effective.
"""

from __future__ import annotations

import json
import re


def _cc():
    """The origin module, resolved lazily: avoids the import cycle and keeps tests that patch
    ``agent.context_compressor.X`` effective (attributes are read at call time)."""
    from agent import context_compressor
    return context_compressor


def _search_fields(content: str) -> dict:
    # Project instructions are appended after dispatch, outside the result JSON.
    body = content.partition("\n\n[Subdirectory context discovered: ")[0]
    if body.startswith("<persisted-output>\n"):
        preview = re.search(r"\nPreview \(first \d+ chars\):\n", body)
        if not preview:
            return {}
        body = body[preview.end():]
    # Dense search previews keep scalar fields before the untrusted match text.
    if body.startswith("<tool-result-metadata>\n"):
        header, end, _ = body.partition("\n</tool-result-metadata>")
        return _cc()._json_dict(header.split("\n", 1)[1]) if end else {}
    return _cc()._json_dict(body)


def search_stub(args: dict, content: str) -> str:
    """A paged search may have counted only one match beyond the returned page."""
    result = _search_fields(content)
    count = result.get("total_count")
    if type(count) is not int or count < 0:
        count = "?"
    elif result.get("total_count_is_lower_bound") is True:
        count = f"at least {count}"
    suffix = " (truncated)" if result.get("truncated") is True else ""
    return (
        f"[search_files] {args.get('target', 'content')} search for "
        f"'{args.get('pattern', '?')}' in {args.get('path', '.')} -> {count} matches{suffix}"
    )


def terminal_stub(args: dict, content: str, line_count: int) -> str:
    """One-line terminal stub. Lines are counted on the decoded ``output`` (the JSON envelope has no
    literal newlines), and a failed command keeps its last non-empty output line. The whole stub stays
    under ``_PRUNE_MIN_CHARS``, so a later pass never takes it for a result to summarise again."""
    cmd = " ".join(_cc()._str_arg(args, "command").splitlines())
    cmd = cmd if len(cmd) <= 80 else cmd[:77] + "..."
    body = _cc()._json_dict(content)
    if body.get("executed") is False:  # refused before execution (terminal_tool ``_Rejected``)
        reason = " ".join(str(body.get("error") or "").split())
        stub = f"[terminal] did not run `{cmd}`"
        room = _cc()._PRUNE_MIN_CHARS - 1 - len(stub) - len(" | ")
        return stub + (f" | {reason[:room]}" if reason and room >= 20 else "")
    exit_code = m.group(1) if (m := re.search(r'"exit_code"\s*:\s*(-?\d+)', content)) else "?"
    output = body.get("output")
    lines = output.splitlines() if isinstance(output, str) else []
    if isinstance(output, str):
        line_count = len(lines)
    stub = f"[terminal] ran `{cmd}` -> exit {exit_code}, {line_count} {'line' if line_count == 1 else 'lines'} output"
    last = next((line.strip() for line in reversed(lines) if line.strip()), "")
    room = min(120, _cc()._PRUNE_MIN_CHARS - 1 - len(stub) - len(" | last: "))
    if exit_code not in ("?", "0") and last and room >= 20:
        stub += f" | last: {last[:room]}"
    return stub


def delegate_stub(args: dict, content: str, content_len: int) -> str:
    tasks = args.get("tasks")
    batch = isinstance(tasks, list) and bool(tasks)  # the tool runs the batch whenever tasks is non-empty
    first = tasks[0] if batch and isinstance(tasks[0], dict) else {}
    goal = " ".join(_cc()._str_arg(first if batch else args, "goal").splitlines())
    goal = goal if len(goal) <= 60 else goal[:57] + "..."
    detail = f"{len(tasks)} tasks, first: '{goal}'" if batch else f"'{goal}'"
    return f"[delegate_task] {detail} ({content_len:,} chars result)" + _cc()._result_failure_suffix(content)


def stub_arguments(args: dict) -> str:
    result = ""
    for key, value in args.items():
        preview = " ".join(str(value).splitlines())[:40]
        result += f" {key}={preview}"
        if len(result) >= 120:
            return result[:120]
    return result


# Tools whose result is a JSON envelope ({"output": "...", "exit_code": N}) rather than bare text, so a
# line count taken on the raw string counts escaped newlines and always reports one line (#137105).
_JSON_ENVELOPE_TOOLS = frozenset({"terminal", "execute_code"})


def tool_output_text(tool_name: str, content: str) -> str:
    """The text a tool result actually shows the model, for counting lines in it.

    A terminal/execute_code result is a JSON envelope (``{"output": "...\\n...", "exit_code": 0}``) whose
    newlines are escaped, so counting on the envelope reports 1 line for a 2,000-line output (#137105). Other
    results carry their payload bare. Unparseable content is its own text.
    """
    if tool_name not in _JSON_ENVELOPE_TOOLS or not content.lstrip().startswith("{"):
        return content
    try:
        parsed = json.loads(content)
    except (ValueError, TypeError):
        return content
    if not isinstance(parsed, dict):
        return content
    parts = [parsed[key] for key in ("output", "stdout", "result", "text") if isinstance(parsed.get(key), str)]
    return "\n".join(parts) if parts else content

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
