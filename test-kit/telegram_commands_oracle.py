"""Record what the slash commands with buttons of Hermes v1.0.8 say in Telegram.

    telegram_commands_oracle.py HERMES tests/gateway/hermes/telegram_commands.json > NEW

Each part of the file is a list of cases, and each case gets `expected`:
  talks      a `config.yaml` and a model server, then what one person does -> the answers, the cards, the calls to the
             server, the notes for the model, the model and the key of the next turn, the changed settings and the saved
             lists of models. A step is a text, or `{"tap": VALUE}` on the last card. The model server is always
             `10.0.0.1`.
  sizes      a chat with `tokens` in its last request, and `/model big` in it -> the question before the change
Each case runs in a process of its own with a temporary home. The script opens no connection: `server` has the answers
to the paths that Hermes asks for, and `null` is a server that does not answer.
"""
import asyncio
import copy
import io
import json
import logging
import multiprocessing
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
from unittest.mock import AsyncMock, MagicMock
import urllib.error
import urllib.parse
import urllib.request

if os.environ.get("PYTHONHASHSEED") != "0":  # the order of a set is in some answers
    os.execve(sys.executable, [sys.executable, "-B", *sys.argv], {**os.environ, "PYTHONHASHSEED": "0"})
root, source = sys.argv[1:]
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(root).resolve()))
temporary = tempfile.TemporaryDirectory()
path = os.environ["PATH"]
os.environ.clear()
os.environ.update(HOME=temporary.name, HERMES_HOME=str(Path(temporary.name) / "initial"), PATH=path,
                  HERMES_DISABLE_LAZY_INSTALLS="1", HERMES_MANAGED_DIR=str(Path(temporary.name) / "none"))


def offline(event, args):
    if event in ("socket.getaddrinfo", "socket.connect"):
        raise PermissionError("no network in this script")


sys.addaudithook(offline)
# Hermes prints warnings too. Only the answers go to the output.
answers = os.fdopen(os.dup(1), "w")
os.dup2(2, 1)
from agent.auxiliary_unavailable import ProviderNotConfiguredError
import gateway.run
import requests
from gateway.config import Platform
from gateway.platforms.base import MessageEvent
from gateway.session import SessionSource
from hermes_cli.plugins import discover_plugins
from run_agent import AIAgent
from utils.files import fast_safe_load


class Cards:
    """The bot, which only keeps the last card."""

    def __init__(self, works):
        self.works = works
        self.shown = self.tapped = None

    async def send_choice_picker(self, *, title, choices, on_choice_selected, **_):
        self.shown = {"title": title, "choices": [[row["value"], row["label"], row["is_current"]] for row in choices]}
        self.tapped = lambda tap: on_choice_selected("1", tap)
        return SimpleNamespace(success=self.works)

    async def send_model_picker(self, *, providers, current_model, current_provider, on_model_selected, **_):
        rows = [[row["slug"], row["name"], row["is_current"], row["models"], row["total_models"]] for row in providers]
        self.shown = {"model": current_model, "provider": current_provider, "rows": rows}
        self.tapped = lambda tap: on_model_selected("1", tap, "custom")
        return SimpleNamespace(success=self.works)


class Store:
    """The saved models of the conversations."""

    def __init__(self):
        self.models = {}

    def set_model_override(self, key, model):
        self.models[key] = model

    def get_model_override(self, key):
        return self.models.get(key)


def talks(home, case):
    (home / "config.yaml").write_text(case["config"])
    (home / ".env").write_text(case.get("env", ""))
    os.environ.update(HERMES_HOME=str(home), HOME=str(home.parent), **case.get("process", {}))
    gateway.run._hermes_home = home
    discover_plugins()  # Telegram brings its own defaults of `display`
    from hermes_cli import models
    import agent.models_dev
    agent.models_dev.fetch_models_dev = lambda *args, **kwargs: {}
    asked = []

    def serve(request, *, timeout, ssl_context=None):
        where = urllib.parse.urlparse(request.full_url)
        if where.hostname != "10.0.0.1":  # Hermes also asks the servers of other providers
            raise urllib.error.URLError(ConnectionRefusedError())
        asked.append([where.path, request.get_header("Authorization")])
        answer = case.get("server", {}).get(where.path, 404)
        if answer is None:
            raise urllib.error.URLError(ConnectionRefusedError())
        if isinstance(answer, int):
            raise urllib.error.HTTPError(request.full_url, answer, "no", {}, io.BytesIO())
        return io.BytesIO(json.dumps(answer).encode())

    def serve_requests(url, *, timeout):
        """The library `requests`, which one lookup of Hermes uses."""
        try:
            body = serve(urllib.request.Request(url), timeout=timeout).read()
        except urllib.error.HTTPError as problem:
            return SimpleNamespace(ok=False, status_code=problem.code)
        return SimpleNamespace(ok=True, json=lambda: json.loads(body))

    models._urlopen_model_catalog_request = serve
    requests.get = serve_requests
    runner = object.__new__(gateway.run.GatewayRunner)
    runner.adapters = {Platform.TELEGRAM: Cards(case.get("has_cards", True))}
    runner._session_model_overrides, runner._running_agents = {}, {}
    runner._reasoning_config, runner._show_reasoning = None, False
    runner.hooks = MagicMock(emit=AsyncMock(), loaded_hooks=[])
    runner._session_db = None
    runner.session_store = Store()
    before = fast_safe_load(case["config"])

    async def run():
        bot, said = runner.adapters[Platform.TELEGRAM], []
        person = SessionSource(platform=Platform.TELEGRAM, chat_id="1", chat_type="dm", user_id="1", user_name="Ann")
        for step in case["steps"]:
            asked.clear()
            bot.shown = None
            if isinstance(step, dict):
                answer = {"text": await bot.tapped(step["tap"]) if bot.tapped else "NO CARD"}
            else:
                event = MessageEvent(text=step, source=person)
                name = step.split()[0].removeprefix("/")
                answer = {"text": await getattr(runner, f"_handle_{name}_command")(event)}
                if bot.shown:
                    answer["card"] = copy.deepcopy(bot.shown)
            if asked:
                answer["asked"] = asked[:]
            if notes := getattr(runner, "_pending_model_notes", {}):
                answer["note"] = notes.popitem()[1]
                model, server = runner._resolve_session_agent_runtime(source=person)
                try:
                    agent = AIAgent(model=model, **server, quiet_mode=True, skip_memory=True, skip_context_files=True)
                    answer["turn"] = [agent.model, agent.api_key]
                except ProviderNotConfiguredError as problem:
                    answer["turn"] = str(problem)
            said.append(answer)
        return said

    said = asyncio.run(run())
    after = fast_safe_load((home / "config.yaml").read_text())
    saved = home / "provider_models_cache.json"
    saved = json.loads(saved.read_text()) if saved.exists() else {}
    for row in saved.values():
        del row["at"]
    return {"steps": said, "config": after if after != before else None, "lists": saved}


def sizes(home, case):
    (home / "config.yaml").write_text(case["config"])
    os.environ["HERMES_HOME"] = str(home)
    from hermes_cli.model_selection_guards import SelectionContext, combined_selection_warning
    context = SelectionContext(context_tokens=case["tokens"], current_model=case["now"])
    warning = combined_selection_warning("big", provider="custom", selection_context=context)
    return warning and [warning.title, warning.message]


def answer(task):
    part, case = task
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder) / "home"
        home.mkdir()
        logging.disable(logging.CRITICAL)
        return json.loads(json.dumps(globals()[part](home, case), ensure_ascii=False).replace(str(home), "HOME"))


cases = json.loads(Path(source).read_text())
tasks = [(part, case) for part, rows in cases.items() for case in rows]
# A case changes the variables and the modules of its process, so each one gets a new process.
with multiprocessing.get_context("fork").Pool(min(8, os.cpu_count()), maxtasksperchild=1) as pool:
    for (_, case), expected in zip(tasks, pool.map(answer, tasks, chunksize=1)):
        case["expected"] = expected
parts = (f'"{part}": [\n' + ",\n".join(json.dumps(case, ensure_ascii=False) for case in rows) + "\n]"
         for part, rows in cases.items())
print("{" + ",\n".join(parts) + "}", file=answers)
