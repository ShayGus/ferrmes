"""Asks the tool executor of Hermes v1.0.8 what is right for the Rust package `ferrmes-tools`.

    tools_batch_oracle.py HERMES WORK answers FILE      prints FILE with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. WORK is another empty folder. FILE is `crates/tools/tests/hermes/tool_rounds.json`.

The real agent of Hermes runs the calls of each case and saves them in a real `state.db`. Only the work of the tools is
made up. The list "batches" has the calls of one answer (`_execute_tool_calls`). The list "rounds" has the answers of a
model one after the other (`run_tool_round`). This program writes what Hermes did to "expected". To add a case, write it
without one.

    "tools"       the tools of the case. Each one has a "name", and can have "parameters", "max_result_size_chars",
                  "execution_timeout" and "deadline_floor".
    "offered"     the tools that the model knows, if these are not all
    "answers"     what the tool of a call does, by the id that the call has when it runs. The steps run in this order:
                  "waits_for"      until the surface got the result of another call
                  "stops"          stops the turn with this reason; null is a stop without one
                  "until_stopped"  until the tool learns about a stop
                  "takes"          seconds
                  "never"          does not end
                  "text", "repeated" (a text and how often), "result" (parts with a picture) or "raises" (the name of
                  the error and its text)
    "pictures"    where the model reads pictures: "Everywhere", "NotInResults" or, without this, nowhere
    "stopped"     the turn stops with this reason before the calls
    "guardrails"  the section `tool_loop_guardrails` of the settings
    "budget"      the limits for long results
    "sequential_timeout", "concurrent_timeout"    in seconds
    "rules"       the rules of folders, by an argument of the calls there. The first of these calls brings them.

The cases follow the tests of Hermes (MIT, see HERMES-LICENSE).
"""

import builtins
import contextlib
import contextvars
import json
import logging
import multiprocessing
import os
import re
import sqlite3
import sys
import threading
import time
import types
from pathlib import Path
from unittest import mock

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)

from agent import conversation_loop, tool_executor, turn_tool_round
from agent.tool_guardrails import ToolCallGuardrailConfig, ToolCallGuardrailController
from hermes_cli import plugins
from tests.agent.test_tool_call_incremental_persistence import _attach_real_session_db, _make_agent
from tools import calls as tool_calls
from tools import registry as tool_registry
from tools import schemas  # brings all tools of Hermes into the registry
from tools.context import is_interrupted, set_interrupt
from tools.results import BudgetConfig

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}
LONGEST_WAIT = 60
RUNNING = contextvars.ContextVar("RUNNING", default=None)


class Tools:
    """The made-up work of the tools of one case."""

    def __init__(self, case, agent):
        self.agent = agent
        self.answers = case.get("answers", {})
        self.started = {}
        self.completed = []
        self.ran = []
        self.landed = {}
        self.over = threading.Event()
        self.lock = threading.Lock()

    def work(self, args, **_context):
        # Hermes gives neither a handler nor the start of a subagent the id of the call. A subagent has it as its goal.
        call_id = RUNNING.get() or args["goal"]
        with self.lock:
            self.ran.append(call_id)
        return self.answer(self.answers.get(call_id, {"text": f"result of {call_id}"}))

    def answer(self, steps):
        if "waits_for" in steps:
            self.done(steps["waits_for"]).wait(LONGEST_WAIT)
        if "stops" in steps:
            stopper = threading.Thread(target=stop, args=(self.agent, steps["stops"]))
            stopper.start()
            stopper.join()
        if "until_stopped" in steps:
            end = time.monotonic() + LONGEST_WAIT
            while not is_interrupted() and time.monotonic() < end:
                time.sleep(0.01)
        if "takes" in steps:
            time.sleep(steps["takes"])
        if "never" in steps:
            self.over.wait(LONGEST_WAIT)
        if "raises" in steps:
            name, text = steps["raises"]
            raise getattr(builtins, name)(text)
        if "repeated" in steps:
            text, count = steps["repeated"]
            return text * count
        return steps["result"] if "result" in steps else steps.get("text", "")

    def done(self, call_id):
        with self.lock:
            return self.landed.setdefault(call_id, threading.Event())

    def on_start(self, call_id, _name, args):
        self.started[call_id] = args

    def on_complete(self, call_id, _name, _args, _result):
        self.completed.append(call_id)

    def on_progress(self, event, _name=None, _preview=None, _args=None, **details):
        # The event of a finished call comes after its row is saved, and before the row of the next call.
        if event == "tool.completed":
            self.done(details["tool_call_id"]).set()


def with_id(dispatch):
    def dispatch_with_id(name, args, ids, kwargs):
        token = RUNNING.set(ids.tool_call_id)
        try:
            return dispatch(name, args, ids, kwargs)
        finally:
            RUNNING.reset(token)

    return dispatch_with_id


def stop(agent, reason):
    if reason is None:
        agent._interrupt_requested = True
        for worker in list(agent._tool_worker_threads):
            set_interrupt(True, worker)
    else:
        agent.interrupt(tool_reason=reason)


def built_in(work):
    """Hermes takes a tool for one of its own, and checks its arguments, when its handler is in the package `tools`."""
    return types.FunctionType((lambda args, **context: work(args, **context)).__code__, {"__name__": "tools.probe"},
                              closure=(types.CellType(work),))


def folder_rules(rules):
    left = dict(rules)

    def check_tool_call(_name, args):
        return next((left.pop(value) for value in args.values() if isinstance(value, str) and value in left), None)

    return check_tool_call


@contextlib.contextmanager
def world(case, home):
    """An agent with an own home, whose tools do what the case says."""
    agent = _make_agent(home)
    _attach_real_session_db(agent, home / "state.db", "s1")
    tools = Tools(case, agent)
    registry = tool_registry.registry
    for tool in case["tools"]:
        floor = tool.get("deadline_floor")
        name = tool["name"]
        parameters = tool.get("parameters", {"type": "object", "properties": {}, "additionalProperties": True})
        registry.register(
            name=name, toolset="probe", schema={"name": name, "description": name, "parameters": parameters},
            handler=built_in(tools.work), override=True, max_result_size_chars=tool.get("max_result_size_chars"),
            execution_timeout=tool.get("execution_timeout"),
            deadline_floor=None if floor is None else lambda _args, floor=floor: floor,
        )
    agent.valid_tool_names = set(case.get("offered", [tool["name"] for tool in case["tools"]]))
    agent._tool_guardrails = ToolCallGuardrailController(ToolCallGuardrailConfig.from_mapping(case.get("guardrails")))
    agent._dispatch_delegate_task = tools.work
    agent._subdirectory_hints = types.SimpleNamespace(check_tool_call=folder_rules(case.get("rules", {})))
    agent.tool_start_callback, agent.tool_complete_callback = tools.on_start, tools.on_complete
    agent.tool_progress_callback = tools.on_progress
    pictures = case.get("pictures")
    agent._model_supports_vision = lambda: pictures is not None
    agent._provider_supports_vision_tool_messages = lambda: pictures != "NotInResults"
    budget = BudgetConfig(**case["budget"]) if "budget" in case else None
    limits = {"_budget_for_agent": budget, "_resolve_sequential_tool_timeout": case.get("sequential_timeout", 420.0),
              "_resolve_concurrent_tool_timeout": case.get("concurrent_timeout", 420.0)}
    try:
        with contextlib.ExitStack() as stack:
            stack.enter_context(mock.patch.dict(os.environ, {"HERMES_HOME": str(home)}))
            stack.enter_context(
                mock.patch.object(tool_calls, "dispatch_registry", with_id(tool_calls.dispatch_registry)))
            for name, value in limits.items():
                if value is not None:
                    stack.enter_context(mock.patch.object(tool_executor, name, lambda *_args, value=value: value))
            # Hermes loads them at the first call. On a busy computer, that takes longer than the limits of some cases.
            plugins.discover_plugins()
            yield agent, tools
    finally:
        tools.over.set()
        set_interrupt(False)


def model_answer(answer):
    """The answer of a model as the transport layer of Hermes gives it to the turn."""
    calls = [
        types.SimpleNamespace(
            id=call["id"], type="function", **{key: call[key] for key in ("call_id", "response_item_id") if key in call},
            function=types.SimpleNamespace(name=call["name"], arguments=call["arguments"]),
        )
        for call in answer["tool_calls"]
    ]
    message = types.SimpleNamespace(content=answer.get("content", ""), tool_calls=calls)
    if "provider_data" in answer:
        message.provider_data = json.loads(json.dumps(answer["provider_data"]))
    return message


class Log(logging.Handler):
    """The lines of the log while the calls run, without the time that a tool took. Tools that work together write in no
    fixed order. The line about a request to stop comes from the case, and `results_and_limits.json` has the lines about
    archives."""

    def __init__(self):
        super().__init__(logging.INFO)
        self.lines = []

    def emit(self, record):
        text = re.sub(r"\(\d+\.\d+s", "(<TIME>", record.getMessage())
        if record.name == "tools.results" or text.startswith("Interrupt requested"):
            return
        self.lines.append([record.levelname, record.name, text])

    def __enter__(self):
        logging.getLogger().addHandler(self)
        logging.getLogger().setLevel(logging.INFO)
        return self

    def __exit__(self, *_error):
        logging.getLogger().removeHandler(self)


def without_paths(value, home):
    """The home of the case is a new folder each time, and the name of a second archive has a random part."""
    text = json.dumps(value, ensure_ascii=False)
    text = text.replace(json.dumps(str(home))[1:-1], "<HOME>")
    return json.loads(re.sub(r"_observed_[0-9a-f]{32}", "_observed_<RANDOM>", text))


def saved_rows(home):
    """The chat as `state.db` has it, in the order of the writes."""
    names = ("role", "content", "tool_calls", "tool_call_id", "tool_name", "effect_disposition", "finish_reason")
    with contextlib.closing(sqlite3.connect(f"file:{home / 'state.db'}?mode=ro", uri=True)) as chats:
        rows = chats.execute(f"SELECT {', '.join(names)} FROM messages WHERE active = 1 ORDER BY id")
        found = [dict(zip(names, row)) for row in rows]
    for row in found:
        if row["tool_calls"] is not None:
            row["tool_calls"] = json.loads(row["tool_calls"])
    return [{name: value for name, value in row.items() if value is not None} for row in found]


def archives(home):
    folder = home / "cache" / "spillover"
    return {path.name: len(path.read_text(encoding="utf-8")) for path in sorted(folder.glob("*"))}


def observed(tools, home, log, messages, first):
    """What a case did: the rows after the first ones, the results for the next request, and what a surface saw.
    A result that the request has in the same form as the row is only in "order"."""
    saved = saved_rows(home)[first:]
    results = {message["tool_call_id"]: message["content"] for message in messages if message["role"] == "tool"}
    rows = {row["tool_call_id"]: row["content"] for row in saved if row["role"] == "tool"}
    answer = {
        "saved": saved,
        "order": list(results),
        "other_results": {call_id: content for call_id, content in results.items() if content != rows[call_id]},
        "ran": sorted(tools.ran),
        "started": dict(sorted(tools.started.items())),
        "completed": tools.completed,
        "archives": archives(home),
        "log": sorted(log.lines),
    }
    return without_paths(answer, home)


def run_batch(case, home):
    with world(case, home) as (agent, tools):
        calls = case["tool_calls"]
        message = model_answer({"tool_calls": calls})
        messages = [{"role": "user", "content": "go"}, agent._build_assistant_message(message, "tool_calls")]
        assert agent._flush_messages_to_session_db(messages) is not False
        if "stopped" in case:
            stop(agent, case["stopped"])
        with Log() as log:
            agent._execute_tool_calls(message, messages, "task-1")
        return observed(tools, home, log, messages, first=2)


def run_rounds(case, home):
    with world(case, home) as (agent, tools):
        messages = [{"role": "user", "content": "go"}]
        agent._invalid_tool_retries = agent._invalid_json_retries = 0  # as at the start of a turn
        ends = []
        log = Log()
        for answer in case["answers_of_model"]:
            message = model_answer(answer)
            with log:
                verdict = turn_tool_round.run_tool_round(
                    agent, assistant_message=message, finish_reason=answer.get("finish_reason", "tool_calls"),
                    messages=messages, conversation_history=None, api_call_count=1, effective_task_id="task-1",
                    user_message="go", system_message=None, active_system_prompt="", compression_attempts=0,
                    max_compression_attempts=3, final_response=None, failed=False, _turn_exit_reason=None,
                    truncated_tool_call_retries=0, current_turn_user_idx=0,
                )
            final = verdict.result["final_response"] if verdict.result else verdict.final_response
            end = {"action": verdict.action, "exit_reason": verdict._turn_exit_reason, "final_response": final}
            if "provider_data" in answer:
                end["provider_data"] = message.provider_data
            ends.append(end)
        assert agent._flush_messages_to_session_db(messages) is not False
        return {"ends": ends, **observed(tools, home, log, messages, first=1)}


ASKED = {"batches": run_batch, "rounds": run_rounds}


def ask(kind, number, case):
    home = Path(WORK) / f"{kind}-{number}"
    home.mkdir(parents=True)
    sys.stdout = sys.stderr
    try:
        return ASKED[kind](case, home)
    except Exception as error:
        raise RuntimeError(f"{kind}: {case['about']}") from error


def main():
    mode, name = ARGUMENTS
    assert mode == "answers", mode
    file = {**SOURCE, **json.loads(Path(name).read_text(encoding="utf-8"))}
    cases = [(kind, number, case) for kind in ASKED for number, case in enumerate(file.get(kind, []))]
    # Some cases wait for a limit. A process for each case also keeps the tools and stops of the cases apart.
    with multiprocessing.get_context("fork").Pool(8, maxtasksperchild=1) as pool:
        for (_kind, _number, case), expected in zip(cases, pool.starmap(ask, cases, chunksize=1)):
            case["expected"] = expected
    print(json.dumps(file, ensure_ascii=False, indent=1))


main()
