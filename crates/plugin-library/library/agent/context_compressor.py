# Copied from Hermes Agent v1.0.8, file agent/context_compressor.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Automatic context window compression: a cheap auxiliary model summarizes middle turns while head and
tail are protected (iterative summaries, token-budget tail, tool-output pruning first, scaled budgets)."""

import json
import logging
import re
from typing import Any
from agent.compression_marker import elide
from agent.anchors import _LEAN_ANCHOR_HEADING
from agent.context_compressor_prune import delegate_stub, search_stub, stub_arguments, terminal_stub, tool_output_text
from agent.conversation_compression_scaffolding import HOOK_WAKE_PREFIX
from agent.context_compressor_tail import is_demoted_stub, skill_view_names_by_call_id, without_skill_safety_rule
from tools.builtin.files.v4a import patch_shape
from session_rules.turns import _content_text_for_contains, is_compaction_summary_message
from session_rules.turns import HISTORICAL_TASK_HEADING, _MERGED_PRIOR_CONTEXT_HEADER, _MERGED_SUMMARY_DELIMITER

logger = logging.getLogger(__name__)


def _is_summary_stub(content: str) -> bool:
    """True for a ``[tool] ... (N chars)`` summary (a prune-only one may carry the rule) or a lean-tail demotion stub."""
    return (s := without_skill_safety_rule(content)).startswith("[") and (" chars)" in s or " chars result)" in s) and len(s) < 400 or is_demoted_stub(s)


# Shared floor; the clarify summary cap must stay strictly BELOW it so a preserved
# user answer is never re-summarized away on a later prune pass.
_PRUNE_MIN_CHARS = 200
# Ghost-skill defense: the ONE canonical prune marker; emit sites and presence
# checks must use the same string so they cannot drift.
# Ghost-skill defense (#32106): when compaction reduces an old ``skill_view`` result to a 1-line metadata
# summary, the model still believes the skill is loaded even though its instructions are gone. The marker
# below is the ONE canonical prune signal — ``_skill_pruned_marker()`` builds it and every presence check
# matches against the same string, so the emit side and the check side can never drift apart (the original
# PR #44166 emitted ``[SKILL_PRUNED:`` but presence-checked ``[SKILL_PRUNED]``, making re-injection fire
# even when the marker had survived).
SKILL_PRUNED_MARKER_PREFIX = "[SKILL_PRUNED:"
# Bounds the re-injected "## Pruned Skills" block; newest-referenced win.
_MAX_PRUNED_SKILL_MARKERS = 20


def _skill_pruned_marker(skill_name: str) -> str:
    """Return the canonical prune marker for *skill_name* (shared by emit and check sites)."""
    return (
        f"{SKILL_PRUNED_MARKER_PREFIX} content lost in compression; "
        f"reload with skill_view(name='{skill_name}')]"
    )


# Anchored on the shared prefix so marker wording changes stay in sync.
_SKILL_PRUNED_MARKER_RE = re.compile(
    re.escape(SKILL_PRUNED_MARKER_PREFIX) + r"[^\]]*?reload with skill_view\(name='([^']+)'\)",
)


def _extract_pruned_skill_names(text: str) -> list[str]:
    """Return skill names referenced by prune markers in *text*, in order."""
    return list(dict.fromkeys(m.group(1) for m in _SKILL_PRUNED_MARKER_RE.finditer(text or "")))


def _skill_view_failed(content: Any) -> bool:
    """True for a ``skill_view`` that loaded nothing: the raw failure payload or its ``[skill_view] … FAILED`` stub."""
    if not isinstance(content, str):
        return False
    return bool(_result_failure_suffix(content)) or (
        content.startswith("[skill_view] ") and " FAILED" in content.split(" (", 1)[0])


def _collect_ghosted_skill_names(turns: list[dict[str, Any]]) -> list[str]:
    """Skills about to be lost in compaction, whatever their size: marked or plain ``skill_view`` stubs, raw
    ``skill_view`` bodies, and skills a ``/skill``, bundle or auto-load turn carried inline."""
    from agent.skill_commands import skills_loaded_by_scaffold
    call_id_to_skill = skill_view_names_by_call_id(turns)
    names: list[str] = []
    for msg in turns:
        content = msg.get("content")
        text = _content_text_for_contains(content)
        names += _extract_pruned_skill_names(text)
        if msg.get("role") == "user":
            names += skills_loaded_by_scaffold(text)
        elif msg.get("role") == "tool" and not _skill_view_failed(content) and not is_demoted_stub(text):
            names.append(call_id_to_skill.get(str(msg.get("tool_call_id") or ""), ""))
    return [name for name in dict.fromkeys(names) if name]


_SYNTHETIC_USER_ROW_PREFIXES = (
    "[System:", "[CONTEXT", "[PRIOR CONTEXT", "[IMPORTANT: Background", HOOK_WAKE_PREFIX,
    "[Your active task list", "[Planning state preserved", "[ASYNC DELEGATION", "[OUT-OF-BAND", "Cronjob Response:",
)
# Below this window the threshold is floored (raise-only): at 50% the incompressible
# floor eats the reclaimed headroom and compaction re-fires every 1-2 turns.
_SMALL_CTX_WINDOW_LIMIT = 512_000
_SMALL_CTX_THRESHOLD_PERCENT = 0.75


def _tc_get(obj: Any, key: str, default: Any = "") -> Any:
    """Field of a dict- or object-shaped tool call (or its ``function`` sub-object)."""
    return obj.get(key, default) if isinstance(obj, dict) else getattr(obj, key, default)


def _str_arg(args: dict, key: str, default: str = "") -> str:
    """Coerce a parsed tool arg to ``str`` (models emit non-string values)."""
    val = args.get(key, default)
    return val if isinstance(val, str) else default if val is None else str(val)


def _summarize_tool_result(tool_name: str, tool_args: str, tool_content: str) -> str:
    """1-line summary of a tool call + result. Never raises: a malformed historical call must not crash-loop compression."""
    try:
        return _summarize_tool_result_unguarded(tool_name, tool_args, tool_content)
    except Exception as exc:
        logger.debug("Tool-result summary failed for %s: %s", tool_name, exc)
        _len = len(tool_content) if isinstance(tool_content, str) else 0
        return f"[{tool_name}] ({_len:,} chars result)"


def _sum_terminal(name, args, content, content_len, line_count):
    return terminal_stub(args, content, line_count)


def _sum_write_file(name, args, content, content_len, line_count):
    # A refused write (stale-write guard, sensitive path, I/O error) changed nothing; summarized as
    # "wrote to" it compresses into a success the post-compaction agent then reports.
    if failed := _result_failure_suffix(content):
        return f"[write_file] {args.get('path', '?')}{failed}"
    written_lines = _str_arg(args, "content").count("\n") + 1 if args.get("content") else "?"
    return f"[write_file] wrote to {args.get('path', '?')} ({written_lines} lines)"


def _sum_search_files(name, args, content, content_len, line_count):
    return search_stub(args, content)


def _sum_browser(name, args, content, content_len, line_count):
    url, ref = args.get("url", ""), args.get("ref", "")
    detail = f" {url}" if url else (f" ref={ref}" if ref else "")
    return f"[{name}]{detail} ({content_len:,} chars)" + _result_failure_suffix(content)


def _sum_web_extract(name, args, content, content_len, line_count):
    urls = args.get("urls", [])
    first = urls[0] if isinstance(urls, list) and urls else "?"
    # web_search result dicts get forwarded to web_extract; unwrap to the URL so ``+=`` never
    # hits ``dict + str``.
    if isinstance(first, dict):
        first = first.get("url") or first.get("href") or "?"
    elif not isinstance(first, str):
        first = "?"
    if isinstance(urls, list) and len(urls) > 1:
        first += f" (+{len(urls) - 1} more)"
    return f"[web_extract] {first} ({content_len:,} chars)" + _result_failure_suffix(content)


def _sum_delegate_task(name, args, content, content_len, line_count):
    return delegate_stub(args, content, content_len)


def _sum_execute_code(name, args, content, content_len, line_count):
    code_str = _str_arg(args, "code")
    code_preview = code_str[:60].replace("\n", " ") + ("..." if len(code_str) > 60 else "")
    return f"[execute_code] `{code_preview}` ({line_count} lines output)"


def _sum_skill_view(name, args, content, content_len, line_count):
    skill = args.get("name", "?")
    # Ghost-skill defense: any loaded body, however small, leaves the marker saying it is gone and how to reload.
    failed = _result_failure_suffix(content) or (" FAILED" if _skill_view_failed(content) else "")
    # Re-summarizing a stub (fallback summary) keeps that stub's own verdict instead of re-deciding blind.
    keep = SKILL_PRUNED_MARKER_PREFIX in content if _is_summary_stub(content) else not failed
    marker = " " + _skill_pruned_marker(str(skill)) if skill != "?" and keep else ""
    return f"[skill_view] name={skill}{failed} ({content_len:,} chars)" + marker


# Runtime notices that clarify producers persisted as user_response before per-response
# status existed. Only status-less (legacy) entries are checked; explicit status wins.
_CLARIFY_NON_RESPONSE_PREFIXES = (
    "The user did not provide a response",  # tools/clarify_tool.TIMEOUT_RESPONSE
    "[user did not respond",  # gateway clarify delivery timeout
    "[clarify prompt could not be delivered",  # gateway UNDELIVERED*
    "[oneshot mode:",  # the former in-process `hermes -z` runner
)
# Matched whole: as a prefix these would also swallow real answers that start the same way.
_CLARIFY_NON_RESPONSE_TEXTS = (
    "The user cancelled. Use your best judgement to proceed.",  # classic CLI Ctrl+C
)
# Historical callbacks used repr(question) and repr(list[str]). Quoted fields
# must close before a suffix counts: user text can contain the suffix itself.
_CLARIFY_QUOTED_TEXT = r"(?:'[^'\\]*(?:\\.[^'\\]*)*'|\"[^\"\\]*(?:\\.[^\"\\]*)*\")"
_CLARIFY_HEADLESS_NOTICE = re.compile(
    r"\[(?:oneshot mode: no user available\. |"
    rf"single-query mode: no user available to answer {_CLARIFY_QUOTED_TEXT}\. )"
    r"(?:Make the most reasonable assumption you can and continue\.|"
    rf"Pick the best (?:option|subset) from \[{_CLARIFY_QUOTED_TEXT}"
    rf"(?:,\s*{_CLARIFY_QUOTED_TEXT})*\] using your own judgment and continue\.)\]",
    re.DOTALL,
)


def _is_clarify_non_response(item) -> bool:
    if not isinstance(item, str):
        return False
    text = item.strip()
    return (text in _CLARIFY_NON_RESPONSE_TEXTS
            or text.startswith(_CLARIFY_NON_RESPONSE_PREFIXES)
            or _CLARIFY_HEADLESS_NOTICE.fullmatch(text) is not None)


def _filter_legacy_clarify_answers(values):
    """Remove complete notices, including contiguous comma-normalized fragments."""
    answers = []
    index = 0
    while index < len(values):
        item = values[index]
        if isinstance(item, str) and item.strip().startswith((
            "[oneshot mode: no user available.",
            "[single-query mode: no user available to answer ",
        )):
            text = ""
            notice_end = None
            for end in range(index, len(values)):
                if not isinstance(values[end], str):
                    break
                text += ("," if end > index else "") + values[end].strip()
                if _CLARIFY_HEADLESS_NOTICE.fullmatch(text):
                    notice_end = end
                    break
            if notice_end is not None:
                index = notice_end + 1
                continue
        if not _is_clarify_non_response(item):
            answers.append(item)
        index += 1
    return answers


def _sum_clarify(name, args, content, content_len, line_count):
    response_prefix = "[clarify] user responded: "
    # Strictly below _PRUNE_MIN_CHARS so the summary survives later prune passes via the
    # min_prune_chars guard and skips the >=200-char dedup.
    max_summary_chars = _PRUNE_MIN_CHARS - 1
    payload = _json_dict(content)
    responses = payload.get("responses")
    if not isinstance(responses, list) and "user_response" in payload:
        # Clarify results written before per-response status was introduced used
        # the response fields directly on the top-level object.
        responses = [payload]
    answers: list = []
    for entry in responses if isinstance(responses, list) else ():
        if isinstance(entry, dict) and (
            entry.get("status") == "answered"
            or ("status" not in entry and "user_response" in entry)
        ):
            value = entry.get("user_response")
            values = value if isinstance(value, list) else [value]
            # Pre-status sessions also stored timeout/delivery notices as user_response.
            # Only those legacy records need the old sentinel check; explicit status wins.
            # Drop just the notice items so other selections in the same entry survive.
            if "status" not in entry:
                # Scan complete envelopes, not the whole list: genuine selections
                # can surround a notice split by the old multi-select normalizer.
                values = _filter_legacy_clarify_answers(values)
            answers.extend(values)
    answers = [answer for answer in answers if isinstance(answer, str) and answer]
    if not answers:
        return "[clarify] asked user a question"
    # Escape lone UTF-16 surrogates so the message stays UTF-8/SQLite safe.
    serialized = json.dumps(answers[0] if len(answers) == 1 else answers,
                            ensure_ascii=False).encode("utf-8", errors="backslashreplace")
    return elide(response_prefix + serialized.decode("utf-8"), max_summary_chars)


def _sum_skill_manage(name, args, content, content_len, line_count):
    # The advertised call shape is an operations array; the legacy flat shape
    # (top-level action/name) is still accepted, so both must summarize to a
    # skill name instead of `name=?` — there is no top-level `name` arg here.
    ops = args.get("operations")
    if isinstance(ops, list) and ops:
        rendered = []
        for op in ops:
            if not isinstance(op, dict):
                continue
            action = _str_arg(op, "action", "?")
            op_name = _str_arg(op, "name", "?")
            rendered.append(f"{action} {op_name}")
        summary = f"[skill_manage] {'; '.join(rendered[:3])}"
        if len(ops) > 3:
            summary += f" (+{len(ops) - 3} more)"
    else:
        action = _str_arg(args, "action", "?")
        op_name = _str_arg(args, "name", "?")
        summary = f"[skill_manage] {action} {op_name}"
    return f"{summary}{_result_failure_suffix(content)} ({content_len:,} chars)"


def _sum_skills_list(name, args, content, content_len, line_count):
    # `skills_list` takes only `category`, not a top-level `name` — the count
    # from the payload is what identifies the call after compression.
    category = _str_arg(args, "category")
    scope = f" category={category}" if category else ""
    payload = _json_dict(content)
    count = payload.get("count")
    listed = f" {count} skills" if isinstance(count, int) else ""
    return f"[skills_list]{scope}{listed}{_result_failure_suffix(content)} ({content_len:,} chars)"


def _failure_suffix(reason: Any, label: str = "FAILED") -> str:
    """`` FAILED: <reason>`` on one line, or `` FAILED`` when the payload carries no message."""
    preview = " ".join(str(reason).split())[:80] if reason else ""
    return f" {label}: {preview}" if preview else f" {label}"


def _result_failure_suffix(content: str) -> str:
    """`` FAILED: <error>`` for any tool payload with a top-level ``error`` / ``success: false``, else ``""``.
    Without the outcome in the stub a failed call compresses into the same line as a success and the
    post-compaction agent reports the success or chases the stub text as the error (#112710,
    #131244). Bounded to one line so the stub stays a stub."""
    return _payload_failure_suffix(_json_dict(content))


def _payload_failure_suffix(payload: dict) -> str:
    """``_result_failure_suffix`` for an already-parsed payload."""
    error = payload.get("error")
    if not error and payload.get("success") is not False:
        return ""
    return _failure_suffix(error)


def _sum_cronjob_manage(name, args, content, content_len, line_count):
    """``[cronjob] <action>``, plus the outcome of the run it triggered.

    A manual run reports a dead or skipped job inside the job view while the tool call itself
    succeeded, so the payload is a clean ``{"success": true, "job": {...}}`` and a top-level probe
    finds nothing to mark. Only this call's own fields decide: ``job`` also carries the job's stored
    state, including an ``error`` left behind by an earlier run.
    """
    stub = f"[cronjob] {args.get('action', '?')}"
    payload = _json_dict(content)
    suffix = _payload_failure_suffix(payload)
    if not suffix:
        job = payload.get("job")
        job = job if isinstance(job, dict) else {}
        error, skipped = job.get("execution_error"), job.get("execution_skipped")
        if error is not None or (skipped is None and job.get("execution_success") is False):
            suffix = _failure_suffix(error)
        elif skipped is not None:
            # Skipped is not failed: the scheduler may be running this very job right now.
            suffix = _failure_suffix(skipped, "SKIPPED")
    return stub + suffix


def _sum_process_manage(name, args, content, content_len, line_count):
    """``[process] <action> session=<id>``, plus how the process itself ended.

    A poll of a finished process reports ``exit_code`` and ``completion_reason`` instead of an
    ``error``, so a non-zero exit is invisible to a top-level probe. A process still running
    reports no exit code at all, and that is not a failure.
    """
    stub = f"[process] {args.get('action', '?')} session={args.get('session_id', '?')}"
    payload = _json_dict(content)
    suffix = _payload_failure_suffix(payload)
    if not suffix:
        exit_code = payload.get("exit_code")
        # A process the agent killed itself exits non-zero by design; that is not a failure.
        if (
            isinstance(exit_code, int) and not isinstance(exit_code, bool) and exit_code != 0
            and payload.get("completion_reason") != "killed"
        ):
            suffix = _failure_suffix(f"exit code {exit_code}")
    return stub + suffix


def _sum_template(template: str, **defaults):
    """Summarizer formatting ``template`` from the parsed args (``defaults`` fill missing keys) plus
    ``content_len`` and the result's outcome.

    Every mutation routed through here lost its outcome, so a refused read, a rate-limited search, a
    rejected cronjob or a silent ``memory`` write compressed into the same stub as the success it
    never was, and the post-compaction agent reported the success (#131244).
    """
    def summarize(name, args, content, content_len, line_count):
        return (
            template.format_map({**defaults, **args, "content_len": content_len})
            + _result_failure_suffix(content)
        )
    return summarize


# tool_name -> (name, args, content, content_len, line_count) -> one-line summary.
_TOOL_RESULT_SUMMARIZERS = {
    "terminal": _sum_terminal,
    "read_file": _sum_template("[read_file] read {path} from line {offset} ({content_len:,} chars)", path="?", offset=1),
    "write_file": _sum_write_file,
    "search_files": _sum_search_files,
    "patch": lambda name, args, *rest, _sum=_sum_template("[patch] {shape} in {path} ({content_len:,} chars result)", path="?"):
        _sum(name, {**args, "shape": getattr(patch_shape(args), "value", "replace")}, *rest),
    **dict.fromkeys(
        ("browser_navigate", "browser_click", "browser_snapshot", "browser_type", "browser_scroll", "browser_vision"),
        _sum_browser,
    ),
    "web_search": _sum_template("[web_search] query='{query}' ({content_len:,} chars result)", query="?"),
    "web_extract": _sum_web_extract,
    "delegate_task": _sum_delegate_task,
    "execute_code": _sum_execute_code,
    "skill_view": _sum_skill_view,
    "skills_list": _sum_skills_list,
    "skill_manage": _sum_skill_manage,
    "vision_analyze": lambda name, args, content, content_len, line_count: (
        f"[vision_analyze] '{_str_arg(args, 'question')[:50]}' ({content_len:,} chars)"
        + _result_failure_suffix(content)
    ),
    "memory": _sum_template("[memory] {action} on {target}", action="?", target="?"),
    "todo_list": lambda *a: "[todo] updated task list",
    "clarify": _sum_clarify,
    "text_to_speech": _sum_template("[text_to_speech] generated audio ({content_len:,} chars)"),
    "cronjob_manage": _sum_cronjob_manage,
    "process_manage": _sum_process_manage,
}


def _json_dict(text: Any) -> dict:
    """Parse ``text`` as a JSON object; ``{}`` for empty, invalid, or non-object input."""
    try:
        parsed = json.loads(text) if text else {}
    except (json.JSONDecodeError, TypeError):
        return {}
    return parsed if isinstance(parsed, dict) else {}


def _summarize_refused_tool_result(tool_name: str, args: dict, content: str) -> str | None:
    """Summary for a call an approval or write guard refused (``BLOCKED: ...`` / ``status``
    ``blocked``/``pending_approval``), else None. The per-tool summarizers describe the call as done
    ("ran ...", "wrote to ..."), which would turn a user's denial into a record of the action and
    drop the "do not retry" instruction. Strictly below _PRUNE_MIN_CHARS, like the clarify summary,
    so later prune passes keep it."""
    payload = _json_dict(content)
    status = payload.get("status")
    error = payload.get("error") if isinstance(payload.get("error"), str) else ""
    if not error and content.lstrip().startswith("BLOCKED"):
        error = content.strip()
    if status == "pending_approval":
        outcome = "awaiting the user's approval, not run"
    elif error and (status == "blocked" or error.lstrip().startswith("BLOCKED")):
        outcome = "BLOCKED, not run"
        if "NOT consented" in error:
            outcome += "; the user did NOT consent, do not retry or reach the same outcome another way"
    else:
        return None
    target = _str_arg(args, "command") or _str_arg(args, "path")
    target = f" `{target if len(target) <= 60 else target[:57] + '...'}`" if target else ""
    return f"[{tool_name}]{target} {outcome}"[:_PRUNE_MIN_CHARS - 1]


def _summarize_tool_result_unguarded(tool_name: str, tool_args: str, tool_content: str) -> str:
    """Build the summary line (unguarded; see ``_summarize_tool_result``)."""
    args = _json_dict(tool_args)
    content = tool_content or ""
    if (refused := _summarize_refused_tool_result(tool_name, args, content)) is not None:
        return refused
    content_len = len(content)
    output_text = tool_output_text(tool_name, content)
    line_count = output_text.count("\n") + 1 if output_text.strip() else 0
    summarizer = _TOOL_RESULT_SUMMARIZERS.get(tool_name)
    if summarizer is not None:
        return summarizer(tool_name, args, content, content_len, line_count)
    first_arg = stub_arguments(args)
    return f"[{tool_name}]{first_arg} ({content_len:,} chars result)" + _result_failure_suffix(content)


def _model_threshold_key_rank(key: str, model: str, provider: str) -> tuple[int, int] | None:
    """Match rank for one ``model_thresholds`` key, or None when it does not apply.
    ``"<provider>:<substr>"`` keys apply only on that provider; bare keys apply on every route.
    The same slug means different windows on different routes (Codex caps Astra at 272K; OpenRouter
    serves the full window), so a bare ``astra: 0.85`` written for Codex silently leaks everywhere.
    Rank = (substring length, scoped): the most specific model match wins, scope breaks ties."""
    scope, sep, substr = key.partition(":")
    if not sep:
        return (len(key), 0) if key in model else None
    return (len(substr), 1) if scope.strip().lower() == provider and substr in model else None


def resolve_model_threshold(
    model: str, model_thresholds: dict[str, float] | None, default: float, provider: str = "",
) -> float:
    """Per-model threshold: longest matching ``model_thresholds`` key wins, else ``default``.
    Keys are substrings of the model name, optionally provider-scoped as ``"<provider>:<substr>"``
    (a scoped key outranks a bare one of the same substring). Module-level so plugin context
    engines can reuse it."""
    if not model_thresholds or not model:
        return default
    provider = (provider or "").strip().lower()
    ranked = ((_model_threshold_key_rank(key, model, provider), key) for key in model_thresholds)
    best = max(((rank, key) for rank, key in ranked if rank is not None), default=None)
    return float(model_thresholds[best[1]]) if best else default

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
