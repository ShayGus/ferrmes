"""Records Hermes v1.0.8 WhatsApp answers. Requires Python 3.14 and Node 22.15+.

    python whatsapp_oracle.py HERMES CASES NODE_MODULES
    python whatsapp_oracle.py --generated

Use the test environment in README.md. Install the reference bridge dependencies
in a temporary working directory with npm ci --ignore-scripts. Only the test
kit runs Node. The Rust adapter and cargo test do not use it. The separate
whatsapp_conversion_cases.json fixture also needs ffmpeg with MP4 and Opus.
The generated comparison accepts JSON lines and runs only Python.
"""

import asyncio
import base64
import contextlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import socket
import sys
import tempfile
from unittest.mock import patch

from channel_logs import recorded_log

generated = sys.argv[1:] == ["--generated"]
if generated:
    hermes = Path(__file__).resolve().parent / "hermes"
else:
    hermes, cases, modules = map(lambda name: Path(name).resolve(), sys.argv[1:])
    data = json.loads(cases.read_text())
    node = shutil.which("node")
    assert node, "Need Node.js to record the reference bridge"
sys.dont_write_bytecode = True
sys.path.insert(0, str(hermes))
scratch = Path(__file__).resolve().parents[1] / "target" / "channel-kit" / "tmp"
scratch.mkdir(parents=True, mode=0o700, exist_ok=True)
home_dir = tempfile.TemporaryDirectory(prefix="whatsapp-", dir=scratch)
home = Path(home_dir.name)
path = os.environ["PATH"]
os.environ.clear()
os.environ.update(
    HOME=str(home), HERMES_HOME=str(home), TMPDIR=str(home), PATH=path,
    HERMES_DISABLE_LAZY_INSTALLS="1", UV_OFFLINE="1", HERMES_DISABLE_AUTO_UPDATE="1",
    PIP_DISABLE_PIP_VERSION_CHECK="1", PYTHONDONTWRITEBYTECODE="1",
)
session = home / "platforms/whatsapp/session"
session.mkdir(parents=True)

def no_network(name, args):
    if name == "socket.getaddrinfo" or (
        name == "socket.connect" and args[0].family in (socket.AF_INET, socket.AF_INET6)
        and args[1][0] != "127.0.0.1"
    ):
        raise PermissionError("Non-local connection during WhatsApp recording")

sys.addaudithook(no_network)

import aiohttp
from gateway.config import PlatformConfig
from gateway.platforms.whatsapp_common import whatsapp_web_version
from gateway.whatsapp_identity import expand_whatsapp_aliases, to_whatsapp_jid
from plugins.platforms.whatsapp import adapter as wa
from hermes_cli import main_platform_setup as setup


def wizard(case):
    """Run only the local setup decisions. Do not start a pairing attempt."""
    env = dict(case.get("variables", {}))
    inputs = iter(case["replies"])

    def reply(prompt):
        print(prompt, end="")
        try:
            return next(inputs)
        except StopIteration:
            raise EOFError from None

    with (contextlib.redirect_stdout(io.StringIO()) as output,
          patch("builtins.input", reply), patch.object(setup, "line_input", reply)):
        mode = setup._whatsapp_choose_mode(env.get, env.__setitem__)
        if mode:
            print()
            if env.get("WHATSAPP_ENABLED", "").lower() == "true":
                print("✓ WhatsApp is already enabled")
            setup._whatsapp_allowed_users(mode, env.get, env.__setitem__)
            setup._whatsapp_warn_customer_facing(mode, env.get)
    return {"output": output.getvalue(), "mode": mode, "variables": env}


def profile(settings):
    for key in set(os.environ):
        if key.startswith(("WHATSAPP_", "GATEWAY_")):
            del os.environ[key]
    os.environ.update(settings.get("variables", {}))
    return wa.WhatsAppAdapter(PlatformConfig(extra=settings.get("extra", {})))


async def group_mentions(case):
    """Keep one adapter while the profile's mention settings change."""
    received = []
    with recorded_log("gateway.platforms.whatsapp_common") as lines:
        adapter = profile(case)
        for step in case["steps"]:
            for name, value in step.get("update", {}).items():
                if value is None:
                    os.environ.pop(name, None)
                else:
                    os.environ[name] = value
            event = await adapter._build_message_event(step["message"])
            received.append(event.text if event else None)
    return {"log": lines, "received": received}


def recorded(value):
    """Names of random cache files and of the temporary profile change each time."""
    raw = json.dumps(value, ensure_ascii=False).replace(str(home), "$HOME")
    raw = re.sub(r'/(doc|img|vid|aud|sticker)_[0-9a-f]{12}(?=[_.])', r'/\1_ID', raw)
    return json.loads(raw)


def answer(function, value):
    try:
        return function(value)
    except ValueError as error:
        return {"error": str(error)}


def comparisons():
    with contextlib.redirect_stdout(io.StringIO()):
        adapter = profile({})
    functions = {
        "format": adapter.format_message,
        "target": to_whatsapp_jid,
        "version": whatsapp_web_version,
    }
    for line in sys.stdin:
        key, value = json.loads(line)
        print(json.dumps(answer(functions[key], value)), flush=True)


async def message(adapter, raw):
    result = await adapter._build_message_event(raw)
    if not result:
        return None
    source = result.source
    return {
        "text": result.text, "kind": result.message_type.value,
        "chat_id": source.chat_id, "chat_name": source.chat_name, "chat_kind": source.chat_type,
        "user_id": source.user_id, "user_name": source.user_name,
        "id": result.message_id, "source_id": source.message_id,
        "attachments": list(zip(result.media_urls, result.media_types)),
        "inlined": result.media_text_inlined,
        "reply": [result.reply_to_message_id, result.reply_to_text, result.reply_to_author_id, result.reply_to_is_own_message],
        "metadata": result.metadata, "reply_expected": result.reply_expected,
    }


async def startup_output(process, marker):
    while True:
        line = await asyncio.wait_for(process.stdout.readline(), 15)
        if not line:
            raise RuntimeError(f"Reference bridge terminated before {marker!r}")
        if line.strip() == marker:
            return


async def commands(bridge, steps, adapter):
    operations = bridge / "operations.jsonl"
    operations.write_text("")
    overrides = adapter._bridge_env()
    env = {key: value for key, value in overrides.items() if key.startswith(("WHATSAPP_", "HERMES_"))}
    env.update(HOME=str(home), TMPDIR=str(home), PATH=path, HERMES_DISABLE_LAZY_INSTALLS="1",
               HERMES_WHATSAPP_BRIDGE_TOKEN="synthetic-bridge-token", WHATSAPP_WEB_VERSION="2.3000.1")
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]

    process = await asyncio.create_subprocess_exec(
        node, "--import", "./whatsapp_oracle.mjs", "bridge.js", "--port", str(port),
        "--session", str(session), env=env, cwd=bridge,
        stdin=asyncio.subprocess.PIPE, stdout=asyncio.subprocess.PIPE,
    )
    result = []
    try:
        await startup_output(process, b"READY")
        async with aiohttp.ClientSession() as client:
            for step in steps:
                if "event" in step:
                    process.stdin.write((json.dumps(step) + "\n").encode())
                    await process.stdin.drain()
                    await startup_output(process, b"RECORDED")
                    continue
                headers = step.get("headers", {"Authorization": "Bearer synthetic-bridge-token"})
                body = step.get("body")
                if body is not None:
                    body = json.loads(json.dumps(body).replace("$HOME", str(home)))
                async with client.request(
                    "POST" if body is not None else "GET",
                    f"http://127.0.0.1:{port}" + step["route"],
                    headers=headers, json=body, allow_redirects=False,
                ) as response:
                    content = await response.json()
                    if response.status == 200 and step["route"] == "/health":
                        # Uptime depends on when we read the response. Each bridge hashes its own code.
                        assert content.pop("uptime") >= 0
                        assert re.fullmatch("[0-9a-f]{16}", content.pop("scriptHash"))
                    reply = {"status": response.status, "body": content}
                    if response.status == 200 and step["route"] == "/messages":
                        reply["events"] = [await message(adapter, item) for item in content if not item.get("event")]
                    result.append(reply)
    finally:
        if process.returncode is None:
            process.terminate()
        await process.wait()
    return {"answers": result, "operations": [json.loads(line) for line in operations.read_text().splitlines()]}


def pins():
    from gateway.platforms.whatsapp_common import web_version_from_config
    root = home / "versions"
    root.mkdir()
    managed = home / "managed"
    managed.mkdir()

    def record(doc):
        (root / "config.yaml").write_text(json.dumps(doc))
        return web_version_from_config(root)

    sites = data["pin_sites"]

    def document(mask):
        doc = {}
        for index, site in enumerate(sites):
            if (1 << index) & mask:
                target = doc
                for step in site.split("."):
                    target = target.setdefault(step, {})
                target["web_version"] = "2.3000." + str(index+1)
        return doc

    versions = [record(document(mask)) for mask in range(1 << len(sites))]
    (managed / "config.yaml").write_text(json.dumps({"whatsapp": {"web_version": "2.3000.111"}}))
    with patch.dict(os.environ, {"HERMES_MANAGED_DIR": str(managed)}):
        overlays = [record(document(1 << i)) for i in range(len(sites))]
    (root / "gateway.json").write_text(json.dumps({
        "platforms": {"whatsapp": {"enabled": True, "extra": {"web_version": "2.3000.333"}}},
    }))
    legacy = [record({}), record({"whatsapp": {"web_version": "2.3000.444"},
                                    "platforms": {"telegram": {"extra": None}}})]
    return {"versions": versions, "overlays": overlays, "legacy": legacy}


def profile_pin(case):
    """Read a synthetic profile, including diagnostics before the repair prompt."""
    from gateway.platforms.whatsapp_common import web_version_from_config

    with tempfile.TemporaryDirectory(dir=home) as tmp:
        root = Path(tmp)
        managed = root / "managed"
        managed.mkdir()
        for name, contents in case["files"].items():
            path = root / name
            if contents is None:  # A directory at a file path gives a reproducible I/O error.
                path.mkdir()
            else:
                path.write_text(contents)
        env = {"HERMES_MANAGED_DIR": str(managed), **case.get("variables", {})}
        with patch.dict(os.environ, env), recorded_log("") as lines:
            raw = web_version_from_config(root)
            version = answer(whatsapp_web_version, raw)
        return {"raw": raw, "version": version, "log": [line.replace(tmp, "$HOME") for line in lines]}


async def batches(case):
    from gateway.platforms.helpers import hash_for_log
    adapter = profile(case)
    try:
        for raw in case["messages"]:
            event = await adapter._build_message_event(raw)
            assert event
            adapter._enqueue_text_event(event)
        return [
            {
                "key": key, "digest": hash_for_log(key),
                "messageId": event.message_id, "text": event.text,
                "sender": event.source.user_id,
                "seconds": adapter._text_batch_delay_for(event),
            }
            for key, event in adapter._pending_text_batches.items()
        ]
    finally:
        tasks = list(adapter._pending_text_batch_tasks.values())
        for task in tasks:
            task.cancel()
        await asyncio.gather(*tasks, return_exceptions=True)


async def bridge_helper(bridge, name, value):
    program = """
import * as fixture from './whatsapp_oracle.mjs';
console.log(JSON.stringify(await fixture[process.argv[1]](JSON.parse(process.argv[2]))));
"""
    process = await asyncio.create_subprocess_exec(
        node, "--input-type=module", "-e", program, name, json.dumps(value),
        cwd=bridge, stdout=asyncio.subprocess.PIPE,
    )
    stdout, _ = await process.communicate()
    assert process.returncode == 0
    return json.loads(stdout)


async def health(bridge, adapter):
    output = []
    for snapshot in await bridge_helper(bridge, "health", data["health"]):
        adapter._apply_session_health(snapshot)
        output.append({"snapshot": snapshot, "degraded": adapter._session_desync_message})
    return output


async def standalone(case):
    """Observe every request made by the real standalone sender to a private HTTP fixture."""
    from aiohttp import web
    token = "synthetic-bridge-token"
    reply = case.get("reply")
    calls = []
    counter = 0

    async def handler(request):
        nonlocal counter
        auth = request.headers.get("Authorization")
        calls.append([request.method, request.path, bool(auth), await request.json() if request.can_read_body else None])
        if request.path == "/auth-proof":
            assert not auth
            challenge = request.headers["X-Hermes-Bridge-Challenge"]
            if reply == "malformed":
                return web.Response(text="not JSON")
            expected = "wrong" if reply == "bad_proof" else token
            return web.json_response({"authProof": wa._bridge_auth_proof(expected, challenge)})
        assert auth == "Bearer " + token
        if request.path == "/health":
            if reply == "unhealthy":
                return web.json_response({}, status=503)
            status = {}
            if reply != "no_session":
                status["session"] = str(home / "foreign" if reply == "foreign" else session)
            if reply != "no_mentions":
                status["capabilities"] = {"outboundMentions": True}
            return web.json_response(status)
        if reply == "send_error":
            return web.Response(text="fixture error", status=409)
        counter += 1
        return web.json_response({"messageId": "OUT" + str(counter)})

    app = web.Application()
    app.router.add_route("*", "/{rest:.*}", handler)
    runner = web.AppRunner(app)
    await runner.setup()
    try:
        site = web.TCPSite(runner, "127.0.0.1", 0)
        await site.start()
        port = runner.addresses[0][1]
        record = session.parent / "bridge_port"
        record.write_text(str(port))
        key = session / ".bridge-token"
        if reply == "no_token":
            key.unlink(missing_ok=True)
        else:
            key.write_text("\ufeff" + token + "\n")
        config = PlatformConfig(extra={} if case.get("persisted") else {"bridge_port": port})
        result = await wa._standalone_send(
            config, "+1 (555) 000-0002", case["message"],
            media_files=[(str(home / name), voice) for name, voice in case.get("media", [])],
            force_document=case.get("force_document", False),
            caption=case.get("caption"), mentions=case.get("mentions"),
        )
        if "error" in result:
            result = {"error": result["error"].replace(f"port {port}", "port $PORT")}
        return {"result": result, "calls": calls}
    finally:
        await runner.cleanup()


async def conversions(bridge, fixtures):
    """Ignore encoder-specific stream ids. Keep container and codec evidence."""
    steps = []
    for fixture in fixtures:
        (home / fixture["name"]).write_bytes(base64.b64decode(fixture["bytes"]))
        steps.append({"route": "/send-media", "body": fixture["body"]})
    result = await commands(bridge, steps, profile({}))
    payloads = [row["payload"] for row in result["operations"]]
    for fixture, payload in zip(fixtures, payloads, strict=True):
        if fixture["mode"] == "opus":
            audio = bytes(payload["audio"]["data"])
            assert audio.startswith(b"OggS") and b"OpusHead" in audio
            payload["audio"] = "OggS/OpusHead"
        if fixture["mode"] == "mp4":
            video = bytes(payload["video"]["data"])
            assert video[4:8] == b"ftyp" and 0 < video.index(b"moov") < video.index(b"mdat")
            payload["video"] = "ftyp/moov/mdat"
    return result


async def certificate_failures(bridge, cases):
    """Baileys' version, WebSocket and upload errors from rejected TLS peers."""
    import channel_tls

    program = Path(__file__).with_name("whatsapp_certificates.mjs")
    shutil.copyfile(program, bridge / program.name)
    output = {}
    for case in cases:
        trust = home / f"{case}.pem"
        context = channel_tls.test_context(case, trust)
        with channel_tls.rejecting_server(context=context) as peer:
            process = await asyncio.create_subprocess_exec(
                node, program.name, str(peer.port), cwd=bridge,
                env={**os.environ, "NODE_EXTRA_CA_CERTS": str(trust)},
                stdout=asyncio.subprocess.PIPE,
            )
            try:
                stdout, _ = await asyncio.wait_for(process.communicate(), 15)
            finally:
                if process.returncode is None:
                    process.kill()
                    await process.wait()
            assert process.returncode == 0
            output[case] = json.loads(stdout)
        assert peer.attempts == 4, (case, peer.attempts)
    return output


async def run():
    source = hermes / "scripts/whatsapp-bridge"
    bridge = home / "bridge"
    bridge.mkdir()
    for filename in [*source.glob("*.js"), source / "package.json", Path(__file__).with_suffix(".mjs")]:
        shutil.copyfile(filename, bridge / filename.name)
    (bridge / "node_modules").symlink_to(modules, target_is_directory=True)
    wa.WhatsAppAdapter._DEFAULT_BRIDGE_DIR = bridge
    if "web_builds" in data:
        output = await bridge_helper(bridge, "versions", data["web_builds"])
        if "certificates" in data:
            output["certificates"] = await certificate_failures(bridge, data["certificates"])
        return output
    if "conversions" in data:
        return await conversions(bridge, data["conversions"])
    for key, value in data["mappings"].items():
        (session / f"lid-mapping-{key}.json").write_text(json.dumps(value))
    for name, contents in data["files"].items():
        target = home / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(contents)
    adapter = profile({})
    answers = {
        "setup": [wizard(case) for case in data["setup"]],
        "format": [adapter.format_message(s) for s in data["format"]],
        "targets": [to_whatsapp_jid(s) for s in data["targets"]],
        "aliases": [sorted(expand_whatsapp_aliases(s, home)) for s in data["aliases"]],
        "versions": [answer(whatsapp_web_version, v) for v in data["versions"]],
        "settings": [], "inbound": [], "bridge": [],
    }
    for case in data["settings"]:
        adapter = profile(case)
        env = adapter._bridge_env()
        answers["settings"].append({
            "adapter_prefix": adapter._effective_reply_prefix(), "limit": adapter._outgoing_chunk_limit(),
            "bridge_prefix": env.get("WHATSAPP_REPLY_PREFIX", adapter.DEFAULT_REPLY_PREFIX).replace("\\n", "\n"),
            "dm": adapter._dm_policy, "group": adapter._group_policy, "allowed": sorted(adapter._allow_from),
            "groups": sorted(adapter._group_allow_from), "receipts": adapter._send_read_receipts,
            "mention": adapter._whatsapp_require_mention(),
            "delay": adapter._text_batch_delay_seconds, "split_delay": adapter._text_batch_split_delay_seconds,
        })
    for scenario in data["inbound"]:
        adapter = profile(scenario)
        messages = json.loads(json.dumps(scenario["messages"]).replace("$HOME", str(home)))
        answers["inbound"].append([await message(adapter, raw) for raw in messages])
    for scenario in data["bridge"]:
        adapter = profile(scenario)
        answers["bridge"].append(await commands(bridge, scenario["steps"], adapter))
    answers["health"] = await health(bridge, profile({}))
    answers["batch"] = [await batches(case) for case in data["batch"]]
    answers["standalone"] = [await standalone(case) for case in data["standalone"]]
    answers["extensions"] = [wa._bridge_media_type("file." + ext, False, False) for ext in data["extensions"]]
    answers["pins"] = pins()
    answers["group_mentions"] = [await group_mentions(case) for case in data["group_mentions"]]
    answers["profile_pins"] = [profile_pin(case) for case in data["profile_pins"]]
    return recorded(answers)


if __name__ == "__main__":
    with home_dir:
        if generated:
            comparisons()
        else:
            with contextlib.redirect_stdout(io.StringIO()):
                output = asyncio.run(run())
            print(json.dumps(output, indent=2, ensure_ascii=True))
