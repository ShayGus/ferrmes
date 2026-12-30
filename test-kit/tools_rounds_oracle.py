"""Asks the loop guards, the batch planner and the repair of saved tool rounds of Hermes v1.0.8 what is right for the Rust
package `ferrmes-tools`.

    tools_rounds_oracle.py HERMES answers FILE      prints FILE with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. FILE is one of these in `crates/tools/tests/hermes`: `guardrails.json`,
`batch_planning.json`, `replay.json` or `saved_chats.json`.

A file has lists of cases. The name of a list says which function answers its cases, and this program writes the answer
of a case to its "expected". To add a case, write it without one. The lists under "tables" have no cases: they are what
Hermes itself has.

A text of a case can have these words. The answers have what they stand for, but 100 or more letters x stay a word:

    %x<N>;               N times the letter x
    %n;                  the number of the round, in steps that are repeated
    %args_marker;        a mark that the context compressor of Hermes left in the arguments of a call
    %text_marker;        a mark that it left in any other text
    %marker_template;    the first mark before the numbers are in it
    %marker_prefix;      the start of each mark
    %root;               a temporary folder with the "files", "folders" and "links" of the case
    %cwd;  %home;        the folder of the process, and the home folder of the user

The steps of a turn are calls of a tool, except these:

    {"times": N, "steps": [...]}    the same steps N times
    {"saved_as": PATH, "id": ID}    the result of the call ID is in the file PATH
    {"new_turn": true}              the next turn starts

The cases are the ones of the tests of Hermes (MIT, see HERMES-LICENSE) and some more.
"""

import contextlib
import copy
import dataclasses
import json
import os
import re
import sqlite3
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)

import persistence_assembly
from agent import (
    compression_marker, inline_tool_executors, message_sanitization, replay_cleanup, session_persistence, tool_call_batches,
    tool_dispatch_helpers, tool_guardrails,
)
from persistence.conversation.messages import TranscriptRead, TranscriptView
from run_agent import AIAgent
from session_rules import recovery, tool_outcomes

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}
WORDS = {
    "%args_marker;": compression_marker._COMPRESSION_MARKER_TEMPLATE.format(omitted=12345, total=67890),
    "%text_marker;": compression_marker._elision_marker(omitted=12345, total=67890),
    "%marker_template;": compression_marker._COMPRESSION_MARKER_TEMPLATE,
    "%marker_prefix;": compression_marker._COMPRESSION_MARKER_PREFIX,
}


def shortened(value):
    """The answer with a word for a long row of the letter x."""
    return re.sub(r"x{100,}", lambda found: f"%x{len(found[0])};", value)


def filled(value, words=None):
    """The value with the text that each word stands for."""
    if isinstance(value, dict):
        return {filled(key, words): filled(item, words) for key, item in value.items()}
    if isinstance(value, list):
        return [filled(item, words) for item in value]
    if isinstance(value, str):
        value = re.sub(r"%x(\d+);", lambda found: "x" * int(found[1]), value)
        for word, text in (WORDS if words is None else words).items():
            value = value.replace(word, text)
    return value


# --- The guards against loops ---


def decision(made):
    """What a decision has to say. A name or a number that says nothing is left out."""
    metadata = made.to_metadata()
    return {key: metadata[key] for key in ("action", "code", "message", "count") if metadata[key] not in ("", 0, "allow")}


def without_message(made):
    """The decision without the message, which is in the result that the model reads."""
    return {key: value for key, value in decision(made).items() if key != "message"}


def observation(made):
    """What the second guard has to say. Its notice and its stub are in the result that the model reads."""
    if made is None:
        return {}
    seen = {"notice": made.notice is not None, "stub": made.stub is not None, "kind": made.kind}
    seen["steer"] = made.steer and without_message(made.steer)
    return {key: value for key, value in seen.items() if value}


def guarded_agent(case):
    """What the guards of `AIAgent` read, with the real methods. `kept` gets the answers of the controller."""
    config = tool_guardrails.ToolCallGuardrailConfig.from_mapping(case.get("config"), platform=case.get("platform"))
    controller = tool_guardrails.ToolCallGuardrailController(config)
    agent = SimpleNamespace(
        _tool_guardrails=controller, _stall_guards=case.get("stall_guards", True), _tool_guardrail_halt_decision=None)
    for name in ("_stall_guards_enabled", "_set_tool_guardrail_halt", "_append_guardrail_observation", "_guardrail_block_result"):
        setattr(agent, name, getattr(AIAgent, name).__get__(agent))
    kept = {}

    def keep(name):
        real = getattr(controller, name)

        def asked(*args, **named):
            kept[name] = real(*args, **named)
            return kept[name]
        setattr(controller, name, asked)

    keep("after_call")
    keep("observe_call")
    return agent, kept


def all_steps(steps):
    for step in steps:
        if "times" in step:
            for number in range(1, step["times"] + 1):
                yield from all_steps(filled(step["steps"], {"%n;": str(number)}))
        else:
            yield step


def turn(case):
    """The steps as the executor takes them: the guard before a call, then the two after it."""
    agent, kept = guarded_agent(case)
    controller, answers = agent._tool_guardrails, []
    for step in all_steps(filled(case["steps"])):
        if "saved_as" in step:
            controller.record_persisted_result(step["id"], step["saved_as"])
            continue
        if "new_turn" in step:
            controller.reset_for_turn()
            agent._tool_guardrail_halt_decision = None
            continue
        kept.clear()
        name, args, failed = step["tool"], step.get("args"), step.get("failed", False)
        before = controller.before_call(name, args)
        if not before.allows_execution:
            answers.append({"before": without_message(before), "result": agent._guardrail_block_result(before)})
            continue
        result = agent._append_guardrail_observation(
            name, args, step["result"], failed=failed, tool_call_id=step.get("id", ""))
        seen = observation(kept.get("observe_call"))
        answers.append({"after": without_message(kept["after_call"]), "seen": seen, "result": result})
    halt = agent._tool_guardrail_halt_decision
    reply = halt and AIAgent._toolguard_controlled_halt_response(agent, halt)
    return {"steps": answers, "halt": halt and decision(halt), "reply": reply}


def unjudged_failures(case):
    """The calls of `after_call` without a word from the executor about a failure."""
    config = tool_guardrails.ToolCallGuardrailConfig.from_mapping(case.get("config"), platform=case.get("platform"))
    controller = tool_guardrails.ToolCallGuardrailController(config)
    return [decision(controller.after_call(case["tool"], case["args"], result)) for result in case["results"]]


def guardrail_config(case):
    config = tool_guardrails.ToolCallGuardrailConfig.from_mapping(case["config"], platform=case.get("platform"))
    values = dataclasses.asdict(config)
    del values["idempotent_tools"]
    return values


def signature(case):
    args = tool_guardrails._coerce_args(case["args"])
    made = tool_guardrails.ToolCallSignature.from_call(case["tool"], args)
    return {"canonical": tool_guardrails.canonical_tool_args(args), **made.to_metadata()}


def of_decision(function):
    def answer(case):
        made = tool_guardrails.ToolGuardrailDecision(**case["decision"])
        return function(made, case)
    return answer


# --- The plan of a batch ---


def tool_call(call):
    function = SimpleNamespace(name=call["name"], arguments=call["arguments"])
    ids = {key: call[key] for key in ("id", "call_id") if key in call}
    return SimpleNamespace(type="function", function=function, **{"id": None, **ids})


def plan(case):
    """An answer never names a folder, so the folder of the case need not be there."""
    calls = [tool_call(call) for call in case["calls"]]
    cwd = Path(case.get("cwd", "/hermes-batch"))
    with (
        mock.patch.object(tool_dispatch_helpers, "_is_mcp_tool_parallel_safe", lambda name: name in case.get("mcp_parallel", [])),
        mock.patch.object(tool_dispatch_helpers, "_requires_extended_tool_deadline", lambda name: name in case.get("slow", [])),
        mock.patch.object(inline_tool_executors, "is_context_engine_tool", lambda _agent, name: name in case.get("engine", [])),
    ):
        segments = tool_dispatch_helpers._plan_tool_batch_segments(calls, execution_cwd=cwd)
        with mock.patch.object(Path, "cwd", lambda: cwd):
            whole = tool_dispatch_helpers._should_parallelize_tool_batch(calls)
    return {"segments": [[kind, [call.id for call in part]] for kind, part in segments], "parallel": whole}


def in_folder(function):
    """Asks with the files of the case in a temporary folder. The answers are texts with a word for each folder."""
    def answer(case):
        with tempfile.TemporaryDirectory() as folder:
            root = os.path.realpath(folder)
            for name in case.get("folders", []):
                os.makedirs(os.path.join(root, name))
            for name in case.get("files", []):
                Path(root, name).touch()
            words = {"%root;": root, "%cwd;": os.path.realpath(os.getcwd())}
            for name, target in case.get("links", {}).items():
                os.symlink(filled(target, words), os.path.join(root, name))
            cwd = case.get("cwd")
            found = [str(path) for path in function(filled(case, words), cwd and Path(filled(cwd, words)))]
            if "~" in as_json(case):
                words["%home;"] = os.path.realpath(Path.home())
            for word, text in words.items():
                found = [re.sub(re.escape(text) + "(?=/|$)", word, path) for path in found]
            return found
    return answer


def overlap(case):
    return tool_dispatch_helpers._paths_overlap(Path(case["left"]), Path(case["right"]))


def tool_message(case):
    """`make_tool_result_message`, and the texts that the scanner got, with its answers."""
    scanned, real = [], tool_dispatch_helpers.scan_for_threats

    def scan(text, **named):
        assert named == {"scope": "context"}
        scanned.append([text, real(text, **named)])
        return scanned[-1][1]

    with mock.patch.object(tool_dispatch_helpers, "scan_for_threats", scan):
        message = tool_dispatch_helpers.make_tool_result_message(
            case["tool"], filled(copy.deepcopy(case["content"])), "call_1", untrusted_source=case.get("source"))
    return {"content": message["content"], "scanned": scanned, "risk": message.get("_tool_output_risk")}


def native_blocks(function):
    """The provider data after a change of the calls. The blocks change at their place."""
    def answer(case):
        data = copy.deepcopy(case["provider_data"])
        function(data, case)
        return data
    return answer


def replace_blocks(data, case):
    replacements = {key: [tool_call(call) for call in calls] for key, calls in case["replacements"].items()}
    tool_call_batches.replace_native_tool_blocks(data, replacements)


def prune_blocks(data, case):
    emitted, kept = ([tool_call(call) for call in case[key]] for key in ("emitted", "kept"))
    tool_call_batches.prune_native_tool_blocks(data, emitted, kept)


def sync_blocks(data, case):
    tool_call_batches.sync_native_tool_ids(data, case["original"], [tool_call(call) for call in case["calls"]])


# --- The repair of saved rounds ---


def shown(message):
    """What the model reads of a message, with the keys in one order."""
    keys = ("role", "content", "tool_calls", "tool_call_id", "tool_name", "effect_disposition")
    return {key: message[key] for key in keys if message.get(key) is not None}


def repaired(function):
    def answer(case):
        messages = copy.deepcopy(case["messages"])
        found = function(messages)
        assert messages == case["messages"]
        return [shown(message) for message in found]
    return answer


# --- The saved rows ---


def closed(case):
    messages = [{"role": role, "content": "text"} for role in case["roles"]]
    has_closed = message_sanitization.close_interrupted_tool_sequence(messages, case["final_response"], stopped=case["stopped"])
    added = messages[len(case["roles"]):]
    for row in added:
        assert row.pop("timestamp") > 0
    return {"closed": has_closed, "added": added}


def saving_agent(home):
    """An agent with a store in this folder. It never asks a provider."""
    store = persistence_assembly.open_persistence(persistence_assembly.profile_scope(home=home))
    with (
        mock.patch("tools.schemas.get_tool_definitions", return_value=[]),
        mock.patch("tools.schemas.check_toolset_requirements", return_value={}),
        mock.patch("agent.process_bootstrap.OpenAI"),
        mock.patch.dict(os.environ, {"OPENROUTER_API_KEY": "test-key"}),
    ):
        agent = AIAgent(
            api_key="test-key-1234567890", base_url="https://openrouter.ai/api/v1", model="test/model", quiet_mode=True,
            skip_context_files=True, skip_memory=True, persistence=store, session_id="chat")
    return agent, store


def live_message(agent, message):
    """The message of a running chat. Hermes makes the calls of an answer and the message of a result."""
    if message["role"] == "tool":
        return tool_dispatch_helpers.make_tool_result_message(
            message["name"], message["content"], message["id"], effect_disposition=message.get("effect"))
    message = dict(message)
    if calls := message.pop("calls", None):
        def provider_call(call):
            function = SimpleNamespace(name=call["name"], arguments=call["arguments"])
            ids = {key: call.get(key) for key in ("id", "call_id", "response_item_id")}
            return SimpleNamespace(type="function", function=function, **ids)
        answer = SimpleNamespace(content=None, tool_calls=[provider_call(call) for call in calls])
        message["tool_calls"] = agent._build_assistant_message(answer, "tool_calls")["tool_calls"]
    return message


def saved_row(row, calls):
    """The columns that a chat of a turn fills. A column without a value is not in the answer."""
    names = "id role content tool_call_id tool_name effect_disposition finish_reason api_content display_kind"
    saved = {name: row[name] for name in names.split() if row[name] is not None}
    for name in ("tool_calls", "display_metadata"):
        if row[name] is not None:
            saved[name] = json.loads(row[name])
    if row["tool_call_uid"] is not None:
        saved["answers"] = calls[row["tool_call_uid"]]
    return saved


def saved_chat(case):
    """Saves each step alone, changes saved results, and reads the file."""
    with tempfile.TemporaryDirectory() as home:
        agent, store = saving_agent(Path(home))
        messages = []
        for step in case["steps"]:
            if "close" in step:
                assert message_sanitization.close_interrupted_tool_sequence(messages, **step["close"])
                assert agent._flush_messages_to_session_db(messages) is True
            elif "change" in step:
                batch = [message for message in messages if message.get("tool_call_id") in step["change"]]
                before = [message["content"] for message in batch]
                for message in batch:
                    message["content"] = step["change"][message["tool_call_id"]]
                changes = sum(message["content"] != text for message, text in zip(batch, before))
                assert session_persistence.sync_rewritten_tool_rows(agent, batch, before) == changes
            else:
                messages += [live_message(agent, message) for message in step["save"]]
                assert agent._flush_messages_to_session_db(messages) is True
        with contextlib.closing(sqlite3.connect(Path(home) / "state.db")) as file:
            file.row_factory = sqlite3.Row
            rows = file.execute("SELECT * FROM messages ORDER BY id").fetchall()
        calls = {}
        for row in rows:
            for call_id, uid in json.loads(row["tool_call_uids"] or "{}").items():
                calls[uid] = [row["id"], call_id]
        shown = store.messages.read_transcript("chat", TranscriptRead(view=TranscriptView.DISPLAY))
        found = [
            [sorted(hit.message_id for hit in store.search.search_messages(word, include_inactive=also_old)) for also_old in (False, True)]
            for word in case.get("words", [])]
        store.close()
    return {"rows": [saved_row(row, calls) for row in rows if row["active"]], "shown": [row.id for row in shown], "found": found}


ANSWERS = {
    "signature": signature,
    "guardrail_config": guardrail_config,
    "turn": turn,
    "unjudged_failures": unjudged_failures,
    "synthetic_result": of_decision(lambda made, _case: tool_guardrails.toolguard_synthetic_result(made)),
    "append_guidance": of_decision(
        lambda made, case: tool_guardrails.append_toolguard_guidance(copy.deepcopy(case["result"]), made)),
    "halt_response": of_decision(lambda made, _case: AIAgent._toolguard_controlled_halt_response(None, made)),
    "is_stall_guard_repeatable": lambda case: tool_guardrails.is_stall_guard_repeatable(case["tool"]),
    "plan": plan,
    "canonical_path": in_folder(lambda case, cwd: [tool_dispatch_helpers._canonical_path(case["path"], cwd)]),
    "scope_paths": in_folder(
        lambda case, cwd: tool_dispatch_helpers._extract_parallel_scope_paths(case["tool"], case["args"], cwd)),
    "paths_overlap": overlap,
    "is_destructive_command": lambda case: tool_dispatch_helpers._is_destructive_command(case["command"]),
    "pruned_arguments_block": lambda case: tool_dispatch_helpers._pruned_arguments_block(case["tool"], filled(case["args"])),
    "is_untrusted_tool": lambda case: tool_dispatch_helpers._is_untrusted_tool(case["tool"]),
    "detect_upstream_elision": lambda case: tool_dispatch_helpers._detect_upstream_elision(filled(case["content"])),
    "tool_message": tool_message,
    "prune_native_tool_blocks": native_blocks(prune_blocks),
    "sync_native_tool_ids": native_blocks(sync_blocks),
    "replace_native_tool_blocks": native_blocks(replace_blocks),
    "is_interrupted_tool_result": lambda case: tool_outcomes.is_interrupted_tool_result(case["content"]),
    "strip_interrupted_tool_tails": repaired(replay_cleanup.strip_interrupted_tool_tails),
    "strip_dangling_tool_call_tail": repaired(replay_cleanup.strip_dangling_tool_call_tail),
    "sanitize_replay_history": repaired(replay_cleanup.sanitize_replay_history),
    "strip_stale_dangerous_confirmations": lambda case: [
        {key: message[key] for key in ("role", "content", "api_content") if key in message}
        for message in replay_cleanup.strip_stale_dangerous_confirmations(case["messages"], now=case["now"])],
    "project_partial_batches": repaired(lambda messages: recovery.project_partial_batches(messages)[0]),
    "close_interrupted_tool_sequence": closed,
    "answered_calls": saved_chat,
    "saved_texts": saved_chat,
    "changed_results": saved_chat,
}

TABLES = {
    "guardrails.json": lambda: {
        "no_effect_tools": sorted(recovery.NO_EFFECT_TOOL_NAMES),
        "idempotent_tools": sorted(tool_guardrails.IDEMPOTENT_TOOL_NAMES),
        "failure_tolerant_tools": sorted(tool_guardrails.FAILURE_TOLERANT_TOOL_NAMES),
        "progress_reset_tools": sorted(tool_guardrails.PROGRESS_RESET_TOOL_NAMES),
    },
    "batch_planning.json": lambda: {
        "never_parallel_tools": sorted(tool_dispatch_helpers._NEVER_PARALLEL_TOOLS),
        "parallel_safe_tools": sorted(tool_dispatch_helpers._PARALLEL_SAFE_TOOLS),
        "parallel_safe_bridge_lookups": sorted(tool_dispatch_helpers._PARALLEL_SAFE_BRIDGE_LOOKUPS),
        "words": WORDS,
    },
}


def as_json(value):
    return shortened(json.dumps(value, ensure_ascii=False))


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
    asked = json.loads(file.read_text("utf-8"))
    answered = {"_meta": SOURCE}
    if file.name in TABLES:
        answered["tables"] = TABLES[file.name]()
    for name, cases in asked.items():
        if name not in ("_meta", "tables"):
            answered[name] = [{**case, "expected": ANSWERS[name](case)} for case in cases]
    text = written(answered)
    assert str(Path.home()) not in text, "an answer names a folder of this computer, and the file is public"
    sys.stdout.write(text)
