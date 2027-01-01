"""Record which model server Hermes v1.0.8 takes for a chat of Telegram, and what it tells about it.

    model_routes_oracle.py HERMES tests/gateway/hermes/model_routes.json > NEW

Each part of the file is a list of cases, and each case gets `expected`:
  rooms      a `config.yaml`, a `.env` and the settings of one chat -> the server for a turn, and the lines after `/new`
  kept       the same files after a restart and the choice of `/model` that the chat had saved -> the server for a turn
  switches   the same files, then the words of `/model` -> the server, its name and what `config.yaml` gets
  windows    a `config.yaml` and a model -> the size of its context window, and where the size comes from
  limits     the headers of an answer -> the line about the limits of the server in `/usage`
Each case runs in a process of its own with a temporary home. The script opens no connection, so no server tells its
own size. The time of the answer is fixed.
"""
import json
import logging
import multiprocessing
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace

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
from hermes_cli.plugins import discover_plugins

discover_plugins()
import gateway.run
from gateway.config import Platform, load_gateway_config
from gateway.session import SessionSource
from hermes_cli.env_loader import load_hermes_dotenv

LOGGERS = ("hermes_cli.config", "hermes_cli.runtime_provider", "agent.models_dev")
CHAT = SessionSource(platform=Platform.TELEGRAM, chat_id="-1001", chat_type="group", user_id="7")
lines = []


class Keep(logging.Handler):
    def emit(self, record):
        level = logging.INFO if record.name == "hermes_cli.runtime_provider" else logging.WARNING
        if record.name.startswith(LOGGERS) and record.levelno >= level:
            line = f"{record.levelname} {record.getMessage()}"
            if line not in lines:  # the same line comes once for each reader of the file
                lines.append(line)


def start(home, case):
    (home / "config.yaml").write_text(case["config"])
    (home / ".env").write_text(case.get("env", ""))
    os.environ["HERMES_HOME"] = str(home)
    os.environ["HOME"] = str(home.parent)
    gateway.run._hermes_home = home
    load_hermes_dotenv(hermes_home=home)
    lines.clear()


def server(model, runtime, requested):
    from agent.agent_init import _merge_custom_provider_extra_body
    from agent.custom_entry_pool import custom_header_name
    from hermes_cli.config import get_compatible_custom_providers, load_config
    from hermes_cli.config_providers import get_custom_provider_extra_headers
    key = runtime.get("api_key")
    name = custom_header_name(runtime.get("provider"), requested, runtime.get("base_url"), key)
    # An agent adds these fields when it starts.
    agent = SimpleNamespace(model=model, **{name: runtime.get(name) for name in ("provider", "base_url", "request_overrides")})
    _merge_custom_provider_extra_body(agent, get_compatible_custom_providers(load_config()))
    return {
        "model": model, "provider": runtime.get("provider"), "base_url": runtime.get("base_url"),
        "api_key": "a command" if callable(key) else key, "api_mode": runtime.get("api_mode"),
        "headers": get_custom_provider_extra_headers(runtime.get("base_url"), provider_name=name),
        "body": (agent.request_overrides or {}).get("extra_body") or {},
    }


def rooms(home, case):
    from gateway.run_turn_prepare import _resolve_channel_runtime
    start(home, case)
    config = load_gateway_config()
    runner = object.__new__(gateway.run.GatewayRunner)
    runner.config = config
    runner._serving_channel_config = lambda source: config
    lines.clear()
    try:
        runtime = gateway.run._resolve_runtime_agent_kwargs()
    except RuntimeError as error:
        runtime = {"error": str(error)}
    try:
        model, runtime = _resolve_channel_runtime(runner, CHAT, gateway.run._resolve_gateway_model(), runtime)
    except RuntimeError as error:
        return {"error": str(error), "logs": lines[:]}
    if "error" in runtime:
        return {**runtime, "logs": lines[:]}
    logs = lines[:]
    return {**server(model, runtime, runtime.get("requested_provider")), "logs": logs,
            "about": runner._format_session_info(CHAT)}


def kept(home, case):
    start(home, case)
    runner = object.__new__(gateway.run.GatewayRunner)
    runner.session_store = SimpleNamespace(get_model_override=lambda key: dict(case["saved"]))
    warnings = []
    gateway.run.logger.warning = lambda text, *values, **more: warnings.append(values)
    model, runtime = runner._resolve_session_agent_runtime(session_key="chat")
    if warnings:
        return {"error": str(warnings[0][1])}
    return server(model, runtime, runtime.get("requested_provider"))


def switches(home, case):
    from hermes_cli.config import get_compatible_custom_providers, load_config
    from hermes_cli.model_switch import model_selection_config_updates, switch_model
    start(home, case)
    config = load_config()
    current = gateway.run._resolve_runtime_agent_kwargs()
    result = switch_model(case["model"], current.get("requested_provider") or current["provider"],
                          gateway.run._resolve_gateway_model(), current["base_url"], current["api_key"],
                          explicit_provider=case["provider"], user_providers=config.get("providers"),
                          custom_providers=get_compatible_custom_providers(config))
    if not result.success:
        return {"error": result.error_message}
    updates = model_selection_config_updates(result, config["model"])
    return {"model": result.new_model, "provider": result.target_provider, "label": result.provider_label,
            "base_url": result.base_url, "api_key": result.api_key,
            "saved": updates}


def windows(home, case):
    start(home, case)
    found = gateway.run._resolve_gateway_model_context(case["model"])
    return {"size": found.context_length, "source": found.context_source, "logs": lines[:]}


def limits(home, case):
    from agent import rate_limit_tracker as tracker
    tracker.time = SimpleNamespace(time=lambda: 1000.0)
    state = tracker.parse_rate_limit_headers(case["headers"], provider="custom")
    return state and tracker.format_rate_limit_compact(state)


def answer(task):
    part, case = task
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder) / "home"
        home.mkdir()
        logging.disable(logging.NOTSET)
        logging.getLogger().handlers[:] = [Keep()]
        logging.getLogger().setLevel(logging.INFO)
        return globals()[part](home, case)


cases = json.loads(Path(source).read_text())
tasks = [(part, case) for part, rows in cases.items() for case in rows]
# A case changes the variables and the modules of its process, so each one gets a new process.
with multiprocessing.get_context("fork").Pool(min(8, os.cpu_count()), maxtasksperchild=1) as pool:
    for (_, case), expected in zip(tasks, pool.map(answer, tasks, chunksize=1)):
        case["expected"] = expected
parts = (f'"{part}": [\n' + ",\n".join(json.dumps(case) for case in rows) + "\n]" for part, rows in cases.items())
print("{" + ",\n".join(parts) + "}", file=answers)
