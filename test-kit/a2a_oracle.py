"""Record Hermes v1.0.8 A2A replies, events, files and callback requests on loopback.

    a2a_oracle.py HERMES crates/channels/hermes/a2a_cases.json

Only the agent, tool registry, owner process, clock and UUID source are simulated.
The Python adapter parses every request and writes each answer to a real socket.
"""
import asyncio
import io
import itertools
import json
import logging
import os
from pathlib import Path
import socket
import sys
import tempfile
import time
from types import SimpleNamespace
from unittest.mock import patch
import uuid

root, inputs = sys.argv[1:]
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(root).resolve()))
temporary = tempfile.TemporaryDirectory()
home = Path(temporary.name)
path = os.environ["PATH"]
os.environ.clear()
os.environ.update(HOME=str(home), TMPDIR=str(home), HERMES_DISABLE_LAZY_INSTALLS="1", HERMES_HOME=str(home / "initial"), PATH=path)
ports = set()


def offline(event, args):
    if event == "socket.getaddrinfo" and args[0] not in ("127.0.0.1", "::1", "localhost", None):
        raise PermissionError("resolver outside the test")
    if event in ("socket.connect", "socket.bind") and args[0].family in (socket.AF_INET, socket.AF_INET6):
        if args[1][0] not in ("127.0.0.1", "::1") or event == "socket.connect" and args[1][1] not in ports:
            raise PermissionError("socket outside the test")


sys.addaudithook(offline)
from gateway.config import PlatformConfig
import gateway.session_a2a
from gateway.platforms.base import ProcessingOutcome
from plugins.platforms.a2a import adapter, protocol, security
from tools.registry import registry

logging.disable(logging.CRITICAL)
fixed = SimpleNamespace(time=lambda: 1767225600.25, monotonic=time.monotonic)
adapter.time = protocol.time = security.time = fixed
protocol.now_iso = lambda: "2026-01-01T00:00:00.250Z"


async def query(port, case, callback):
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    verb = case.get("method", "POST")
    headers = {"Host": "localhost:9900"}
    if verb == "POST":
        headers["Content-Type"] = "application/json"
    if "body" in case:
        body = case["body"].encode()
    elif "rpc" in case:
        body = json.dumps(case["rpc"], ensure_ascii=False).replace("$callback", callback).encode()
    else:
        body = b""
    if body:
        headers["Content-Length"] = str(len(body))
    headers.update(case.get("headers", {}))
    head = f"{verb} {case.get('path', '/')} HTTP/1.1\r\n"
    head += "".join(f"{k}: {v}\r\n" for k, v in headers.items() if v is not None)
    writer.write(head.encode("latin1") + b"\r\n" + body)
    await writer.drain()
    response = await asyncio.wait_for(reader.read(), 12)
    writer.close()
    await writer.wait_closed()
    head, data = response.split(b"\r\n\r\n", 1)
    status, *lines = head.decode("latin1").split("\r\n")
    # Only Date is wall time. Preserve the payload bytes, framing and version.
    header = dict(line.split(": ", 1) for line in lines if not line.lower().startswith("date:"))
    return {"status": status, "headers": header, "body": data.decode()}


async def run_case(case, directory):
    directory.mkdir()
    for name, content in case.get("files", {}).items():
        assert "/" not in name and name.endswith(".jsonl")
        log = directory / "a2a_conversations" / name
        log.parent.mkdir(exist_ok=True)
        log.write_text(content, encoding="utf-8")
    env = {"HERMES_HOME": str(directory), "A2A_PORT": "0", "A2A_AGENT_NAME": "Ada",
           "A2A_REPLY_TIMEOUT": "2", **case.get("env", {})}
    events, forwarded, callbacks = [], [], []
    ids = itertools.count(1)
    protocol.uuid = SimpleNamespace(uuid4=lambda: uuid.UUID(hex=f"{next(ids):012x}4abc8abc0123456789ab"))
    protocol.metrics = protocol.Metrics()

    async def callback(reader, writer):
        head = await reader.readuntil(b"\r\n\r\n")
        line, *fields = head.decode("latin1").strip().split("\r\n")
        headers = {k.lower(): v for k, v in (f.split(": ", 1) for f in fields)}
        body = await reader.readexactly(int(headers["content-length"]))
        callbacks.append({"request": line, "content_type": headers["content-type"],
                          "signature": headers.get("x-a2a-signature"), "body": body.decode()})
        # The caller must only read the status, without following a redirect or consuming the body.
        status = "302 Found" if "/redirect " in line else "200 OK"
        writer.write(f"HTTP/1.1 {status}\r\nLocation: /unexpected\r\nContent-Length: 999999\r\n\r\n".encode())
        await writer.drain()
        writer.close()
        await writer.wait_closed()

    async def handle_message(event):
        src = event.source
        events.append({"id": event.message_id, "text": event.text, "chat_id": src.chat_id,
                       "chat_name": src.chat_name, "chat_type": src.chat_type, "user_id": src.user_id,
                       "user_name": src.user_name, "platform": src.platform.value, "message_type": event.message_type.value})
        await channel.send(src.chat_id, "progress")
        if "outcome" in request:
            event._streamed_final_response = request.get("streamed")
            await channel.on_processing_complete(event, getattr(ProcessingOutcome, request["outcome"]))
        else:
            await channel.send(src.chat_id, request.get("reply", "reply"), metadata={"notify": True})

    async def forward(_home, **kwargs):
        forwarded.append(kwargs)
        if request.get("timeout"):
            raise TimeoutError
        if error := request.get("error"):
            raise ValueError(error)
        return {"outcome": "completed", "result": {"failed": request.get("failed", False),
                                                   "final_response": request.get("reply", "profile reply")}}

    tools = case.get("tools", {})
    with (patch.dict(os.environ, env), patch.object(gateway.session_a2a, "forward_to_owner", forward),
          patch.object(registry, "get_registered_toolset_names", return_value=list(tools)),
          patch.object(registry, "get_tool_names_for_toolset", side_effect=tools.get)):
        channel = adapter.A2AAdapter(PlatformConfig(enabled=True, extra=case.get("extra", {})))
        if case.get("ready", True):
            channel._message_handler = object()
            channel.handle_message = handle_message
        assert channel.host == "127.0.0.1" and channel.port == 0
        assert await channel.connect()
        port = channel._httpd.server_port
        sink = await asyncio.start_server(callback, "127.0.0.1", 0)
        sink_port = sink.sockets[0].getsockname()[1]
        ports.update((port, sink_port))
        responses = []
        try:
            async with sink:
                for request in case["requests"]:
                    responses.append(await query(port, request, f"http://127.0.0.1:{sink_port}"))
        finally:
            await channel.disconnect()
            ports.clear()
    files = {str(f.relative_to(directory)): f.read_text(encoding="utf-8")
             for f in sorted(directory.glob("a2a*.jsonl")) + sorted(directory.glob("a2a_conversations/*.jsonl"))}
    return dict(name=case["name"], responses=responses, events=events, forwarded=forwarded, callbacks=callbacks, files=files)


async def main():
    cases = json.loads(Path(inputs).read_text(encoding="utf-8"))
    results = [await run_case(case, home / str(i)) for i, case in enumerate(cases)]
    print(json.dumps(results, indent=2, ensure_ascii=True))


def rules(case):
    env = {"A2A_PORT": "0", "A2A_AGENT_NAME": "Ada", "A2A_REPLY_TIMEOUT": "2", **case["env"]}
    with patch.dict(os.environ, env):
        channel = adapter.A2AAdapter(PlatformConfig(enabled=True, extra=case["extra"]))
        sec = channel._security_context
        headers = case["headers"]
        who = sec.authenticate(headers.get("Authorization"), "127.0.0.1")
        params = case["params"]
        route = channel._route_for_request(case["path"], params)
        body = protocol.extract_text(params)
        verdict = {
            "host": sec.resolve_bind_host(), "local": sec.localhost_only(),
            "authenticated": who, "trusted": sec.is_trusted_peer(who) if who else None,
            "owner": sec.owner_key(who) if who else None,
            "browser": security.browser_post_refusal(headers),
            "allowed": security.is_loopback_host_header(headers["Host"], channel._public_url),
            "route": route.get("error") or route["agent"]["slug"],
            "turns": protocol.max_pingpong_turns(),
            "timeout": adapter._reply_timeout(),
            "body": body, "framed": security.wrap_inbound(who or "test", body),
            "signature": sec.sign_push_payload(params),
        }
        os.environ.update(case["change"])
        verdict.update({"next_turns": protocol.max_pingpong_turns(),
                        "next_timeout": adapter._reply_timeout(),
                        "still_authenticated": sec.authenticate(headers.get("Authorization"), "127.0.0.1")})
        return verdict


def owner_logs(channel):
    """Check binary logs independently of the JSON-only HTTP fixtures."""
    root = Path(os.environ["HERMES_HOME"]) / "a2a_conversations"
    root.mkdir(parents=True, exist_ok=True)
    cases = []
    owner = b'{"owner": "one", "context_id": "c"}\n'
    message = b'{"role":"user","input_id":"key","text":"hello"}'
    for i, raw in enumerate([
        None, b"", b"\xff", b"{}".ljust(6), b'{"owner": "partial', b'{"owner":7}',
        b'{"owner":"one","context_id":"not-this"}', message, message + b"\n",
        b'{"ts": 0, "text": "owner" ', owner, owner + b"\xff", b"\xff\n" + owner,
        b"\xef\xbb\xbf" + owner + message, b"[]\n1\n" + owner,
        message + b"\n\xef\xbb\xbf" + owner, b'{"owner":"two","context_id":"c"}',
        b'{"owner":null,"context_id":"c"}', b'{"owner":"","context_id":"c"}',
        b'{"role":"user","data":{"owner":"one"}}\n', b'{"input_id":"key"}',
        b'{"owner":"one","context_id":"c"}\n{"owner":"two","context_id":"c"}',
        b'{"role":"user","text":"hello"}\n{"owner": ', b"{",
        message + b'\n{"n":' + b'4' * 4301 + b'}',
        owner + message + b'\n{"n":' + b'4' * 4301 + b'}',
    ]):
        name = f"c{i}"
        if raw is not None:
            raw = raw.replace(b'"c"', json.dumps(name).encode())
        path = root / f"{name}.jsonl"
        if raw is not None:
            path.write_bytes(raw)
        first = channel._claim_context(name, "one", record=True)
        duplicate = None if first else protocol.logged_input(name, "key")
        other = channel._claim_context(name, "two", record=True)
        fresh = adapter.A2AAdapter(PlatformConfig(enabled=True, extra={}))
        restarted = fresh._claim_context(name, "two", record=True)
        cases.append(dict(context=name, before=None if raw is None else raw.hex(),
                          first=first, duplicate=duplicate, other=other,
                          restarted=restarted, after=path.read_bytes().hex()))
    return cases


def history():
    """The conversation readers share their parsing rules with replay checks."""
    folder = home / "history"
    root = folder / "a2a_conversations"
    root.mkdir(parents=True)
    entry = b'{"role":"user","input_id":"sent","text":"hi"}'
    files = {
        "trial.jsonl": (
            b'\xef\xbb\xbf{"owner":"owner","context_id":"trial"}\r\n'
            b'null\n[]\n42\n{"broken"\n' + entry +
            b'\r{"role":"agent","text":"\\ud83d","number":NaN}\n'
            b'{"role":null,"count":18446744073709551616}\n'
        ),
        "default.jsonl": entry,
        "empty.jsonl": b"",
        "other.txt": entry,
        "Z-entry.jsonl": entry + b"\n\xff",
        "a_試.jsonl": b'{"role":"agent","text":"ok"}',
        "oversize.jsonl": entry + b'\n{"integer":' + b"8" * 4301 + b"}",
    }
    for name, raw in files.items():
        (root / name).write_bytes(raw)
    cases = []
    with patch.dict(os.environ, {"HERMES_HOME": str(folder)}):
        for key in ("missing", "empty", "trial", "", ".", "a_/試!", "Z-entry", "oversize"):
            for limit in ([0, 1, 2, 3, 50, -1, -4] if key == "trial" else [50]):
                rows = protocol.load_conversation(key, limit)
                cases.append(dict(key=key, limit=limit, rows=[json.dumps(row) for row in rows],
                                  seen=protocol.logged_input(key, "sent")))
        return dict(files={name: raw.hex() for name, raw in files.items()},
                    names=protocol.list_conversations(), cases=cases)


def store_rules(channel):
    clock = fixed.time()
    rate, turns = protocol.RateLimiter(), protocol.TurnTracker()
    hits = []
    with patch.dict(os.environ, {"A2A_RATE_LIMIT": "2"}):
        for delta, identity in [(0, "a"), (0, "a"), (0, "a"), (1, "b"), (60, "a"),
                                (60.25, "a"), (60.25, "a"), (60.25, "a"),
                                (3600, "b"), (3660.25, "a"), (7260.5, "a")]:
            fixed.time = lambda: clock + delta
            hits.append([delta, identity, rate.allow(identity), turns.track(identity)])
    fixed.time = lambda: clock

    tasks = protocol.TaskStore()
    for tid in ("active", "stale", "complete", "open"):
        tasks.create(tid, "chat", "one")
    watchers = [tasks.watch("complete"), tasks.watch("complete")]
    second_peer = tasks.watch("complete", owner="two")
    success = tasks.complete("complete", protocol.STATE_COMPLETED, "one") is not None
    twice = tasks.complete("complete", protocol.STATE_FAILED, "two") is not None
    watchers.append(tasks.watch("complete"))
    tasks.complete("open", protocol.STATE_INPUT_REQUIRED, "clarify")
    future = tasks.watch("open")
    pending = not future.done()
    fixed.time = lambda: clock + 300
    boundary = tasks.fail_orphans(300, exclude={"active"})
    fixed.time = lambda: clock + 300.5
    expired = tasks.fail_orphans(300, exclude={"active"})
    released = tasks.fail_orphans(300)
    fixed.time = lambda: clock
    for i in range(503):
        tasks.create(str(i), "chat", "one")
        if i != 1:
            tasks.complete(str(i), protocol.STATE_COMPLETED)
    page, token, count = tasks.list(page_size=7, offset=495, with_total=True)
    seen = channel._note_forwarded_input
    retries = [seen("first"), seen("second"), seen("first")]
    for i in range(999):
        seen(str(i))
    retries += [seen("first"), seen("second")]
    channel._forget_forwarded_input("first")
    retries.append(seen("first"))
    return dict(hits=hits, completions=[success, twice], watched=[w.result() for w in watchers],
                scoped=second_peer is None, pending=pending, orphan=future.result(),
                boundary=boundary, expired=expired, released=released, retries=retries,
                page=[r["task_id"] for r in page], token=token, count=count)


async def pending_replies(channel):
    futures = [channel._add_pending(str(i), context) for i, context in enumerate(
        ["a", "a", "b", "a", "d", "d", "e", "f"])]
    async def send(name, text, notify=None):
        result = await channel.send(name, text, metadata={"notify": notify})
        return result.message_id

    ids = [await send("a", "progress"), await send("a", "draft", False),
           await send("b", "third", True), await send("a", "first", True)]
    done = [f.done() for f in futures]
    for i, outcome in [(0, "FAILURE"), (3, "SUCCESS"), (4, "FAILURE"), (5, "CANCELLED")]:
        event = SimpleNamespace(message_id=str(i), _streamed_final_response="streamed")
        await channel.on_processing_complete(event, getattr(ProcessingOutcome, outcome))
    ids += [await send("a", "second", True), await send("other", "missing", True)]
    await channel.disconnect()
    return dict(ids=ids, done=done, replies=[f.result() for f in futures])


def authorities():
    # The authorization check in test_inbound_auth_hardening also exercises a
    # header ending with an undecodable byte. Keep that input as bytes.
    checks = []
    client, server = ("127.0.0.1", 8080), ("127.0.0.1", 9000)
    for common, named in [("shared", "one:unique"), ("shared", ""), ("", "broken")]:
        env = {"A2A_BEARER_TOKEN": common, "A2A_PEER_TOKENS": named}
        with patch.dict(os.environ, env):
            sec = security.A2ASecurityContext.capture()
            for raw in [b"Bearer shared", b"Bearer sharedx", b"Bearer unique", b"Bearer ",
                        b"Bearer t\xc3\xb6k\xff", b"", b"BEARER \t shared "]:
                identity = sec.authenticate(raw.decode("utf-8", "surrogateescape"), client[0])
                checks.append(dict(env=env, header=raw.hex(), identity=identity))

    tables = []
    for name, local, remote in [
        ("v4", client, server),
        ("v6", ("::1", 8080), ("::1", 9000)),
        ("mapped", ("::ffff:127.0.0.1", 8080), ("::ffff:127.0.0.1", 9000)),
    ]:
        def endpoint(addr):
            data = socket.inet_pton(socket.AF_INET if name == "v4" else socket.AF_INET6, addr[0])
            words = (data[i:i+4] for i in range(0, len(data), 4))
            return "".join(f"{int.from_bytes(x, sys.byteorder):08X}" for x in words) + f":{addr[1]:04X}"

        for uid, inode in [(0, 10), (1001, 10), (1002, 12), (0, 0)]:
            row = f"0: {endpoint(local)} {endpoint(remote)} 01 0:0 0:0 0 {uid} 0 {inode}"
            table = "header\nmalformed\n" + row + "\n"
            with (patch("builtins.open", side_effect=lambda *a, **kw: io.StringIO(table)),
                  patch.object(os, "getuid", return_value=1001)):
                found = security.loopback_peer_uid(local, remote)
                refused = security.other_user_refusal(local, remote)
            tables.append(dict(local=local, remote=remote, table=table, uid=found, refused=refused))
    return dict(credentials=checks, owners=tables)


def waiting(channel):
    """Drive the real wait loop with a future that spends its timeout."""
    start = fixed.time()
    outcomes = {}
    for mode in ("closed", "stream", "plain"):
        ticks = []
        handler = SimpleNamespace(wfile=io.BytesIO())
        if mode == "closed":
            handler.wfile.close()

        def result(timeout):
            ticks.append(timeout)
            now = fixed.time() + timeout
            fixed.time = lambda: now
            raise TimeoutError

        keepalive = None if mode == "plain" else channel._keepalive(handler)
        pending = {"future": SimpleNamespace(result=result), "started": start}
        with patch.dict(os.environ, {"A2A_REPLY_TIMEOUT": "6"}):
            reply = channel._await_reply(pending, keepalive)
        data = "" if mode == "closed" else handler.wfile.getvalue().decode()
        outcomes[mode] = dict(ticks=ticks, reply=reply, data=data)
        fixed.time = lambda: start
    return outcomes


async def negative_lengths():
    """Run the pinned request-length test's two raw POSTs on an isolated listener."""
    from tests.plugins.test_a2a_request_length import _raw_post, _send_body

    seen = []

    async def dispatch(event):
        seen.append(event)
        await channel.send(event.source.chat_id, "ok", metadata={"notify": True})

    with patch.object(protocol, "uuid", SimpleNamespace(uuid4=lambda: uuid.UUID(int=1))):
        body = json.dumps(_send_body("hello"))
    cases = []
    # Match the synthetic Authorization header in the upstream _raw_post helper.
    with patch.dict(os.environ, A2A_BEARER_TOKEN="topsecret", A2A_HOST="127.0.0.1"):
        channel = adapter.A2AAdapter(PlatformConfig(enabled=True, extra={}))
        channel._message_handler = object()
        channel.handle_message = dispatch
        assert channel.port == 0 and await channel.connect()
        port = channel._httpd.server_port
        ports.add(port)
        try:
            for padding in (0, adapter._MAX_BODY + 1):
                payload = body.encode() + b" " * padding
                status = await asyncio.to_thread(_raw_post, port, payload, "-1")
                # Closing without draining the body may reset the socket before
                # the HTTP 400 arrives. Hermes permits either, never a timeout.
                assert status in (400, None)
                cases.append(dict(padding=padding, rejected=status in (400, None)))
        finally:
            await channel.disconnect()
            ports.remove(port)
    assert not seen
    return dict(body=body, cases=cases, dispatches=len(seen))


async def lifecycle():
    with patch.dict(os.environ, {"HERMES_HOME": str(home / "state"), "A2A_PORT": "0"}):
        channel = adapter.A2AAdapter(PlatformConfig(enabled=True, extra={}))
        with socket.socket() as busy:
            busy.bind(("127.0.0.1", 0))
            busy.listen(1)
            channel.port = busy.getsockname()[1]
            assert not await channel.connect()
            failure = [channel.fatal_error_code, channel.fatal_error_message, channel.fatal_error_retryable]
        print(json.dumps(dict(owners=owner_logs(channel), store=store_rules(channel), waits=waiting(channel),
                              bind=failure, authorities=authorities(),
                              pending=await pending_replies(channel), history=history(),
                              negative_lengths=await negative_lengths()),
                         ensure_ascii=True, indent=2))


if inputs == "lifecycle":
    asyncio.run(lifecycle())
elif inputs == "serve":
    for line in sys.stdin:
        print(json.dumps(rules(json.loads(line)), ensure_ascii=True), flush=True)
else:
    asyncio.run(main())
