"""Record what the slash commands with buttons of Hermes v1.0.8 say in Telegram.

    telegram_commands_oracle.py HERMES tests/gateway/hermes/telegram_commands.json > NEW

Each part of the file is a list of cases, and each case gets `expected`:
  talks      a `config.yaml` and a model server, then what one person does -> the answers, the cards, the calls to the
             server, the changed settings and the saved lists of models. With `shows_file`, also the text and the mode of
             `config.yaml` after them. A step is a command, a message to the model,
             `{"tap": VALUE}` on the last card (with the name of its server in `provider`, or `custom`),
             `{"config": TEXT}` for a new `config.yaml`, or `{"restart": true}`. For a message, the answer is the
             model, the key, the address and the note for the model.
  sizes      a chat with `tokens` in its last request, and `/model big` in it -> the question before the change
Each case runs in a process of its own with a temporary home. The script opens no connection: `server` has the answers
to the paths that Hermes asks for, with the address before the path if the servers of a case differ. `null` is a server
that does not answer.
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
from hermes_cli.providers import get_label
from run_agent import AIAgent
from utils.files import fast_safe_load


SERVERS = ["10.0.0.1", "10.0.0.2", "localhost", "api.lab.example", "openrouter.ai"]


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
        label = get_label(current_provider)
        if label != rows[0][1]:
            self.shown["label"] = label
        self.tapped = lambda tap, provider="custom": on_model_selected("1", tap, provider)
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
        if where.hostname not in SERVERS:  # Hermes also asks the servers of other providers
            raise urllib.error.URLError(ConnectionRefusedError())
        headers = {name.lower(): value for name, value in request.header_items() if name.lower().startswith("x-")}
        asked.append([where.netloc + where.path, request.get_header("Authorization"), *([headers] if headers else [])])
        answers = case.get("server", {})
        answer = answers.get(where.netloc + where.path, answers.get(where.path, 404))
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
    bot, store = Cards(case.get("has_cards", True)), Store()

    def start():
        runner = object.__new__(gateway.run.GatewayRunner)
        runner.adapters = {Platform.TELEGRAM: bot}
        runner._session_model_overrides, runner._running_agents = {}, {}
        runner._reasoning_config, runner._show_reasoning = None, False
        runner.hooks = MagicMock(emit=AsyncMock(), loaded_hooks=[])
        runner._session_db = None
        runner.session_store = store
        return runner

    def turn(runner, person):
        key = runner._session_key_for_source(person)
        note = getattr(runner, "_pending_model_notes", {}).pop(key, None)
        model, server = runner._resolve_session_agent_runtime(source=person)
        try:
            agent = AIAgent(model=model, **server, quiet_mode=True, skip_memory=True, skip_context_files=True)
            server = [agent.model, agent.api_key, agent.base_url]
        except ProviderNotConfiguredError as problem:
            server = str(problem)
        runner._restore_pending_one_turn_model_override(key)
        return {"turn": server, "note": note}

    async def run():
        runner, said = start(), []
        person = SessionSource(platform=Platform.TELEGRAM, chat_id="1", chat_type="dm", user_id="1", user_name="Ann")
        for step in case["steps"]:
            asked.clear()
            bot.shown = None
            if isinstance(step, dict) and "config" in step:
                (home / "config.yaml").write_text(step["config"])
                answer = {}
            elif isinstance(step, dict) and "restart" in step:
                runner, answer = start(), {}
            elif isinstance(step, dict):
                answer = {"text": await bot.tapped(*step.values()) if bot.tapped else "NO CARD"}
            elif not step.startswith("/"):
                answer = turn(runner, person)
            else:
                event = MessageEvent(text=step, source=person)
                name = step.split()[0].removeprefix("/")
                answer = {"text": await getattr(runner, f"_handle_{name}_command")(event)}
                if bot.shown:
                    answer["card"] = copy.deepcopy(bot.shown)
            if asked:
                answer["asked"] = asked[:]
            said.append(answer)
        return said

    said = asyncio.run(run())
    before = [step["config"] for step in case["steps"] if isinstance(step, dict) and "config" in step]
    before = fast_safe_load([case["config"], *before][-1])
    file = home / "config.yaml"
    after = fast_safe_load(file.read_text())
    saved = home / "provider_models_cache.json"
    saved = json.loads(saved.read_text()) if saved.exists() else {}
    for row in saved.values():
        del row["at"]
    answer = {"steps": said, "config": after if after != before else None, "lists": saved}
    if case.get("shows_file"):
        answer["file"] = [file.read_text(), f"{file.stat().st_mode & 0o777:o}"]
    return answer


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
