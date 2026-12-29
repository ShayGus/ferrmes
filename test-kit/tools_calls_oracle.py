"""Asks Hermes v1.0.8 what is right for the tool calls, tool results and browser texts of the Rust package `ferrmes-tools`.

    tools_calls_oracle.py HERMES answers FILE      prints FILE with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. FILE is one of these in `crates/tools/tests/hermes`: `calls_and_repair.json`,
`results_and_limits.json` or `browser_input.json`.

A file has lists of cases. The name of a list says which function answers its cases, and this program writes the answer
of a case to its "expected". To add a case, write it without one. The lists under "tables" have no cases: they are what
Hermes itself has.

A tool call in a case has the names of the Rust type: "id", "call_id", "response_item_id", "name", "arguments",
"extra_content" and "thought_signature". A long text in a case can be a list of a text and a number: the text comes
that many times. A list of such parts is one text too. See `text`.

The cases are the ones of the tests of Hermes (MIT, see HERMES-LICENSE) and some more.
"""

import contextlib
import copy
import json
import logging
import os
import re
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)

from agent import (
    conversation_loop,
    display,
    message_sanitization,
    redact_secret_sources,
    redact_vault_values,
    tool_dispatch_helpers,
    tool_executor,
    turn_failure_copy,
    turn_tool_round,
)
from agent.chat_completion_helpers import _assistant_tool_call_dict
from agent.redact_browser_input import mask_typed_browser_text
from agent.subagents import config as subagent_config
from agent.subagents import spawn
from agent.transports.video_read import VIDEO_READ_TOOL
from agent.turn_tool_validation import validate_tool_calls as hermes_validate_tool_calls
from hermes_cli.observability import shared_metrics_model
from hermes_constants import get_hermes_home
from run_agent import AIAgent
from session_rules import media
from session_rules.turns import coalesce_tool_call_id
from tools import calls as tool_calls
from tools import registry as tool_registry
from tools import results as tool_results
from tools.registry import registry
from utils.files import fast_safe_load

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}


class Lines(logging.Handler):
    """The log of the asked functions, as lists of level, logger and text."""

    def __init__(self):
        super().__init__()
        self.lines = []

    def emit(self, record):
        self.lines.append([record.levelname, record.name, record.getMessage()])


@contextlib.contextmanager
def logged(level=logging.INFO):
    lines, root = Lines(), logging.getLogger()
    before = root.level
    root.addHandler(lines)
    root.setLevel(level)
    try:
        yield lines.lines
    finally:
        root.removeHandler(lines)
        root.setLevel(before)


def text(given):
    """The text of a case: a text, or a list of texts and of pairs `[text, times]`."""
    if isinstance(given, str):
        return given
    return "".join(part if isinstance(part, str) else part[0] * part[1] for part in given)


# --- calls_and_repair.json ---

CALL_FIELDS = ("call_id", "response_item_id", "extra_content")


def call_of(given):
    """A call as the packages of the providers give it to Hermes."""
    function = SimpleNamespace(name=given["name"], arguments=given.get("arguments", ""))
    if "thought_signature" in given:
        function.thought_signature = given["thought_signature"]
    fields = {key: given[key] for key in CALL_FIELDS if key in given}
    return SimpleNamespace(id=given["id"], type="function", function=function, **fields)


def calls_of(case):
    return [call_of(given) for given in case["calls"]]


def ids(calls):
    return [{"id": call.id, "call_id": getattr(call, "call_id", None)} for call in calls]


def agent_for(offered):
    """The methods of the agent of Hermes, without its connections. `tests/agent/test_provider_id_mint_normalization.py`
    makes its agent in this way."""
    agent = AIAgent.__new__(AIAgent)
    agent.provider, agent.model, agent.session_id, agent.tools = "nous", "m", "s1", []
    agent.valid_tool_names = set(offered)
    agent.log_prefix = ""
    agent.quiet_mode, agent.verbose_logging = True, False
    agent._invalid_tool_retries = agent._invalid_json_retries = 0
    agent._vprint = agent._buffer_vprint = lambda *_, **__: None
    agent._flush_status_buffer = lambda: None
    agent._build_assistant_message = lambda _message, _reason: {"role": "assistant", "content": ""}
    agent._persist_session = agent._cleanup_task_resources = lambda *_: None
    return agent


@contextlib.contextmanager
def registered(names):
    with (
        mock.patch.object(registry, "get_all_tool_names", lambda: sorted(names)),
        mock.patch.object(shared_metrics_model, "record_tool_call_quality", lambda *_, **__: None),
    ):
        yield


def results_in(messages):
    return [[row["tool_call_id"], row["name"], row["content"]] for row in messages if row["role"] == "tool"]


def validate_tool_calls(case):
    """The answers of the model in one turn, one after the other. The agent counts its strikes over them."""
    agent, answers = agent_for(case["offered"]), []
    with registered(case["registered"]), logged() as lines:
        for answer in case["answers"]:
            taken = [{"id": call_id, "function": {}} for call_id in answer.get("taken", [])]
            messages = [{"role": "assistant", "tool_calls": taken}]
            message = SimpleNamespace(content="", tool_calls=calls_of(answer))
            verdict = hermes_validate_tool_calls(
                agent, message, answer["finish_reason"], messages=messages, conversation_history=[],
                api_call_count=1, effective_task_id="t1")
            result = verdict.result or {}
            answers.append({
                "action": verdict.action,
                "mixed": verdict.action == "ok" and verdict.mixed_invalid_batch,
                "final_response": result.get("final_response"),
                "failure_reason": result.get("failure_reason"),
                "results": results_in(messages[1:]) if verdict.action == "continue" else [],
                "has_new_rows": verdict.action == "continue" and len(messages) > 1,
                "calls": [
                    {"id": call.id, "name": call.function.name, "arguments": call.function.arguments}
                    for call in message.tool_calls
                ],
                "strikes": [agent._invalid_tool_retries, agent._invalid_json_retries],
            })
    return {"answers": answers, "log": lines}


class Staged(BaseException):
    """Ends a round of Hermes where it would save the call and run the tools."""


def invalid_name_results(case):
    """What `run_tool_round` writes for the unknown names of a batch, before it runs the others."""
    agent, messages = agent_for(case["offered"]), []

    def stop(*_):
        raise Staged

    agent._flush_messages_to_session_db = stop
    row = ({"role": "assistant", "content": ""}, False)
    with registered(case["registered"]), mock.patch.object(turn_tool_round, "stage_tool_call_message", lambda *_, **__: row):
        with contextlib.suppress(Staged):
            turn_tool_round.run_tool_round(
                agent, assistant_message=SimpleNamespace(content="", tool_calls=calls_of(case)),
                finish_reason="tool_calls", messages=messages, conversation_history=[], api_call_count=1,
                effective_task_id="t1", user_message="", system_message="", active_system_prompt="",
                compression_attempts=0, max_compression_attempts=1, final_response=None, failed=False,
                _turn_exit_reason=None, truncated_tool_call_retries=0, current_turn_user_idx=0)
    return results_in(messages)


def uniquify_tool_call_ids(case):
    calls = calls_of(case)
    with logged() as lines:
        message_sanitization.uniquify_tool_call_ids(calls, taken=case["taken"])
    return {"ids": ids(calls), "log": lines}


def normalize_provider_tool_call_ids(case):
    calls = calls_of(case)
    with logged() as lines:
        message_sanitization.normalize_provider_tool_call_ids(calls)
    return {"ids": ids(calls), "log": lines}


def fill_missing_call_ids(case):
    calls = calls_of(case)
    turn_tool_round._fill_missing_call_ids(AIAgent, calls)
    return ids(calls)


def kept(case, calls, filtered):
    with logged() as lines:
        left = filtered(calls)
    return {"kept": [case["calls"][calls.index(call)]["id"] for call in left], "log": lines}


def cap_delegate_task_calls(case):
    with mock.patch.object(spawn, "_get_max_concurrent_children", lambda: case["max_children"]):
        return kept(case, calls_of(case), AIAgent._cap_delegate_task_calls)


def deduplicate_tool_calls(case):
    return kept(case, calls_of(case), AIAgent._deduplicate_tool_calls)


def repair_tool_call_arguments(case):
    with logged() as lines:
        return {"arguments": message_sanitization._repair_tool_call_arguments(case["arguments"], "terminal"), "log": lines}


def parse_tool_arguments(case):
    arguments, error = tool_executor._parse_tool_arguments(case["arguments"])
    return {"error": error} if error else {"arguments": arguments}


def with_registered(ask):
    def answer(case):
        with registered(case["registered"]):
            return ask(case)
    return answer


def handle_function_call(case):
    """The registry only has the tools of the case, and each of them returns its name and its arguments."""
    def dispatch(name, args, **_):
        if name in case["tools"]:
            return json.dumps({"ran": name, "args": args}, ensure_ascii=False)
        return registry.dispatch(name, args)
    with mock.patch.object(tool_calls, "dispatch_registry", lambda name, args, _ids, kwargs: dispatch(name, args, **kwargs)):
        return tool_calls.handle_function_call(case["name"], copy.deepcopy(case["args"]))


def json_loads(case):
    try:
        value = json.loads(case["text"])
    except json.JSONDecodeError as error:
        return {"error": str(error)}
    return {
        "compact": json.dumps(value, separators=(",", ":")),
        "sorted": json.dumps(value, sort_keys=True),
    }


def json_dumps(case):
    value = case["value"]
    return {
        "spaces": json.dumps(value, ensure_ascii=False),
        "sorted_compact": json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")),
    }


def json_dumps_lines(case):
    value = json.loads(case["text"])
    return {
        "sorted_indent_1": json.dumps(value, ensure_ascii=False, indent=1, sort_keys=True),
        "indent_2": json.dumps(value, ensure_ascii=False, indent=2),
    }


def calls_tables():
    return {
        "legacy_aliases": tool_calls._LEGACY_TOOL_ALIASES,
        "agent_loop_tools": sorted(tool_calls._AGENT_LOOP_TOOLS),
        "max_concurrent_children": subagent_config._DEFAULT_MAX_CONCURRENT_CHILDREN,
        "video_read_tool": VIDEO_READ_TOOL,
        "truncated_copy": turn_failure_copy.site_copy("truncated"),
        "truncated_unreported_copy": turn_failure_copy.site_copy("truncated_unreported"),
    }


# --- results_and_limits.json ---


def number(value):
    """JSON has no infinity."""
    return "inf" if value == float("inf") else value


def registry_with(sizes):
    tools = tool_registry.ToolRegistry()
    for name, size in sizes.items():
        size = float(size) if size == "inf" else size
        tools.register(name, "tests", {"description": name}, lambda _args: "", max_result_size_chars=size)
    return mock.patch.object(tool_results, "registry", tools)


def resolve_threshold(case):
    with registry_with(case["registered"]):
        return number(tool_results.BudgetConfig(**case["config"]).resolve_threshold(case["tool"]))


def budget_for_context_window(case):
    config = {"tool_budget": {"mcp_result_size_chars": case["mcp_result_size"]}}
    with mock.patch("hermes_cli.config.load_config_readonly", lambda: config):
        budget = tool_results.budget_for_context_window(case["context_length"])
    return [budget.default_result_size, budget.turn_budget, budget.preview_size, budget.mcp_result_size]


def output_limits(case):
    tool_results._reset_tool_output_limits_cache()
    with mock.patch("hermes_cli.config.load_config", lambda: fast_safe_load(case["config"])):
        limits = tool_results.get_tool_output_limits()
    return [limits["max_bytes"], limits["max_lines"], limits["max_line_length"]]


@contextlib.contextmanager
def known_keys(case):
    """The home of the case has these keys from a password manager and from the vault of the browser."""
    redact_secret_sources.publish_secret_source_values(get_hermes_home(), case["sources"])
    for value in case["vault"]:
        redact_vault_values.register_vault_redaction_value(value)
    try:
        yield
    finally:
        redact_secret_sources.publish_secret_source_values(get_hermes_home(), {})
        redact_vault_values.clear_vault_redaction_values()


def truncate_head_tail(case):
    with known_keys(case):
        return tool_results.truncate_head_tail(text(case["text"]), case["max_chars"], label=case["label"])


def redact_secret_source_content(case):
    with known_keys(case):
        return tool_dispatch_helpers._redact_secret_source_content(case["content"])


def content_of(given):
    """The content of a result: a text, or parts where some have a text."""
    if not isinstance(given, list) or not all(isinstance(part, dict) or part == 7 for part in given):
        return text(given)
    return [
        {**part, "text": text(part["text"])} if isinstance(part, dict) and isinstance(part.get("text"), list) else part
        for part in given
    ]


def in_home(ask):
    """Runs in a new Hermes home. The answer also has the files and the log lines, with `HOME` for the path. The
    number of saved characters counts the path too, so it changes to the one for `HOME`."""
    def answer(case):
        with tempfile.TemporaryDirectory() as folder, mock.patch.dict(os.environ, {"HERMES_HOME": folder}):
            home = Path(folder)
            if not case["has_folder"]:
                (home / "cache").write_text("")
            with logged() as lines:
                result = ask(case)
            files = {
                path.relative_to(home).as_posix(): path.read_text("utf-8")
                for path in sorted(home.glob("cache/*/*"))
            }
            for line in lines:
                if "persisted a text part" in line[2]:
                    line[2] = re.sub(r"-?\d+(?= chars\)$)", lambda saved: str(int(saved[0]) + len(folder) - 4), line[2])
            return json.loads(json.dumps({"result": result, "files": files, "log": lines}).replace(folder, "HOME"))
    return answer


def maybe_persist_tool_result(case):
    with registry_with(case["registered"]):
        return tool_results.maybe_persist_tool_result(
            text(case["content"]), case["tool"], case["id"], None, tool_results.BudgetConfig(**case["config"]),
            case["threshold"])


def persist_multimodal_text_parts(case):
    result = {"_multimodal": True, "content": content_of(case["content"]), "text_summary": text(case["text_summary"])}
    result = tool_executor._persist_multimodal_text_parts(
        result, case["tool"], case["id"], None, tool_results.BudgetConfig(**case["config"]))
    return [result["content"], result["text_summary"]]


def enforce_turn_budget(case):
    messages = [{**message, "content": content_of(message["content"])} for message in case["messages"]]
    tool_results.enforce_turn_budget(messages, None, tool_results.BudgetConfig(**case["config"]))
    return [message["content"] for message in messages]


def spillover_retention_hours(case):
    with tempfile.TemporaryDirectory() as folder, mock.patch.dict(os.environ, {"HERMES_HOME": folder}):
        (Path(folder) / "config.yaml").write_text(json.dumps(case["config"]))
        return tool_results._spillover_retention_hours()


def results_tables():
    return {
        "numbers": [
            tool_results.CHARS_PER_TOKEN, tool_results.DEFAULT_RESULT_SIZE_CHARS, tool_results.DEFAULT_TURN_BUDGET_CHARS,
            tool_results.DEFAULT_PREVIEW_SIZE_CHARS, tool_results.DEFAULT_MCP_RESULT_SIZE_CHARS,
            tool_results._TOOL_ERROR_MAX_LEN, tool_results.HEAD_RATIO,
        ],
        "texts": [
            tool_results.MCP_TOOL_PREFIX, tool_results.PERSISTED_OUTPUT_TAG, tool_results.PERSISTED_OUTPUT_CLOSING_TAG,
            tool_results.GUARDRAIL_REFUSAL_KEY,
        ],
        "file_mutating_tools": sorted(tool_results.FILE_MUTATING_TOOL_NAMES),
        "pinned_thresholds": {name: number(size) for name, size in sorted(tool_results.PINNED_THRESHOLDS.items())},
    }


ANSWERS = {
    "calls_and_repair.json": {
        "tables": calls_tables,
        "canonical_tool_name": lambda case: tool_executor._canonical_tool_name(case["name"]),
        "fold_tool_name": lambda case: conversation_loop._fold_tool_name(case["name"]),
        "repair_tool_call_name": lambda case: agent_for(case["offered"])._repair_tool_call(case["name"]),
        "suggest_tool_name": lambda case: conversation_loop._suggest_tool_name(
            case["name"], case["offered"], case["registered"]),
        "invalid_tool_name_error_content": with_registered(
            lambda case: conversation_loop._invalid_tool_name_error_content(case["name"], case["offered"])),
        "parse_tool_arguments": parse_tool_arguments,
        "repair_tool_call_arguments": repair_tool_call_arguments,
        "deterministic_call_id": lambda case: message_sanitization.deterministic_call_id(
            case["name"], case["arguments"], case["index"]),
        "coalesce_tool_call_id": lambda case: coalesce_tool_call_id({"call_id": case["call_id"], "id": case["id"]}),
        "uniquify_tool_call_ids": uniquify_tool_call_ids,
        "normalize_provider_tool_call_ids": normalize_provider_tool_call_ids,
        "fill_missing_call_ids": fill_missing_call_ids,
        "cap_delegate_task_calls": cap_delegate_task_calls,
        "deduplicate_tool_calls": deduplicate_tool_calls,
        "stored_call": lambda case: _assistant_tool_call_dict(AIAgent, call_of(case["call"]), case["index"]),
        "validate_tool_calls": validate_tool_calls,
        "invalid_name_results": invalid_name_results,
        "handle_function_call": handle_function_call,
        "json_loads": json_loads,
        "json_dumps": json_dumps,
        "json_dumps_lines": json_dumps_lines,
        "format_with_commas": lambda case: f"{case['number']:,}",
    },
    "results_and_limits.json": {
        "tables": results_tables,
        "resolve_threshold": resolve_threshold,
        "budget_for_context_window": budget_for_context_window,
        "output_limits": output_limits,
        "head_tail_split": lambda case: tool_results.head_tail_split(case["budget"]),
        "truncation_notice": lambda case: tool_results.truncation_notice(
            case["omitted"], case["total"], label=case["label"], unit=case["unit"]),
        "truncate_head_tail": truncate_head_tail,
        "generate_preview": lambda case: tool_results.generate_preview(text(case["text"]), case["max_chars"]),
        "pageable_text": lambda case: tool_results._pageable_text(text(case["content"]))._asdict(),
        "pageable_archive_text": lambda case: tool_results.pageable_archive_text(
            text(case["raw"]), case["path"], case["max_line_length"]),
        "safe_result_filename": lambda case: tool_results._safe_result_filename(case["id"], case["ext"]),
        "build_persisted_message": lambda case: tool_results._build_persisted_message(
            case["preview"], case["has_more"], case["original_size"], case["file_path"]),
        "extract_persisted_path": lambda case: tool_results.extract_persisted_path(case["content"]),
        "expired_archive_fields": lambda case: tool_results.expired_archive_fields(case["path"]),
        "archive_refs_in_text": lambda case: sorted(media.archive_refs_in_text(case["text"])),
        "spillover_retention_hours": spillover_retention_hours,
        "maybe_persist_tool_result": in_home(maybe_persist_tool_result),
        "persist_multimodal_text_parts": in_home(persist_multimodal_text_parts),
        "enforce_turn_budget": in_home(enforce_turn_budget),
        "redact_secret_source_content": redact_secret_source_content,
        "redact_tool_args_for_display": lambda case: display.redact_tool_args_for_display(case["tool"], case["args"]),
        "is_guardrail_refusal": lambda case: tool_results.is_guardrail_refusal(case["result"]),
        "has_failure_marker": lambda case: tool_results.has_failure_marker(text(case["result"])),
        "is_rate_limited": lambda case: tool_results.is_rate_limited(text(case["result"])),
        "shape_failure_error": lambda case: tool_results.shape_failure_error(case["data"]),
        "file_mutation_result_landed": lambda case: tool_results.file_mutation_result_landed(case["tool"], case["result"]),
        "detect_tool_failure": lambda case: display._detect_tool_failure(case["tool"], case["result"]),
        "sanitize_tool_error": lambda case: tool_results._sanitize_tool_error(text(case["text"])),
        "tool_error": lambda case: tool_registry.tool_error(text(case["message"]), **case["extra"]),
        "bound_error_text": lambda case: tool_registry._bound_error_text(text(case["text"])),
        "bound_json_error_result": lambda case: tool_registry._bound_json_error_result(text(case["result"])),
    },
    "browser_input.json": {
        "mask_typed_browser_text": lambda case: mask_typed_browser_text(text(case["code"])),
    },
}


def as_json(value):
    return json.dumps(value, ensure_ascii=False)


def written(answered):
    """One line for each case."""
    parts = []
    for name, part in answered.items():
        if name == "tables":
            parts.append(f'"{name}": {{\n' + ",\n".join(f'"{key}": {as_json(table)}' for key, table in part.items()) + "\n}")
        elif isinstance(part, list):
            parts.append(f'"{name}": [\n' + ",\n".join(map(as_json, part)) + "\n]")
        else:
            parts.append(f'"{name}": {as_json(part)}')
    return "{\n" + ",\n".join(parts) + "\n}\n"


if __name__ == "__main__" and WORK == "answers":
    file = Path(ARGUMENTS[0])
    answers = ANSWERS[file.name]
    answered = {"_meta": SOURCE}
    for name, cases in json.loads(file.read_text("utf-8")).items():
        if name == "tables":
            answered[name] = answers[name]()
        elif name != "_meta":
            answered[name] = [{**case, "expected": answers[name](case)} for case in cases]
    sys.stdout.write(written(answered))
