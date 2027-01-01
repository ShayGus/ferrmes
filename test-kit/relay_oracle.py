"""Record Hermes v1.0.8 relay decisions and loopback wire exchanges.

    test-kit/venv/bin/python -B test-kit/relay_oracle.py > relay_answers.json
    test-kit/venv/bin/python -B test-kit/relay_oracle.py --commands > commands.json

Use the pinned test kit described in README.md. No accounts or services are
needed. The optional generated Rust comparisons send JSON lines on stdin.
"""

import argparse
import asyncio
import base64
import contextlib
import dataclasses
import hashlib
import http.server
import json
import logging
import os
from pathlib import Path
import re
import socket
import socketserver
import sys
import tempfile
import threading
from unittest.mock import patch

kit = Path(__file__).resolve().parent
sys.path.insert(0, str(kit / "hermes"))
sys.dont_write_bytecode = True
cases_file = kit.parent / "crates/channels/hermes/relay_cases.json"
scratch = Path(__file__).resolve().parents[1] / "target" / "channel-kit" / "tmp"
scratch.mkdir(parents=True, mode=0o700, exist_ok=True)
temp = tempfile.TemporaryDirectory(prefix="relay-", dir=scratch)
home = Path(temp.name)
path = os.environ["PATH"]
os.environ.clear()
os.environ.update(
    HOME=str(home), HERMES_HOME=str(home), TMPDIR=str(home), PATH=path,
    PYTHONDONTWRITEBYTECODE="1", PIP_DISABLE_PIP_VERSION_CHECK="1",
    UV_OFFLINE="1", HERMES_DISABLE_AUTO_UPDATE="1", HERMES_DISABLE_LAZY_INSTALLS="1",
)
logging.disable(logging.CRITICAL)


def no_external_network(name, args):
    if name == "socket.getaddrinfo" and args[0] not in ("127.0.0.1", b"127.0.0.1"):
        raise PermissionError("External lookup during relay recording")
    if name in ("socket.connect", "socket.bind") and args[0].family in (
        socket.AF_INET, socket.AF_INET6,
    ) and args[1][0] != "127.0.0.1":
        raise PermissionError("External connection during relay recording")


sys.addaudithook(no_external_network)

import websockets
from websockets.extensions.permessage_deflate import ServerPerMessageDeflateFactory
from gateway import relay
from gateway.config import PlatformConfig
from gateway.platforms.event import clean_attachment_filename
from gateway.relay import auth, link, media, ws_transport as wire
from gateway.relay.adapter import RelayAdapter
from gateway.relay.adapter_discord_interaction import RelayDiscordInteractionMixin
from gateway.relay.adapter_inbound_media import localize_inbound_media
from gateway.relay.descriptor import CapabilityDescriptor
from gateway.relay.redial_backoff import RedialBackoff


def project(event):
    if event is None:
        return None
    source = event.source
    return dict(
        text=event.text,
        kind=event.message_type.value,
        id=event.message_id or "",
        platform=source.platform.value,
        source={k: getattr(source, k) for k in (
            "chat_id", "chat_type", "chat_name", "user_id", "user_name",
            "thread_id", "chat_topic", "user_id_alt", "chat_id_alt",
            "scope_id", "parent_chat_id", "message_id", "profile",
            "auto_thread_created", "auto_thread_initial_name", "prospective_thread_id",
            "delivered_via_upstream_relay",
        )},
        reply=[event.reply_to_message_id, event.reply_to_text,
               event.reply_to_author_name, event.reply_to_is_own_message],
        media=[event.media_urls, event.media_types, event.media_filenames, event.media_text_inlined],
        context=event.channel_context,
        prompt=event.prompt_response is not None,
    )


def config_values():
    platforms = relay.relay_platform_identities()
    fronted, exclusive = link.relay_channel_view()
    return {
        "disabled": relay.relay_explicitly_disabled(),
        "url": relay.relay_url(),
        "identities": platforms,
        "fronted": sorted(fronted),
        "exclusive": exclusive,
        "policies": [relay.relay_relevance_policy(p) for p, _ in platforms],
        "bots": [link.shared_bot_url(p, "a=b: ") for p, _ in platforms],
        "endpoint": relay.relay_endpoint(),
        "instance": relay.relay_instance_id(),
        "wake": relay.relay_wake_url(),
        "display": relay.relay_display_name(),
        "routes": relay.relay_route_keys(),
        "drain": wire._disconnect_drain_grace_s(),
    }


def evaluate(kind, case):
    if kind == "extensions":
        # Hermes leaves the client's default extension offer in place. Try
        # encoding hello as well, because a negotiated window can fail there.
        from websockets.client import ClientProtocol
        from websockets.datastructures import Headers
        from websockets.exceptions import InvalidHandshake
        from websockets.extensions.permessage_deflate import enable_client_permessage_deflate
        from websockets.frames import Frame, Opcode
        from websockets.uri import parse_uri

        client = ClientProtocol(parse_uri("ws://127.0.0.1/relay"),
                                extensions=enable_client_permessage_deflate(None))
        headers = Headers([("Sec-WebSocket-Extensions", case)])
        try:
            for extension in client.process_extensions(headers):
                extension.encode(Frame(Opcode.TEXT, b'{"type": "hello"}\n'))
            return True
        except (InvalidHandshake, ValueError):
            return False
    if kind == "event":
        return project(wire._event_from_wire(case))
    if kind == "discord":
        payload = json.dumps(case["body"]).encode()
        forward = wire._passthrough_from_wire({
            "platform": "discord", "profile": case.get("profile"),
            "bodyB64": base64.b64encode(payload).decode(),
        })
        return project(RelayDiscordInteractionMixin()._discord_interaction_to_event(forward))
    if kind == "settings":
        cfg = case.get("config", {})
        with (patch.dict(os.environ, case.get("env", {})),
              patch.object(relay, "_load_cfg", return_value=cfg),
              patch("gateway.config_loader.read_yaml_layers", return_value=cfg)):
            return config_values()
    if kind == "auth":
        with patch.object(auth.time, "time", return_value=case["now"]):
            return auth.make_token(case["payload"], case["secret"], case["ttl"])
    if kind == "descriptor":
        try:
            parsed = CapabilityDescriptor.from_json(json.dumps(case))
        except (TypeError, ValueError):
            return None
        return {
            "descriptor": json.loads(parsed.to_json()),
            "ops": [parsed.supports_op(op) for op in
                    ("send", "edit", "typing", "follow_up", "send_media", "delete", "prompt")],
        }
    if kind == "url":
        try:
            base = media.media_base_url(case)
        except ValueError as exc:
            base = str(exc)
        return [wire._ws_dial_url(case), base]
    if kind == "origin":
        base, url = case
        return media.RelayMediaClient(base, "fixture-id", "fixture-secret").is_relay_media_url(url)
    if kind == "filename":
        return clean_attachment_filename(case)
    if kind == "disposition":
        return media._content_disposition_filename(case)
    if kind == "backoff":
        class Midpoint:
            def uniform(self, low, high):
                return (low + high) / 2

        now = 0.0
        backoff = RedialBackoff(rng=Midpoint(), clock=lambda: now)
        result = []
        for index, (age, close) in enumerate(case):
            if age is not None:
                backoff.connection_up(index)
                now += age
                backoff.connection_up(index)
            backoff.connection_down(index, close)
            result.append([backoff.window(), backoff.next_delay()])
        return result
    raise ValueError(kind)


def generated():
    for line in sys.stdin:
        case = json.loads(line)
        print(json.dumps(evaluate(case["kind"], case["value"])), flush=True)


def commands():
    """Regenerate the pinned command tables in crates/channels/src/relay/."""
    from gateway.relay.command_manifest import build_relay_command_manifest
    from hermes_cli.commands_platforms import slack_subcommand_map

    slack = slack_subcommand_map()
    if not all(target == "/" + name for name, target in slack.items()):
        raise ValueError("Slack subcommand map contains an alias")
    data = {"slack": sorted(slack), "discord": build_relay_command_manifest()}
    print(json.dumps(data, ensure_ascii=False, indent=2))


async def compression(mode, descriptor):
    """Use Hermes' production transport as the client in all three modes."""
    settings = {}
    if mode != "default":
        settings["compression"] = None
    if mode == "no-context":
        settings["extensions"] = [ServerPerMessageDeflateFactory(
            server_no_context_takeover=True, client_no_context_takeover=True,
            server_max_window_bits=10, client_max_window_bits=10,
        )]
    complete = asyncio.get_running_loop().create_future()

    async def handler(ws):
        try:
            transcript = {
                "path": ws.request.path,
                "agent": ws.request.headers["User-Agent"],
                "offer": ws.request.headers.get("Sec-WebSocket-Extensions"),
                "accepted": ws.response.headers.get("Sec-WebSocket-Extensions"),
                "hello": await ws.recv(),
                "messages": [],
            }
            await ws.send(json.dumps({"type": "descriptor", "descriptor": descriptor}) + "\n")
            for n in range(5):
                request = json.loads(await ws.recv())
                text = request["action"]["content"]
                transcript["messages"].append([request["type"], request["platform"],
                                               request["botId"], len(text)])
                response = json.dumps({
                    "type": "outbound_result", "requestId": request["requestId"],
                    "result": {"success": True, "echo": text},
                }) + "\n"
                await ws.send([response[:120], response[120:]] if n % 2 else response)
            pong = await ws.ping(b"fixture")
            await asyncio.wait_for(pong, 3)
            complete.set_result(transcript)
            await ws.wait_closed()
        except Exception as exc:
            if not complete.done():
                complete.set_exception(exc)

    async with websockets.serve(handler, "127.0.0.1", 0, **settings) as server:
        port = server.sockets[0].getsockname()[1]
        transport = wire.WebSocketRelayTransport(f"ws://127.0.0.1:{port}", "telegram", "fixture")
        await transport.connect()
        try:
            await transport.handshake()
            for n in range(5):
                text = f"{n}/" + "abc-fake-xyz" * 1024
                result = await transport.send_outbound(
                    {"op": "send", "chat_id": "42", "content": text}, platform="telegram",
                )
                assert result["echo"] == text
            return await asyncio.wait_for(complete, 5)
        finally:
            await transport.disconnect()


async def disconnect(case, descriptor):
    """Cancel during the idle handshake with writes already on the wire."""
    received = asyncio.Event()
    idle = asyncio.Event()
    resume = asyncio.Event()
    operations = ("edit", "send_media")

    async def handler(ws):
        assert json.loads(await ws.recv())["type"] == "hello"
        await ws.send(json.dumps({"type": "descriptor", "descriptor": descriptor}) + "\n")
        requests = [json.loads(await ws.recv()) for _ in operations]
        received.set()
        assert json.loads(await ws.recv())["type"] == "going_idle"
        idle.set()
        await resume.wait()
        if case == "unanswered":
            await ws.send('{"type":"going_idle_ack"}\n')
        elif case == "late_reply":
            for request in requests:
                await ws.send(json.dumps({
                    "type": "outbound_result", "requestId": request["requestId"],
                    "result": {"success": True, "message_id": request["action"]["op"]},
                }) + "\n")
        await ws.wait_closed()

    async with websockets.serve(handler, "127.0.0.1", 0) as server:
        port = server.sockets[0].getsockname()[1]
        transport = wire.WebSocketRelayTransport(f"ws://127.0.0.1:{port}", "telegram", "fixture")
        await transport.connect()
        try:
            desc = await transport.handshake()
            adapter = RelayAdapter(PlatformConfig(enabled=True), desc, transport)
            writes = [asyncio.create_task(transport.send_outbound({"op": op})) for op in operations]
            await received.wait()
            budget = "5" if case == "late_reply" else "0.5"
            with patch.dict(os.environ, HERMES_GATEWAY_ADAPTER_DISCONNECT_TIMEOUT=budget):
                shutdown = asyncio.create_task(adapter.disconnect())
                await idle.wait()
                if case != "unanswered":
                    shutdown.cancel()
                if case == "late_reply":
                    while not transport._closing:
                        await asyncio.sleep(0)
                resume.set()
                with contextlib.suppress(asyncio.CancelledError):
                    await shutdown
            return dict(zip(operations, await asyncio.gather(*writes)))
        finally:
            resume.set()
            await transport.disconnect()


@contextlib.contextmanager
def refusing_proxy(status, protocol):
    class Proxy(http.server.BaseHTTPRequestHandler):
        protocol_version = protocol

        def log_message(self, *args):
            pass

        def do_CONNECT(self):
            self.server.attempts += 1
            self.server.requests.append({
                "target": self.path,
                "headers": {k.lower(): v for k, v in self.headers.items()},
            })
            self.send_response(status)
            self.send_header("Content-Length", "0")
            self.send_header("Connection", "close")
            self.end_headers()

    with LocalServer(("127.0.0.1", 0), Proxy) as server:
        server.attempts = 0
        server.requests = []
        worker = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.01})
        worker.start()
        try:
            yield server
        finally:
            server.shutdown()
            worker.join()


async def rejected_connection(case, proxy_status=None, protocol="HTTP/1.1"):
    """Exercise an untrusted TLS peer or a refused proxy tunnel on loopback."""
    import channel_tls
    import ssl
    import urllib.request
    from websockets.exceptions import InvalidProxyMessage, InvalidProxyStatus

    warnings = []

    def capture(logger):
        def warning(message, *args, **kwargs):
            line = message % args
            if "CERTIFICATE_VERIFY_FAILED" in line or "Tunnel connection failed" in line:
                warnings.append(f"WARNING {logger.name}: " + line.replace(base, "{base}"))
        return warning

    peer = refusing_proxy(proxy_status, protocol) if proxy_status else channel_tls.rejecting_server()
    with peer as server:
        base = "https://relay.invalid" if proxy_status else f"https://127.0.0.1:{server.port}"
        env = {"GATEWAY_RELAY_URL": base, "GATEWAY_RELAY_PLATFORMS": "telegram"}
        if proxy_status:
            credentials = "fixture:example@" if proxy_status == 407 else ""
            env["https_proxy"] = f"http://{credentials}127.0.0.1:{server.server_address[1]}"
        if case in ("ambient", "oauth"):
            env["GATEWAY_RELAY_IDP_TOKEN_URL"] = base + "/idp"
            if case == "oauth":
                env.update(GATEWAY_RELAY_IDP_CLIENT_ID="fixture", GATEWAY_RELAY_IDP_CLIENT_SECRET="test-only")
        elif case not in ("provision", "websocket"):
            env.update(GATEWAY_RELAY_ID="fixture", GATEWAY_RELAY_SECRET="test-only")
        config = {"telegram": {"require_mention": True}}
        with (patch.dict(os.environ, env),
              patch.object(urllib.request, "_opener", None),
              patch.object(relay, "_load_cfg", return_value=config),
              patch.object(relay, "_last_provision_problem", None),
              patch("gateway.config_loader.read_yaml_layers", return_value=config),
              patch("hermes_cli.auth.resolve_nous_access_token", return_value="mock.account.token"),
              patch("socket.gethostname", return_value="fixture"),
              patch.object(relay.logger, "warning", side_effect=capture(relay.logger)),
              patch.object(media.logger, "warning", side_effect=capture(media.logger))):
            if case in ("websocket", "signed_websocket"):
                transport = wire.WebSocketRelayTransport(
                    base, "telegram", "fixture", gateway_id=env.get("GATEWAY_RELAY_ID"),
                    upgrade_secret=env.get("GATEWAY_RELAY_SECRET"),
                )
                try:
                    await transport.connect()
                    raise AssertionError("the rejected connection succeeded")
                except (ssl.SSLCertVerificationError, InvalidProxyStatus, InvalidProxyMessage) as exc:
                    result = str(exc)
                finally:
                    await transport.disconnect()
            elif case in ("ambient", "oauth", "provision"):
                result = [relay._self_provision(), relay.relay_provision_problem(),
                          relay.relay_provision_pending()]
            elif case == "policy":
                result = relay.send_relay_policy()
            elif case in ("link_get", "link_post"):
                result = link.relay_link_verb({
                    "action": "request" if case == "link_get" else "status", "platform": "telegram",
                })
            else:
                client = media.RelayMediaClient(base, "fixture", "test-only")
                if case == "download":
                    result = await client.download(base)
                elif case == "upload":
                    path = home / "attachment.txt"
                    path.write_text("fixture")
                    # Keep the retry decisions and warning text. Only skip the clock.
                    with patch.object(media.asyncio, "sleep"):
                        result = await client.upload_with_error(str(path))
                else:
                    raise ValueError(case)
    assert server.attempts > 0, case
    answer = {"result": result, "warnings": warnings, "attempts": server.attempts}
    if proxy_status:
        assert all("authorization" not in req["headers"] for req in server.requests)
        answer["tunnels"] = server.requests
    return answer


async def localize(case):
    event = wire._event_from_wire(case["event"])
    event.media_text_inlined = case.get("flags", [])

    class Client:
        def is_relay_media_url(self, url):
            return url.startswith("https://connector.test/relay/media/")
        async def download_with_name(self, url, suggested_name=None):
            if url in case.get("success", []):
                return "local.tmp", suggested_name or "from-header.txt"
            return None

    await localize_inbound_media(event, lambda: Client() if case["enabled"] else None)
    return project(event)


class LocalServer(http.server.HTTPServer):
    def server_bind(self):
        socketserver.TCPServer.server_bind(self)


def http_case(case):
    """Exercise urllib on local services, including each identity mode."""
    replies = iter(case.get("replies", []))
    calls = []

    class Handler(http.server.BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            self.exchange()

        def do_POST(self):
            self.exchange()

        def exchange(self):
            request = self.rfile.read(int(self.headers.get("content-length", "0")))
            auth_header = self.headers.get("Authorization", "")
            # Store the credential class, never a serialized bearer.
            credential = ("identity" if auth_header == "Bearer " + case.get("token", "mock.account.token")
                          else "upgrade" if auth_header.startswith("Bearer ") else "none")
            calls.append({
                "path": self.path, "method": self.command,
                "credential": credential, "accept": self.headers.get("Accept"),
                "content_type": self.headers.get("Content-Type"), "body": request.decode(),
            })
            status, body, *rest = next(replies, [500, "unexpected request"])
            body = (body if isinstance(body, str) else json.dumps(body)).encode()
            self.send_response_only(status)
            for key, value in (rest[0] if rest else {}).items():
                self.send_header(key, value)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    with LocalServer(("127.0.0.1", 0), Handler) as server:
        thread = threading.Thread(target=server.serve_forever, args=(0.005,), daemon=True)
        thread.start()
        try:
            base = f"http://127.0.0.1:{server.server_address[1]}"
            env = {"GATEWAY_RELAY_URL": base, **case.get("env", {})}
            env = {k: v.replace("{base}", base) for k, v in env.items()}
            cfg = json.loads(json.dumps(case.get("config", {})).replace("{base}", base))
            provider = []
            def resolve():
                provider.append("profile")
                if "profile_error" in case:
                    raise RuntimeError(case["profile_error"])
                return case.get("token", "mock.account.token")

            with (patch.dict(os.environ, env),
                  patch.object(relay, "_load_cfg", return_value=cfg),
                  patch.object(relay, "_last_provision_problem", None),
                  patch("gateway.config_loader.read_yaml_layers", return_value=cfg),
                  patch("hermes_cli.auth.resolve_nous_access_token", side_effect=resolve),
                  patch("socket.gethostname", return_value="fixture"),
                  patch.object(link, "portal_agents_url", return_value="https://portal.nousresearch.com/agents")):
                if case.get("actions") is not None:
                    result = {"links": [link.relay_link_verb(action) for action in case["actions"]]}
                else:
                    result = {
                        "outcome": relay._self_provision(),
                        "problem": relay.relay_provision_problem(),
                        "policy": relay.send_relay_policy(),
                        "pending": relay.relay_provision_pending(),
                        "id": relay.relay_connection_auth()[0],
                        "has_delivery_key": bool(os.getenv("GATEWAY_RELAY_DELIVERY_KEY")),
                        "providers": provider,
                    }
                result["calls"] = calls
                return result
        finally:
            server.shutdown()
            thread.join()


async def actions(case, descriptor):
    calls = []

    class Connector:
        _identities = [("slack", "one"), ("telegram", "two")]
        def descriptor_for_platform(self, platform):
            return dataclasses.replace(descriptor, platform=platform) if platform in ("slack", "telegram") else None
        async def send_outbound(self, action, platform=None):
            calls.append(dict(platform=platform, action=action))
            return {"success": True, "message_id": "sent"}
        send_follow_up = send_outbound
        async def get_chat_info(self, chat):
            calls.append(dict(platform=None, action={"op": "get_chat_info", "chat_id": chat}))
            return {"name": "discussion", "type": "group"}

    adapter = RelayAdapter(PlatformConfig(enabled=True, extra=case.get("extra", {})), descriptor, Connector())
    event = wire._event_from_wire(case["event"])
    adapter._capture_scope(event)
    adapter._stamp_slack_session_thread(event)
    chat, reply = event.source.chat_id, case.get("reply")
    meta = case.get("metadata")
    await adapter.send(chat, "hello", reply_to=reply, metadata=meta)
    await adapter.edit_message(chat, "mid", "new", metadata=meta)
    await adapter.send_typing(chat)
    await adapter.stop_typing(chat)
    await adapter.delete_message(chat, "mid")
    await adapter.get_chat_info(chat)
    await adapter.send_follow_up("agent:main~:relay:42", "slack.status", "ready")
    await adapter.send_for_platform("telegram", "234", "there")
    await adapter.send_for_platform("telegram", "234", "replay", replay=True)
    await adapter.send_image(chat, "https://media.test/image", caption="picture", reply_to=reply)
    return {"thread": event.source.thread_id, "calls": calls}


@contextlib.contextmanager
def connection_log():
    """Capture only Hermes's own transport logger, even with library logging disabled."""
    lines = []

    def writer(level):
        def write(message, *args, **kwargs):
            lines.append(f"{level} {wire.logger.name}: {message % args}")
        return write

    with (patch.object(wire.logger, "debug", writer("DEBUG")),
          patch.object(wire.logger, "info", writer("INFO")),
          patch.object(wire.logger, "warning", writer("WARNING")),
          patch.object(wire.logger, "error", writer("ERROR"))):
        yield lines


async def socket_log(case, descriptor):
    """A real close frame on a loopback socket. Fix only the jitter and skip sleeping."""
    close = asyncio.Event()
    returned = asyncio.Event()
    count = 0

    async def handler(ws):
        nonlocal count
        count += 1
        assert json.loads(await ws.recv())["type"] == "hello"
        if case == "missing":
            await ws.close(4401)
            return
        await ws.send(json.dumps({"type": "descriptor", "descriptor": descriptor}) + "\n")
        if count == 1:
            await close.wait()
            if case == "busy":
                await ws.close(1013, "busy")
            else:
                await ws.close(4401, "expired" if case == "expired" else "")
        elif case == "revoked":
            await ws.close(4401, "revoked")
        else:
            returned.set()
            await ws.wait_closed()

    async with websockets.serve(handler, "127.0.0.1", 0) as server:
        port = server.sockets[0].getsockname()[1]
        auth = {} if case == "missing" else {"gateway_id": "fixture", "upgrade_secret": "test-only"}
        transport = wire.WebSocketRelayTransport(
            f"ws://127.0.0.1:{port}", "telegram", "fixture", reconnect=True, **auth,
        )
        with (connection_log() as lines, patch.object(transport._redial._rng, "uniform", return_value=0.0)):
            try:
                await transport.connect()
                try:
                    await transport.handshake()
                except wire.RelayCredentialsMissing:
                    assert case == "missing"
                else:
                    close.set()
                    if case == "revoked":
                        while not transport._auth_revoked:
                            await asyncio.sleep(0.001)
                    else:
                        await returned.wait()
                return list(lines)
            finally:
                close.set()
                await transport.disconnect()


async def socket_log_at_once(code, descriptor, short=2):
    """Connection `short` ends in the same packet that accepts it, so no word of the gateway is before the end."""
    def framed(kind, payload):
        size = bytes([len(payload)]) if len(payload) < 126 else bytes([126]) + len(payload).to_bytes(2, "big")
        return bytes([0x80 | kind]) + size + payload

    end, count, returned = framed(8, code.to_bytes(2, "big")), 0, asyncio.Event()

    async def handler(reader, writer):
        nonlocal count
        count += 1
        number = count
        head = (await reader.readuntil(b"\r\n\r\n")).decode()
        key = re.search(r"(?i)sec-websocket-key: (\S+)", head)[1]
        accept = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
        answer = ("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                  f"Sec-WebSocket-Accept: {accept}\r\n\r\n").encode()
        writer.write(answer + end if number == short else answer)
        if number != short:
            await reader.read(4096)
            writer.write(framed(1, json.dumps({"type": "descriptor", "descriptor": descriptor}).encode() + b"\n"))
            if number == 1:
                await shaken.wait()
                writer.write(end)
            else:
                returned.set()
        while data := await reader.read(4096):
            if data[0] == 0x88 or number == short:
                if number > 2:
                    writer.write(end)
                break
        writer.close()

    shaken = asyncio.Event()
    async with await asyncio.start_server(handler, "127.0.0.1", 0) as server:
        port = server.sockets[0].getsockname()[1]
        transport = wire.WebSocketRelayTransport(f"ws://127.0.0.1:{port}", "telegram", "fixture", reconnect=True,
                                                 gateway_id="fixture", upgrade_secret="test-only")
        with (connection_log() as lines, patch.object(transport._redial._rng, "uniform", return_value=0.0)):
            try:
                try:
                    await transport.connect()
                except Exception as error:
                    return [*lines, str(error)]
                await transport.handshake()
                shaken.set()
                while not (transport._auth_revoked or returned.is_set()):
                    await asyncio.sleep(0.001)
                await asyncio.sleep(0.2)
                return list(lines)
            finally:
                await transport.disconnect()


async def transport_logs(cases, descriptor):
    logs = {}
    transport = wire.WebSocketRelayTransport("ws://127.0.0.1", "telegram", "fixture")
    with connection_log() as malformed:
        await transport._handle_frame("{broken")
    logs["malformed"] = malformed
    logs["media"] = []
    for event in cases["event"]:
        with connection_log() as media_log:
            wire._event_from_wire(event)
        logs["media"].append(media_log)
    for case in ("missing", "revoked", "expired", "busy"):
        logs[case] = await asyncio.wait_for(socket_log(case, descriptor), 6)
    for case, *how in (("gone at once", 1000, 2), ("revoked at once", 4401, 2), ("gone at the start", 1000, 1)):
        logs[case] = await asyncio.wait_for(socket_log_at_once(how[0], descriptor, how[1]), 6)
    return logs


async def record(source):
    cases = json.loads(source.read_text())
    output = {}
    descriptor = cases["descriptor"][0]
    for kind, inputs in cases.items():
        records = output[kind] = []
        for case in inputs:
            if kind == "compression":
                result = await asyncio.wait_for(compression(case, descriptor), 8)
            elif kind == "disconnect":
                result = await asyncio.wait_for(disconnect(case, descriptor), 8)
            elif kind == "certificates":
                result = await asyncio.wait_for(rejected_connection(case), 15)
            elif kind == "proxies":
                result = await asyncio.wait_for(rejected_connection(*case), 15)
            elif kind == "actions":
                result = await actions(case, CapabilityDescriptor.from_json(json.dumps(cases["descriptor"][1])))
            elif kind == "localize":
                result = await localize(case)
            elif kind == "http":
                result = http_case(case)
            else:
                result = evaluate(kind, case)
            records.append(result)
    output["transport_logs"] = await transport_logs(cases, descriptor)
    print(json.dumps(output, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    operations = parser.add_mutually_exclusive_group()
    operations.add_argument("--generated", action="store_true")
    operations.add_argument("--commands", action="store_true")
    operations.add_argument("--cases", type=Path, default=cases_file)
    args = parser.parse_args()
    if args.generated:
        generated()
    elif args.commands:
        commands()
    else:
        asyncio.run(record(args.cases))
