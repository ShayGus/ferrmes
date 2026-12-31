"""Records what Hermes v1.0.8 answers to the commands that show or change the system text of a chat.

    prompt_commands_oracle.py HERMES hints        prints the texts of its plugins about their channels
    prompt_commands_oracle.py HERMES size CASES   prints CASES with new answers of `hermes prompt-size`
    prompt_commands_oracle.py HERMES context CASES   prints CASES with new answers to `/context`
    prompt_commands_oracle.py HERMES personality CASES   prints CASES with new answers to `/personality`

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. The hints go to `crates/prompt/src/plugin_hints.json`, CASES of `size` is
`tests/fixtures/prompt_size.json`, and the other CASES are in `crates/prompt/tests/hermes`.

A case of `size` runs the real command in a home of its own:

    "args"      the words after `prompt-size`
    "config"    more sections of config.yaml. The usual ones are in "config" of the file.
    "files"     the files of the person by their path. The command runs in the folder `work`, and `.hermes` is the home of
                Hermes. A file is its text, or a pair of a line and how many times the file has it
    "env"       more variables
    "cwd"       the folder that the system text must name, if it is not `work`

The answer has the exit code and both outputs. The system text names the day and the computer. So the answer has the size
of the rest of the text, and `x` for the size where the output is not JSON.

A case of `context` gives the real handler a chat:

    "words"     what the person wrote after `/context`
    "shown"     the roles of the messages that the program with the full screen shows. Without it, the chat is another one
    "model", "window", "window_source"
    "messages"  the rows of the file. null is a file that nobody can read
    "live"      what the running chat has: "prompt", "tools", "files", "first_answer" and "last_answer" (the tokens of the
                request and of the answer, and how many messages the request had, without those of `session_meta`),
                "compression" (the tokens and the part of the window), "totals", and "cache" (how many seconds ago the last
                request used it, and whether the model server is on this computer)
    "used"      the tokens of the last turn, for a chat without "live" whose last turn was in an earlier run of the gateway

"state" is what `/usage` says about the cache of a chat with "live". "page" is what `session.context_breakdown` gives for the same chat, if it has "live" and its file works. A case of "saved" is
a chat that did not run since the gateway started. It has only the page:

    "prompt"    the system text in the file, or null
    "tools", "messages", "window"
    "last_answer"  as above. The mark of its request is in the file

A case of `personality` gives the real handler a home:

    "words"     what the person wrote after `/personality`
    "config"    the text of config.yaml, or null for no file. "mode" is its mode, or 600
    "other_layout"  true if Hermes also changes lines that have nothing to do with the personality. ferrmes leaves them

The answer has the lines, the text and the mode of config.yaml after it, or null for a file that did not change, and
"overlay", which is the text of the personality that the next turn sends.
"""

import asyncio
import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}
# A new home of Hermes starts programs that get its tools from the network and stay. No case needs them.
ENTRY = """
from hermes_cli import boot_bootstrap, main
boot_bootstrap.maybe_run_boot_bootstrap = lambda *_: None
main._recover_update_debts_on_startup = lambda: None
main.main()
"""
OWN_PART = """
import time
from agent.prompt_builder import build_environment_hints
print(build_environment_hints() + time.strftime("%A, %B %d, %Y"), end="")
"""
# The system text names some folders, so the path of the person's folder has this size on each computer.
PATH_SIZE = 100
# Each case is a whole Hermes, and the computer has other work.
AT_ONCE = 4


def hints(hermes):
    sys.path.insert(0, hermes)
    from gateway.platform_registry import platform_registry
    from hermes_cli.plugins import discover_plugins

    discover_plugins()
    return {
        entry.name: {"hint": entry.platform_hint, "notes": dict(entry.platform_hint_tool_notes or {})}
        for entry in sorted(platform_registry.all_entries(), key=lambda entry: entry.name)
    }


def end_programs(home):
    """Ends each program that Hermes left running for this home."""
    word = f"HERMES_HOME={home}".encode()

    def left():
        for folder in Path("/proc").glob("[0-9]*"):
            try:
                if word in (folder / "environ").read_bytes().split(b"\0"):
                    yield int(folder.name)
            except OSError:
                continue

    for number in [signal.SIGTERM, signal.SIGKILL]:
        for process in left():
            os.kill(process, number)
        for _ in range(50):
            if not any(left()):
                return
            time.sleep(0.1)


def size(hermes, usual, case):
    with tempfile.TemporaryDirectory() as folder:
        user = Path(folder).resolve()
        user /= "u" * (PATH_SIZE - len(str(user)) - 1)
        home = user / ".hermes"
        files = {".hermes/config.yaml": json.dumps({**usual, **case.get("config", {})}), **case.get("files", {})}
        for name, text in files.items():
            path = user / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text if isinstance(text, str) else text[0] * text[1])
        work = user / "work"
        work.mkdir(exist_ok=True)
        environment = {
            "HOME": str(user), "HERMES_HOME": str(home), "PATH": os.environ["PATH"], "LANG": "C.UTF-8", "TZ": "UTC",
            "COLUMNS": "80", "PYTHONPATH": hermes, "PYTHONDONTWRITEBYTECODE": "1",
        }

        def run(entry, args, more):
            command = [sys.executable, "-c", entry, *args]
            return subprocess.run(command, cwd=work, env=environment | more, capture_output=True, text=True, timeout=120)

        try:
            answer = run(ENTRY, ["prompt-size", *case["args"]], case.get("env", {}))
            part = run(OWN_PART, [], {"TERMINAL_CWD": str(user / case.get("cwd", "work"))}).stdout
        finally:
            end_programs(home)
    return {"code": answer.returncode, "stdout": without(answer.stdout, part), "stderr": answer.stderr}


def without(text, part):
    """The output for a system text without this part of it."""
    start = text.find("{\n")
    if start < 0:
        return re.sub(r"(?m)^(  System prompt total :|    volatile .*:).*", r"\1 x", text)
    answer = json.loads(text[start:])
    chars, size = len(part), len(part.encode())
    volatile = answer["sections"][2]
    answer["sections"][2] = [volatile[0], volatile[1] - chars, volatile[2] - size]
    total = answer["system_prompt"]
    answer["system_prompt"] = {"chars": total["chars"] - chars, "bytes": total["bytes"] - size}
    return text[:start] + json.dumps(answer, indent=2, ensure_ascii=False) + "\n"


def sizes(hermes, path):
    data = json.loads(Path(path).read_text())
    with ThreadPoolExecutor(AT_ONCE) as pool:
        answers = pool.map(lambda case: size(hermes, data["config"], case), data["cases"])
        cases = [{**case, "answer": answer} for case, answer in zip(data["cases"], answers)]
    return SOURCE | {"config": data["config"], "cases": cases}


NOW = 1782907200.0  # 2026-07-01, 13:00 in London
COLUMNS = """role content tool_call_id tool_calls tool_name effect_disposition token_count finish_reason reasoning
    reasoning_content reasoning_details codex_reasoning_items codex_message_items observed _compressed_summary
    absorbed_message_uids tool_call_uids tool_call_uid api_content platform_message_id display_kind display_metadata
    message_uid timestamp""".split()


def transcript(rows):
    """The messages as Hermes loads them for the model."""
    from persistence.conversation.messages import ConversationMessage
    from persistence.sqlite.conversation._store.messages import _encode_content, _rows_to_conversation

    def cell(name, value):
        if name == "content":
            return _encode_content(value)
        return json.dumps(value) if isinstance(value, (dict, list)) else value

    rows = [{**dict.fromkeys(COLUMNS), "timestamp": NOW, **{name: cell(name, row[name]) for name in row}} for row in rows]
    loaded = _rows_to_conversation(None, rows, session_id="chat", include_ancestors=False, repair_alternation=True,
                                   include_summary_markers=True)
    return [ConversationMessage.from_openai_message(message).as_openai_message() for message in loaded]


def tool(name, _toolset, description):
    return {"type": "function", "function": {"name": name, "description": description, "parameters": {"type": "object"}}}


def running(case, messages):
    """The agent of the chat."""
    from agent.prompt_cache_clock import record_cache_response
    from agent.usage_anchor import capture_usage_anchor

    live, model, window = case["live"], case["model"], case["window"]
    used_at, is_local = live.get("cache") or (None, False)
    url = "http://127.0.0.1:8080/v1" if is_local else "https://models.example/v1"

    messages = [message for message in messages if message["role"] != "session_meta"]

    def anchor(answer):
        # The messages of the request can be gone since then.
        return capture_usage_anchor(*answer[:2], (messages + [{"role": "user"}] * answer[2])[:answer[2]]) if answer else None

    source, last = case["window_source"], live.get("last_answer") or [0]
    tokens, share = live.get("compression") or (0, 0)
    compressor = SimpleNamespace(
        model=model, base_url=url, context_length=window, last_prompt_tokens=last[0], last_real_prompt_tokens=last[0],
        _config_context_length=window if source == "settings" else None,
        _context_default=(model, url, window if source == "fallback" else None),
        threshold_tokens=tokens, threshold_percent=share, compression_count=0,
    )
    names = ["api_calls", "input_tokens", "output_tokens", "reasoning_tokens", "total_tokens"]
    agent = SimpleNamespace(
        session_id="chat", model=model, provider="custom", base_url=url, api_mode="chat_completions",
        context_compressor=compressor, tools=[tool(*about) for about in live["tools"]], case=live,
        _usage_anchor=anchor(live.get("last_answer")), _turn_base_usage_anchor=anchor(live.get("first_answer")),
        _prompt_cache_clock_restored=True, **dict(zip([f"session_{name}" for name in names], live["totals"])),
    )
    if used_at is not None:
        record_cache_response(agent, SimpleNamespace(cache_read_tokens=64, cache_write_tokens=0), model=model,
                              provider="custom", base_url=url, api_mode="chat_completions",
                              attempt={"sent_at": NOW - used_at})
    return agent


def context(case):
    from gateway import session_controls, session_tui_reads
    from gateway.session_transcript import TranscriptReadError
    from gateway.slash_commands_status import GatewayStatusCommandsMixin

    messages = None if case["messages"] is None else transcript(case["messages"])
    agent = running(case, messages or []) if case["live"] else None

    def load(*_):
        if messages is None:
            raise TranscriptReadError("chat")
        return messages

    async def aio(answer):
        return answer()

    entry = SimpleNamespace(session_id="chat", last_prompt_tokens=case.get("used", 0))
    if "shown" in case:
        shown = [{"role": role} for role in case["shown"]]
        policy = SimpleNamespace(current_model=lambda _: case["model"])
        authority = SimpleNamespace(profile_id="default")
        rows = SimpleNamespace(messages=SimpleNamespace(read_conversation=lambda *_: [SimpleNamespace(
            as_openai_message=dict)]))

        def model_history(*_):
            return [message for message in load() if message["role"] != "session_meta"]

        with mock.patch.multiple(session_tui_reads, _context_id=lambda *_: "chat", authority_persistence=lambda _: rows,
                                 _model_history=model_history, _resident_replay=lambda *_: None), \
                mock.patch.object(session_controls, "display_projection", lambda *_: shown):
            return session_tui_reads._context(authority, None, None, policy, agent, case["words"])

    class Runner(GatewayStatusCommandsMixin):
        persistence = None
        async_session_store = SimpleNamespace(get_or_create_session=lambda _: aio(lambda: entry),
                                              load_transcript=lambda _: aio(load))
        session_store = SimpleNamespace(get_or_create_session=lambda _: entry, load_transcript=load)
        _session_key_for_source = _resident_agent_for = lambda self, _: agent

        async def _resolve_route_context(self, *_):
            if "used" not in case:
                return None
            source = {"known": "detected", "settings": "config", "fallback": "default"}[case["window_source"]]
            return SimpleNamespace(model=case["model"], context_length=case["window"], context_source=source)

    event = SimpleNamespace(source=None, get_command_args=lambda: case["words"])
    return asyncio.run(Runner()._handle_context_command(event))


def state(case):
    """What `/usage` says about the cache of the model server."""
    from agent.prompt_cache_clock import render_prompt_cache_state
    from gateway.session_usage import safe_warm_until

    return render_prompt_cache_state(safe_warm_until(running(case, [])))


def page(case):
    """What the program of a person gets to draw `/context` itself."""
    from agent.context_breakdown import live_context_breakdown
    from agent.context_file_sources import context_file_sources_for_agent

    messages = [message for message in transcript(case["messages"]) if message["role"] != "session_meta"]
    agent = running(case, messages)
    return live_context_breakdown(agent, messages, replay=None) | {"context_files": context_file_sources_for_agent(agent)}


def saved_page(case):
    from agent.usage_anchor import capture_usage_anchor
    from gateway.session_tui_reads import _idle_gauge, _stored_breakdown

    messages = transcript(case["messages"])
    answer = case["last_answer"]
    details = {"_usage_anchor": capture_usage_anchor(*answer[:2], messages[:answer[2]])} if answer else {}
    row = SimpleNamespace(system_prompt=case["prompt"], tool_pin={"version": "1", "tools": [tool(*about) for about in case["tools"]]},
                          model_config=details, prompt_cache_clock=None, model=None)
    payload = _stored_breakdown(row, messages, {}, tip="chat", store=SimpleNamespace(usage=None), replay=None)
    return {**payload, **_idle_gauge(payload, case["window"])}


def contexts(hermes, path):
    os.environ["TZ"] = "Europe/London"
    time.tzset()
    sys.path.insert(0, hermes)
    from agent import context_file_sources, system_prompt
    from tools.registry import registry

    def files(agent):
        return [dict(zip(["label", "est_tokens", "status"], file)) for file in agent.case["files"]]

    data = json.loads(Path(path).read_text())
    toolsets = {name: toolset for case in data["cases"] if case["live"] for name, toolset, _ in case["live"]["tools"]}
    with mock.patch.object(time, "time", lambda: NOW), \
            mock.patch.object(system_prompt, "build_system_prompt_parts", lambda agent: agent.case["prompt"]), \
            mock.patch.object(context_file_sources, "context_file_sources_for_agent", files), \
            mock.patch.object(registry, "get_tool_to_toolset_map", lambda: toolsets):
        cases = [{**case, "answer": context(case).split("\n"), **({"state": state(case)} if case["live"] else {}),
                  **({"page": page(case)} if case["live"] and case["messages"] is not None else {})} for case in data["cases"]]
        return SOURCE | {"cases": cases, "saved": [{**case, "page": saved_page(case)} for case in data["saved"]]}


def personality(case):
    from gateway.run_config_loaders import GatewayConfigLoadersMixin
    from gateway.slash_commands_model import GatewayModelCommandsMixin
    from hermes_constants import reset_hermes_home_override, set_hermes_home_override

    event = SimpleNamespace(get_command_args=lambda: case["words"])
    with tempfile.TemporaryDirectory() as home:
        path = Path(home) / "config.yaml"
        if case["config"] is not None:
            path.write_bytes(case["config"].encode())
            path.chmod(int(case.get("mode", "600"), 8))
        before = path.stat().st_ino if path.exists() else None
        token = set_hermes_home_override(home)
        try:
            text = asyncio.run(GatewayModelCommandsMixin._handle_personality_command(None, event))
            overlay = GatewayConfigLoadersMixin._load_ephemeral_system_prompt()
        finally:
            reset_hermes_home_override(token)
        is_new = path.exists() and path.stat().st_ino != before
        return {
            "text": text.split("\n"),
            "config": path.read_text() if is_new else None,
            "mode": f"{path.stat().st_mode & 0o7777:o}" if path.exists() else None,
            "overlay": overlay,
        }


def personalities(hermes, path):
    sys.path.insert(0, hermes)
    data = json.loads(Path(path).read_text())
    return SOURCE | {"cases": [{**case, "answer": personality(case)} for case in data["cases"]]}


if __name__ == "__main__":
    hermes, part, *cases = sys.argv[1:]
    answers = {"hints": hints, "size": sizes, "context": contexts, "personality": personalities}[part](str(Path(hermes).resolve()), *cases)
    print(json.dumps(answers, indent=1, ensure_ascii=False))
