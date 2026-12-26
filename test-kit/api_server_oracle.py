"""Ask the v1.0.8 API server about startup, middleware and authenticated health.

    api_server_oracle.py HERMES crates/channels/hermes/api_server_cases.json

Only the loopback socket is real. A temporary home, simulated work and fixed
time and capacity readings keep the protocol answers repeatable across hosts.
"""
import asyncio
import contextlib
import json
import logging
import os
from pathlib import Path
import socket
import sqlite3
import sys
import tempfile
import time
from types import SimpleNamespace
from unittest.mock import patch

root, inputs = sys.argv[1:]
sys.path.insert(0, str(Path(root).resolve()))
sys.dont_write_bytecode = True
temporary = tempfile.TemporaryDirectory()
home = Path(temporary.name)
path = os.environ["PATH"]
os.environ.clear()
os.environ.update(HOME=str(home), TMPDIR=str(home), HERMES_DISABLE_LAZY_INSTALLS="1", HERMES_HOME=str(home / ".hermes"), PATH=path)
profile = home / ".hermes"
profile.mkdir()


def offline(event, args):
    if event == "socket.getaddrinfo" and args[0] not in ("127.0.0.1", "::1", "localhost", None):
        raise PermissionError("resolver outside the test")
    if event in ("socket.connect", "socket.bind") and args[0].family in (socket.AF_INET, socket.AF_INET6):
        if args[1][0] not in ("127.0.0.1", "::1"):
            raise PermissionError("socket outside the test")


sys.addaudithook(offline)
import agent.secret_scope
import gateway.config_env
import gateway.readiness
import gateway.run
import gateway.status
import hermes_cli.config_backend
import hermes_cli.profiles
from gateway.config import PlatformConfig, GatewayConfig, Platform
from gateway.platforms import api_server as api

assert api._hermes_version() == "1.0.8"
logging.basicConfig(level=logging.CRITICAL)
clock = SimpleNamespace(time=lambda: 1767225600.25, strftime=time.strftime, gmtime=time.gmtime,
                        monotonic=time.monotonic, perf_counter=time.perf_counter)
api.time = clock


class Log(logging.Handler):
    def __init__(self):
        super().__init__(logging.WARNING)
        self.messages = []

    def emit(self, record):
        self.messages.append(record.getMessage())


log = Log()
api.logger.propagate = False
api.logger.setLevel(logging.WARNING)
api.logger.addHandler(log)


def adapter(extra, enabled=True):
    platform = PlatformConfig(enabled=enabled, extra=dict(extra))
    cfg = GatewayConfig(platforms={Platform.API_SERVER: platform})
    gateway.config_env._api_server(cfg)
    value = api.APIServerAdapter(platform)
    value._write_runtime_status_safe = lambda *args, **kwargs: None
    return value, platform.enabled


async def settings(case):
    with patch.dict(os.environ, case.get("env", {})):
        app, enabled = adapter(case.get("extra", {}), case.get("enabled", True))
        valid = app._api_key_passes_startup_guard()
        error = None
        if not valid:
            assert not await app.connect()
            error = [app._fatal_error_code, app._fatal_error_message, app._fatal_error_retryable]
        result = dict(host=app._host, port=app._port, model=app._model_name,
                      origins=app._cors_origins, enabled=enabled, key=app._api_key,
                      valid=valid, error=error)
        await app.disconnect()
        return result


async def request(port, case):
    # Send just the headers. Early size rejection must not wait for a body.
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    try:
        method = case["method"]
        head = [f"{method} {case['path']} HTTP/1.1", f"Host: 127.0.0.1:{port}", "Connection: close"]
        head.extend(f"{k}: {v}" for k, v in case.get("headers", {}).items())
        log.messages.clear()
        writer.write(("\r\n".join(head) + "\r\n\r\n").encode())
        await writer.drain()
        response = (await asyncio.wait_for(reader.readuntil(b"\r\n\r\n"), 5)).decode()
        status, *headers = response.strip().split("\r\n")
        headers = {k.lower(): v for k, v in (s.split(": ", 1) for s in headers)
                   if k.lower() not in {"server", "date", "connection"}}
        size = 0 if method == "HEAD" else int(headers.get("content-length", "0"))
        body = (await reader.readexactly(size)).decode()
        if '"pid": ' in body:
            body = body.replace(f'"pid": {os.getpid()}', '"pid": 1234')
            headers["content-length"] = str(len(body.encode()))
        return {"status": int(status.split()[1]), "headers": headers, "body": body,
                "warnings": log.messages.copy()}
    finally:
        writer.close()
        await writer.wait_closed()


def prepare(directory, case):
    if "runtime" in case:
        (directory / "gateway_state.json").write_text(json.dumps(case["runtime"]))
    if "config" in case:
        (directory / "config.yaml").write_text(case["config"])
    db = directory / "state.db"
    state = case.get("db")
    if state == "directory":
        db.mkdir()
    if state == "empty":
        db.touch()
    if state in ("damaged", "replaced"):
        db.write_bytes(b"not a database at all" * 100)
    if state == "replaced":
        from persistence.sqlite.services import probe_state_db
        assert probe_state_db(db).detail == "corrupt"
        db.unlink()
    if state in ("valid", "replaced"):
        with contextlib.closing(sqlite3.connect(db)) as conn:
            conn.execute("CREATE TABLE synthetic (x)")


async def answer(app, case, secondary, port):
    with contextlib.ExitStack() as stack:
        directory = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        prepare(directory, case)
        def swap(module, attr, value):
            stack.enter_context(patch.object(module, attr, value))

        def unavailable(*args, **kwargs):
            raise hermes_cli.config_backend.ConfigBackendUnavailable("configuration offline")

        def secret(name, default=None, **kw):
            if name == "API_SERVER_KEY" and api._api_request_profile.get() == "alpha":
                return secondary
            return default

        multiplex = case.get("multiplex", False)
        app.gateway_runner = SimpleNamespace(config=SimpleNamespace(multiplex_profiles=multiplex))
        app._cors_origins = ("*",) if case.get("wildcard") else normal_origins
        if multiplex:
            swap(hermes_cli.profiles, "profiles_to_serve", lambda **kw: [
                (k, directory) for k in ("default", "alpha", "empty")])
            swap(app, "_profile_scope", unavailable if case.get("outage") else lambda _: contextlib.nullcontext())
            swap(agent.secret_scope, "get_secret", secret)
        if case.get("occupied"):
            swap(hermes_cli.profiles, "profile_exists", lambda name: name == "hermes")
        if case.get("config_unavailable"):
            swap(hermes_cli.config_backend, "config_exists", unavailable)
        swap(gateway.readiness, "get_hermes_home", lambda: directory)
        swap(gateway.status, "_get_runtime_status_path", lambda: directory / "gateway_state.json")
        swap(gateway.run, "_resolve_gateway_model", lambda: case.get("model", "local-model"))
        used = int(case.get("disk", 47) * 10)
        usage = SimpleNamespace(total=1000, used=used, free=1000 - used)
        swap(gateway.readiness, "shutil", SimpleNamespace(disk_usage=lambda path: usage))
        if case.get("metrics"):
            app._run_statuses = {str(i): {"status": v} for i, v in enumerate(
                ["queued", "running", "waiting_for_approval", "stopping", "completed", "failed"])}
            app._inflight_agent_runs = 3
            for n in range(1, 26):
                app._record_api_metrics({"total_tokens": n}, n / 1000)
        if case.get("next_day"):
            clock.time = lambda: 1767312000.25
        swap(app, "_readiness_work_counts", lambda: (app._active_structured_run_count(), 2, 3))
        return await request(port, case)


def accessible(case):
    if "addresses" not in case:
        return api.is_network_accessible(case["host"])

    def resolve(*args):
        if case["addresses"] is None:
            raise socket.gaierror("synthetic DNS failure")
        return [(None, None, None, "", (addr, 0)) for addr in case["addresses"]]

    with patch.object(socket, "getaddrinfo", resolve):
        return api.is_network_accessible(case["host"])


def concurrency(case):
    # The agent endpoints are separate from health. Ask the adapter directly
    # which requests it would reject before handing work to an agent.
    with patch("hermes_cli.config.load_config", return_value=case["config"]):
        cap = api.APIServerAdapter._resolve_max_concurrent_runs()
    app = object.__new__(api.APIServerAdapter)
    app._max_concurrent_runs = cap
    app._pending_agent_requests = case["pending"]
    app._inflight_agent_runs = case["inflight"]
    app._active_run_tasks = {
        i: SimpleNamespace(done=lambda done=done: done)
        for i, done in enumerate(case["done"])
    }
    token = api._api_agent_request_reservation.set(case["reservation"])
    try:
        response = app._concurrency_limited_response()
        limited = None if response is None else {
            "status": response.status,
            "headers": {k.lower(): v for k, v in response.headers.items()},
            "body": response.text,
        }
        return dict(cap=cap, work=app.active_agent_work_count(), limited=limited)
    finally:
        api._api_agent_request_reservation.reset(token)


async def main():
    global normal_origins
    if inputs == "serve":
        for line in sys.stdin:
            print(json.dumps(await settings(json.loads(line))), flush=True)
        return
    cases = json.loads(Path(inputs).read_text())
    result = {"settings": [await settings(c) for c in cases["settings"]]}
    result["addresses"] = [accessible(c) for c in cases["addresses"]]
    result["limits"] = [concurrency(c) for c in cases["limits"]]
    app, _ = adapter(cases["listener"])
    normal_origins = app._cors_origins
    assert await app.connect()
    try:
        port = app._site._server.sockets[0].getsockname()[1]
        result["info"] = await app.get_chat_info("example")
        sent = await app.send("example", "text")
        result["send"] = [sent.success, sent.error]
        result["requests"] = []
        for i, case in enumerate(cases["requests"]):
            value = await answer(app, case, cases["secondary_key"], port)
            assert value["status"] != 500, (i, case, value)
            result["requests"].append(value)
    finally:
        await app.disconnect()
    print(json.dumps(result, indent=2))


asyncio.run(main())
