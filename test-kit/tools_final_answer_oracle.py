"""Asks Hermes v1.0.8 what ends a turn that has tools, for `final_answer.rs` of the Rust package `ferrmes-tools`.

    tools_final_answer_oracle.py HERMES CASES      prints CASES with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. CASES is `crates/tools/tests/hermes/final_answer.json`.

The file has lists of cases. The name of a list says which function answers its cases, and this program writes the
answer of a case to its "expected". To add a case, write it without one.

"turns" has whole turns of the real agent, without the requests. The fields of a turn:

    "config"     the text of `config.yaml`
    "tools"      false: the requests offer no tools
    "earlier"    the messages before the turn
    "message"    the message of the user, with its "kind" (`display_kind`)
    "steps"      what the model does. A step with "tools" (names) is a round of tools with the text beside them. Each
                 other step is an answer:
                     "text"        the text
                     "thinking"    thoughts before it, as `<think>` in the same text
                     "promoted"    true: the server put the text among the thoughts, and Hermes takes it as the answer
                     "finish"      the finish reason, if it is not `stop`
                     "part"        an earlier part of the same text, which the provider cut
                     "stopped"     true: the person stopped the turn

The answer says for each answer of the model what the turn does then: "answer" (the text ends the turn), "empty" (the
rules of a turn without tools decide), "again", "go on", "dropped call" or "end". It has the new messages, what a person
reads, and the lines of the log.

The other lists ask one function about one text or value. In "limit_ends", "answers" are what the model says to the last
request: a text, an object with "text" and "calls" (true), or an object with "error".

"failed_edits" has the calls of a turn that change files, in a folder with the "files" of the case. "failed" says that a
call did not work, and "then" are files that something else writes after the call. The answer is the note for the person.

The cases are the ones of the tests of Hermes (MIT, see HERMES-LICENSE) and some more.
"""

import copy
import json
import logging
import os
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import MagicMock, patch

HERMES, CASES = sys.argv[1:]
sys.path.insert(0, HERMES)

import hermes_yaml as yaml
from agent import (
    agent_runtime_helpers as helpers,
    chat_completion_helpers,
    turn_context,
    turn_empty_response,
    turn_failure_copy,
    turn_final_response,
    turn_finalizer,
    turn_tool_round,
    turn_tool_tally,
)
from agent.conversation_loop import _CODEX_INCOMPLETE_NUDGE
from gateway.response_filters import is_intentional_silence_response, silence_allowed
from hermes_cli.config import resolve_turn_limit
from run_agent import AIAgent

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}
HOME = Path(os.environ["HERMES_HOME"])


class Lines(logging.Handler):
    """The lines of one logger, as level, logger and text."""

    def __init__(self, name, level):
        super().__init__(level)
        self.logger, self.lines = logging.getLogger(name), []

    def emit(self, record):
        self.lines.append([record.levelname, record.name, record.getMessage()])

    def __enter__(self):
        self.logger.addHandler(self)
        self.logger.setLevel(self.level)
        return self.lines

    def __exit__(self, *_):
        self.logger.removeHandler(self)


def new_agent(config="", model="test/model-7"):
    (HOME / "config.yaml").write_text(config)
    with (
        patch("tools.schemas.get_tool_definitions", return_value=[]),
        patch("tools.schemas.check_toolset_requirements", return_value={}),
        patch("agent.process_bootstrap.OpenAI"),
    ):
        agent = AIAgent(
            api_key="test-key-1234567890",
            base_url="https://openrouter.ai/api/v1",
            model=model,
            quiet_mode=True,
            skip_context_files=True,
            skip_memory=True,
        )
    agent.client = MagicMock()
    agent.model, agent.provider = model, "custom"
    agent._interrupt_requested = False
    for name, value in turn_context._PER_TURN_RESET_STATE:
        setattr(agent, name, value)
    agent._vprint = agent._safe_print = lambda *_, **__: None
    return agent


# --- Whole turns ---


class UsualRules(Exception):
    """The rules of a turn without tools begin."""


def usual_rules(*_, **__):
    raise UsualRules


def message(content, calls=None, reasoning=None):
    return SimpleNamespace(
        role="assistant", content=content, tool_calls=calls, reasoning=reasoning, reasoning_content=reasoning,
        reasoning_details=None,
    )


def shown(row):
    fields = {name: row.get(name) for name in ("role", "content", "finish_reason")}
    if row.get("_dropped_toolcall_nudge"):
        fields["unsaved"] = True
    return {name: value for name, value in fields.items() if value is not None}


def run_tools(agent, step, messages):
    calls = [
        SimpleNamespace(id=f"call_{len(messages)}_{number}", type="function",
                        function=SimpleNamespace(name=name, arguments="{}"))
        for number, name in enumerate(step["tools"])
    ]
    row, _ = turn_tool_round.stage_tool_call_message(
        agent, assistant_message=message(step["text"], calls), finish_reason="tool_calls", messages=messages,
    )
    results = [{"role": "tool", "tool_call_id": call.id, "name": call.function.name, "content": "ok"} for call in calls]
    messages += [row, *results]


def answer_step(agent, step, messages, state):
    """One answer of the model, and what the turn does then. Gives nothing more when the turn ends."""
    text, finish = step["text"], step.get("finish", "stop")
    if step.get("promoted"):
        answer = message(None, reasoning=text)
    else:
        answer = message(f"<think>{step['thinking']}</think>{text}" if "thinking" in step else text)
    notes, lines = [], []
    agent._buffer_diagnostic_status, agent._emit_diagnostic_status = notes.append, lines.append
    agent._empty_response_retry_hint = None
    agent._interrupt_requested = bool(step.get("stopped"))
    before = len(messages)
    with (
        Lines("agent.conversation_loop", logging.INFO) as log,
        patch.object(turn_final_response, "answer_in_reasoning_capability", lambda _: bool(step.get("promoted"))),
        patch.object(turn_empty_response, "_retry_empty", usual_rules),
    ):
        try:
            verdict = turn_final_response.finish_text_response(
                agent, assistant_message=answer, response=None, finish_reason=finish, messages=messages,
                api_messages=[], conversation_history=[], api_call_count=1, user_message=state["message"],
                active_system_prompt="", final_response=None, _turn_exit_reason="unknown",
                _preflight_compression_blocked=False, codex_ack_continuations=state["nudges"],
                truncated_response_parts=[(step["part"], False)] if "part" in step else [],
                length_continue_retries=0, _pending_verification_response=None,
                _pending_verification_response_previewed=False, effective_task_id="task",
            )
        except UsualRules:
            return {"next": "empty", "log": log}, False
    state["nudges"] = verdict.codex_ack_continuations
    hint = agent._empty_response_retry_hint
    log = [line for line in log if not line[2].startswith(("Reasoning-only", "Thinking-only"))]
    if verdict.action == "continue":
        if hint == _CODEX_INCOMPLETE_NUDGE:
            return {"next": "empty", "log": log}, False
        rows = [shown(row) for row in messages[before:]]
        if hint:
            assert not rows and not lines
            return {"next": "again", "hint": hint, "notes": notes, "log": log}, False
        kind = "dropped call" if any(row.get("unsaved") for row in rows) else "go on"
        assert not notes
        return {"next": kind, "rows": rows, "lines": lines, "log": log}, False
    if str(verdict._turn_exit_reason).startswith("text_response"):
        assert not notes and not lines
        return {"next": "answer", "log": log}, True
    turn_finalizer._close_transcript_tail(agent, messages, verdict.final_response, False, False)
    return {
        "next": "end", "answer": verdict.final_response, "exit_reason": verdict._turn_exit_reason,
        "row": messages[-1]["content"], "lines": lines, "log": log,
    }, True


def turn(case):
    agent = new_agent(case.get("config", ""))
    agent.valid_tool_names = {"terminal", "memory"} if case.get("tools", True) else set()
    user = {"role": "user", "content": case["message"], "message_uid": "this-turn"}
    if "kind" in case:
        user["display_kind"] = case["kind"]
    agent._current_turn_message_uid = "this-turn"
    agent._silence_marker_needs_reply = not silence_allowed(case.get("kind"))
    messages = [*(dict(row) for row in case.get("earlier", ())), user]
    state, answers = {"message": case["message"], "nudges": 0}, []
    for number, step in enumerate(case["steps"]):
        if "tools" in step:
            run_tools(agent, step, messages)
            continue
        answer, ends = answer_step(agent, step, messages, state)
        answers.append(answer)
        assert not ends or number == len(case["steps"]) - 1, f"the turn is over before its last step: {case}"
    return answers


# --- Single questions ---


def settings(case):
    agent = new_agent(case["config"], case["model"])
    return [agent._stall_guards, helpers.intent_ack_continuation_mode(agent) == "all"]


def announcement(case):
    agent = SimpleNamespace(_strip_think_blocks=lambda text: text)
    user = {"role": "user", "content": "launch the session"}
    messages = [*case.get("earlier", ()), user, *case.get("later", ())]
    return helpers.looks_like_codex_intermediate_ack(
        agent, user["content"], case["text"], messages, require_workspace=False)


def summary(case):
    return turn_final_response._handoff_echo_action(new_agent(), case["text"]) == "retry"


def thoughts(case):
    agent = SimpleNamespace(
        model=case["model"], provider=case["provider"], base_url=case["base_url"], api_mode="chat_completions",
        requested_provider=case["provider"], _custom_providers=None, _extract_reasoning=lambda _: case["thoughts"],
    )
    answer = SimpleNamespace(content="", tool_calls=None, reasoning_details=case.get("details"))
    chat = [{"role": "assistant", "tool_calls": [{}]}] * 2
    with (
        patch("hermes_cli.config.get_custom_provider_model_capability", return_value=case.get("configured")),
        Lines("agent.conversation_loop", logging.INFO) as log,
    ):
        promoted = turn_final_response._promoted_reasoning_answer(agent, answer, case["finish"], chat, 3)
    return [promoted, log]


def explanation(case):
    with (
        patch("hermes_constants.display_hermes_home", return_value="~/.hermes"),
        patch("hermes_constants.profile_cli_selector", return_value="-p work "),
        patch("hermes_constants.get_default_hermes_root", return_value=Path("/srv/hermes")),
    ):
        return AIAgent._format_turn_completion_explanation(
            case["exit_reason"], case.get("cause"), db_path="/srv/hermes/state.db", model=case.get("model", ""),
            tools_may_have_run=case.get("tools_ran", False),
        ) or None


def explained(case):
    agent = new_agent(model="test/model-7")
    log = logging.getLogger("oracle")
    text = turn_finalizer._explain_abnormal_exit(agent, case["answer"], case["exit_reason"], False, log)
    return None if text == case["answer"] else text


def unsaved_round(case):
    agent = SimpleNamespace()
    turn_tool_tally.reset(agent)
    for call in case["calls"]:
        if call.get("bad_arguments"):
            turn_tool_tally.count_attempt(agent)
        elif call.get("starts", True):
            state = SimpleNamespace(blocked=call.get("blocked", False), result=call["result"])
            turn_tool_tally.track_attempt(lambda *_, state=state, **__: state)(agent, function_name=call["name"])
    turn_tool_tally.note_unsaved_round(agent)
    return turn_tool_tally.unsaved_after_run(agent)


def limit(case):
    setting = (yaml.safe_load(case["config"]) or {}).get("max_turns")
    with Lines("hermes_cli.config", logging.DEBUG) as log:
        return [min(resolve_turn_limit(setting), sys.maxsize), log]


def limit_end(case):
    agent = new_agent()
    agent.max_iterations = case["limit"]
    lines, answers = [], iter(case["answers"])
    agent._emit_diagnostic_status = agent._safe_print = lambda line, **_: lines.append(line)
    messages, requests = [{"role": "user", "content": "Go"}], []

    def attempt(_agent, _messages, _id):
        def ask(_retry):
            requests.append(1)
            answer = next(answers)
            if isinstance(answer, dict) and "error" in answer:
                raise RuntimeError(answer["error"])
            answer = {"text": answer} if not isinstance(answer, dict) else answer
            reply = SimpleNamespace(content=answer["text"], tool_calls=answer.get("calls"))
            transport = SimpleNamespace(normalize_response=lambda _: reply)
            with patch.object(agent, "_get_transport", lambda: transport):
                return chat_completion_helpers._summary_text(agent, None)

        return ask

    with (
        patch.object(chat_completion_helpers, "_iteration_summary_api_messages", lambda *_: []),
        patch.object(chat_completion_helpers, "_planned_summary_attempt", attempt),
        Lines("agent.chat_completion_helpers", logging.INFO) as log,
    ):
        final, reason, _, _ = turn_finalizer._resolve_budget_fallback(
            agent, final_response=None, api_call_count=case["limit"], interrupted=False, failed=False,
            messages=messages, _turn_exit_reason="unknown", _pending_verification_response=None,
            _pending_verification_response_previewed=False, logger=logging.getLogger("oracle"),
        )
    turn_finalizer._close_transcript_tail(agent, messages, final, False, False)
    return {
        "answer": final, "exit_reason": reason, "lines": lines, "requests": len(requests),
        "rows": [shown(row) for row in messages[1:]], "log": log,
    }


def failed_edits(case):
    def write(files):
        for name, text in files.items():
            Path(name).write_text(text)

    agent = new_agent()
    agent._turn_failed_file_mutations = {}
    before = os.getcwd()
    with tempfile.TemporaryDirectory() as folder, patch.dict(os.environ, TERMINAL_CWD=folder):
        os.chdir(folder)
        write(case.get("files", {}))
        for call in case["calls"]:
            agent._record_file_mutation_result(
                call["tool"], call["args"], call["result"], call.get("failed", False))
            write(call.get("then", {}))
        text = turn_finalizer._append_file_mutation_footer(agent, "", logging.getLogger("oracle"))
        os.chdir(before)
    return text.removeprefix("\n\n") or None


ANSWERS = {
    "turns": turn,
    "settings": settings,
    "announced_work": lambda case: helpers.trailing_continue_intent(case["text"]),
    "plans": lambda case: helpers.trailing_continue_intent(case["text"])
    or helpers.promoted_reasoning_announces_action(case["text"]),
    "announcements": announcement,
    "fragments": lambda case: helpers.looks_like_degenerate_final(case["text"], user_message=case["message"]),
    "silence": lambda case: is_intentional_silence_response(case["text"]),
    "summaries": summary,
    "thoughts": thoughts,
    "exits": explanation,
    "explained_answers": explained,
    "failed_turns": lambda case: turn_failure_copy.failed_turn_notice(case["rows"]),
    "failures": lambda case: turn_failure_copy.exit_reason_failure(case["exit_reason"]),
    "unsaved_rounds": unsaved_round,
    "limits": limit,
    "limit_ends": limit_end,
    "failed_edits": failed_edits,
}


def main():
    parts = [f'"_meta": {json.dumps(SOURCE)}']
    for name, cases in json.loads(Path(CASES).read_text("utf-8")).items():
        if name != "_meta":
            for case in cases:
                case.pop("expected", None)
                # A copy, because Hermes changes the messages that it gets.
                case["expected"] = ANSWERS[name](copy.deepcopy(case))
            # One line for each case keeps the difference between two versions of the file short.
            lines = [json.dumps(case, ensure_ascii=False) for case in cases]
            parts.append(f'"{name}": [\n' + ",\n".join(lines) + "\n]")
    text = "{\n" + ",\n".join(parts) + "\n}\n"
    # The file is public.
    for folder in (str(Path.home()), str(HOME), tempfile.gettempdir()):
        assert folder not in text, f"an answer has the path {folder}"
    sys.stdout.write(text)


if __name__ == "__main__":
    CASES = os.path.abspath(CASES)
    main()
