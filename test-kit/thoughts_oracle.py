"""Asks Hermes v1.0.8 what becomes of the thoughts of a model, for `src/gateway/reasoning.rs` and `src/gateway/llm.rs`.

    thoughts_oracle.py HERMES CASES      prints CASES with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. CASES is `tests/gateway/hermes/thoughts.json`.

The file has lists of cases. This program writes the answer of a case to its "expected". To add a case, write it without
one.

"answers" has messages that come at once, not in parts. The answer is what the chat keeps of the thoughts.

"routes" has servers: "url", "model", and "echo" for `model.reasoning_echo`. "refusals" has the same with "errors": what the
server says to one request after another. "rows" are the saved answers of the chat for all of them. The answer has what the
server gets for each row, for each error the fields that Hermes leaves out from then on, and what it saves about them.
"""

import copy
import json
import os
import sys
from pathlib import Path
from unittest.mock import MagicMock, patch

HERMES, CASES = sys.argv[1], Path(sys.argv[2])
sys.path.insert(0, HERMES)

from agent import message_sanitization
from openai._models import construct_type
from openai.types.chat import ChatCompletion
from run_agent import AIAgent

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}
FIELDS = ("reasoning", "reasoning_content", "reasoning_details")


class Settings:
    """The settings of a chat in `state.db`."""

    def __init__(self):
        self.saved = {}

    def get_session_model_config_value(self, _, name, default):
        return self.saved.get(name, default)

    def patch_session_model_config(self, _, new):
        self.saved |= new


def new_agent():
    with (
        patch("tools.schemas.get_tool_definitions", return_value=[]),
        patch("tools.schemas.check_toolset_requirements", return_value={}),
        patch("agent.process_bootstrap.OpenAI"),
    ):
        agent = AIAgent(api_key="test-key-1234567890", base_url="http://127.0.0.1:1/v1", provider="custom",
                        model="small", quiet_mode=True, skip_context_files=True, skip_memory=True)
    agent.client = MagicMock()
    return agent


def at(agent, case):
    """The agent with another server. A new agent would ask the server for its models."""
    agent.base_url, agent.model = case["url"], case["model"]
    agent._reasoning_echo_flag = case.get("echo", False)
    agent._reasoning_rejecting_routes = {}
    agent._session_db = Settings()
    assert (agent.provider, agent.api_mode) == ("custom", "chat_completions")
    return agent


def answer(agent, case):
    # The library of OpenAI does not check an answer either.
    response = construct_type(type_=ChatCompletion, value={
        "id": "1", "object": "chat.completion", "created": 1, "model": "small",
        "choices": [{"index": 0, "finish_reason": "stop", "message": {"role": "assistant"} | case["message"]}]})
    row = agent._build_assistant_message(agent._get_transport().normalize_response(response), "stop")
    return {name: row[name] for name in FIELDS if row.get(name) is not None}


def request(agent, rows):
    """The messages of a request, as `build_api_messages` and `build_api_kwargs` make them."""
    route, messages = agent._reasoning_replay_route(), copy.deepcopy(rows)
    for row, message in zip(rows, messages):
        message_sanitization.apply_reasoning_content_policy(row, message, route.pad, route.carriers)
    return agent._build_api_kwargs(messages)["messages"]


def refusal(agent, case, rows):
    left_out = []
    for error in case["errors"]:
        new = message_sanitization.record_reasoning_field_rejection(agent, error, request(agent, rows))
        left_out.append([name for name in FIELDS if name in new])
    return {"left_out": left_out, "then": request(agent, rows), "saved": agent._session_db.saved}


def main():
    saved = json.loads(CASES.read_text("utf-8"))
    rows, agent = saved["rows"], new_agent()
    ask = {
        "answers": lambda case: answer(agent, case),
        "routes": lambda case: request(at(agent, case), rows),
        "refusals": lambda case: refusal(at(agent, case), case, rows),
    }
    parts = [f'"_meta": {json.dumps(SOURCE)}']
    for name, cases in saved.items():
        if name == "_meta":
            continue
        for case in cases if name in ask else ():
            case.pop("expected", None)
            case["expected"] = ask[name](copy.deepcopy(case))
        # One line for each case keeps the difference between two versions of the file short.
        lines = [json.dumps(case, ensure_ascii=False) for case in cases]
        parts.append(f'"{name}": [\n' + ",\n".join(lines) + "\n]")
    text = "{\n" + ",\n".join(parts) + "\n}\n"
    # The file is public.
    for folder in (str(Path.home()), os.environ["HERMES_HOME"]):
        assert folder not in text, f"an answer has the path {folder}"
    sys.stdout.write(text)


if __name__ == "__main__":
    main()
