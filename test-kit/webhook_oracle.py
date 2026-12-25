"""Capture webhook answers from Hermes v1.0.8.

Use the test kit's Python with bytecode disabled:
  webhook_oracle.py HERMES CASES
  webhook_oracle.py HERMES serve

Only loopback sockets and a temporary synthetic profile are used.
"""
import asyncio
import json
import logging
import os
import socket
import sys
import tempfile
from contextlib import redirect_stdout
from ipaddress import ip_address
from pathlib import Path
from types import SimpleNamespace


def local_connections():
    getaddrinfo = socket.getaddrinfo

    def resolve(host, *args, **kw):
        if host not in ("localhost", "127.0.0.1", "::1", None):
            raise socket.gaierror(socket.EAI_NONAME, "Name or service not known")
        return getaddrinfo(host, *args, **kw)

    def audit(event, args):
        if event == "socket.connect" and args[0].family in (socket.AF_INET, socket.AF_INET6):
            if not ip_address(args[1][0]).is_loopback:
                raise PermissionError("non-loopback connection")

    socket.getaddrinfo = resolve
    sys.addaudithook(audit)


class Logs(logging.Handler):
    def __init__(self, home):
        super().__init__()
        self.home = home
        self.lines = []

    def emit(self, record):
        if record.name.startswith("gateway.platforms.webhook"):
            message = record.getMessage().replace(self.home, "HOME")
            self.lines.append(f"{record.levelname} {record.name}: {message}")

    def take(self):
        lines, self.lines = self.lines, []
        return lines


def settings(case):
    from gateway.config import Platform, PlatformConfig
    from gateway.config_env import _webhook
    from gateway.platforms.webhook import WebhookAdapter

    extra = case.get("extra", {})
    if "enabled" in case:
        extra["_enabled_explicit"] = True
    config = PlatformConfig(enabled=case.get("enabled", False), extra=extra)
    env = case.get("env", {})
    assert set(env) <= {"WEBHOOK_ENABLED", "WEBHOOK_PORT", "WEBHOOK_SECRET"}
    os.environ.update(env)
    try:
        _webhook(SimpleNamespace(platforms={Platform.WEBHOOK: config}))
    finally:
        for name in env:
            del os.environ[name]
    try:
        adapter = WebhookAdapter(config)
        for name, route in adapter._routes.items():
            adapter._validate_route(name, route)
        return dict(host=adapter._host, port=adapter._port, enabled=config.enabled,
                    token=adapter.token, limit=adapter._rate_limit, size=adapter._max_body_bytes,
                    timeout=adapter._route_processor.script_timeout_seconds)
    except (ValueError, TypeError, AttributeError) as error:
        return {"error": str(error)}


def transform(adapter, case, log):
    from gateway.platforms.webhook_mcp_events import render_mcp_event_prompt

    payload = case["payload"]
    event = case.get("event", "push")
    route = case.get("route", "route")
    template = case.get("template", "")
    processor = adapter._route_processor
    filters = {"filters": case.get("filters")}
    try:
        accepted = processor.route_filters_match(filters, payload, event, case.get("headers", {}))
    except (TypeError, AttributeError) as e:
        return {"raised": str(e), "log": log.take()}
    answer = {"matched": accepted, "prompt": adapter._render_prompt(template, payload, event, route)}
    if case.get("mcp"):
        answer["prompt"] = render_mcp_event_prompt(adapter, {"mcp_event": {}, "prompt": template},
                                                   payload, event, route) or answer["prompt"]
    if "coalesce" in case:
        answer["key"] = adapter._coalescer.group_key(route, case["coalesce"], payload, event)
    if "extra" in case:
        answer["extra"] = adapter._render_delivery_extra(case["extra"], payload)
    answer["log"] = log.take()
    return answer


def helpers(cases, log, serve, output):
    from gateway.config import PlatformConfig
    from gateway.platforms.webhook import WebhookAdapter, _WebhookDeliveryIdentity, is_autonomous_silence_response
    from gateway.platforms.webhook_delivery import validate_destination
    from persistence import AuthorityRefusal

    adapter = WebhookAdapter(PlatformConfig(enabled=True))
    log.take()
    if serve:
        for line in sys.stdin:
            print(json.dumps(transform(adapter, json.loads(line), log)), file=output, flush=True)
        return

    def destination(values):
        try:
            return validate_destination(values)
        except AuthorityRefusal as e:
            return {"error": e.reason}

    def identity(values):
        chat = _WebhookDeliveryIdentity.from_parts(*values).session_chat_id
        return [chat, _WebhookDeliveryIdentity.route_from_chat_id(chat)]

    return {
        "transform": [transform(adapter, case, log) for case in cases.get("transform", [])],
        "settings": [settings(case) for case in cases.get("settings", [])],
        "identity": [identity(values) for values in cases.get("identity", [])],
        "destination": [destination(values) for values in cases.get("destination", [])],
        "silence": [is_autonomous_silence_response(text) for text in cases.get("silence", [])],
        # ferrmes-r6p preserves both the request bytes and Python's own values.
        "unusual": {name: {"body_hex": raw.hex(), "json_text": json.dumps(adapter._parse_body(raw), ensure_ascii=True)}
                    for name, text in cases.get("unusual", {}).items() if (raw := text.encode())},
    }


def main():
    root, source = sys.argv[1:]
    serve = source == "serve"
    cases = {} if serve else json.loads(Path(source).read_text())
    sys.path.insert(0, str(Path(root).resolve()))
    local_connections()
    output = sys.stdout
    parent = os.environ.get("HERMES_HOME") if serve else None
    with tempfile.TemporaryDirectory(dir=parent) as home, redirect_stdout(sys.stderr):
        for key in set(os.environ) - {"PATH", "TMPDIR"}:
            del os.environ[key]
        os.environ.setdefault("TMPDIR", home)
        os.environ.update(HOME=home, HERMES_HOME=home, HERMES_DISABLE_LAZY_INSTALLS="1")
        for name, text in cases.get("files", {}).items():
            assert Path(name).name == name
            (Path(home) / name).write_text(text)
        log = Logs(home)
        logging.basicConfig(level=logging.NOTSET, handlers=[log], force=True)
        if "wire" in cases:
            from webhook_wire import capture
            answers = asyncio.run(capture(cases, log, Path(home)))
        else:
            answers = helpers(cases, log, serve, output)
    if not serve:
        print(json.dumps(answers, ensure_ascii=True, indent=1))


if __name__ == "__main__":
    main()
