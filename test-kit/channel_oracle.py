"""Asks the channels of Hermes v1.0.8 what is right for the Rust package `ferrmes-channels`.

    channel_oracle.py HERMES base CASES       calls the functions that all channels share
    channel_oracle.py HERMES sms SCENARIOS    runs the SMS channel against a false Twilio server
    channel_oracle.py HERMES whatsapp_cloud SCENARIOS    runs the channel of WhatsApp Business against a false Graph API
    channel_oracle.py HERMES retry CASES      sends a message when the first tries fail
    channel_oracle.py HERMES notices          prints the texts that a channel sends by itself, in each language

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME and TMPDIR set to empty folders. Nothing here talks to a real server.

The answers are JSON. {"raised": TEXT} stands in place of an answer when Hermes raises an error.
"""

import asyncio
import hashlib
import hmac
import json
import logging
import os
import re
import socket
import sys
import tempfile
import urllib.request
from http import HTTPStatus
from ipaddress import ip_address
from pathlib import Path

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)
# A proxy or a login in the environment of this computer would change the answers, and take a request away.
for name in set(os.environ) - {"HERMES_HOME", "PATH", "TMPDIR"}:
    del os.environ[name]
os.environ["HOME"] = os.environ["HERMES_HOME"]
os.environ.setdefault("TMPDIR", os.environ["HERMES_HOME"])
os.environ["HERMES_DISABLE_LAZY_INSTALLS"] = "1"

# On macOS, Python also asks the settings of the computer.
urllib.request.getproxies = urllib.request.getproxies_environment
urllib.request.proxy_bypass = urllib.request.proxy_bypass_environment

import aiohttp
from aiohttp import web

from agent import i18n
from gateway.config import PlatformConfig
from gateway.platform_registry import platform_registry
from gateway.platforms import base, base_log_safety, helpers
from hermes_cli.plugins import discover_plugins

# The names of the texts that the shared code of the channels sends.
NOTICES = (
    "gateway.notify.media_kind.audio gateway.notify.media_kind.video gateway.notify.media_kind.file "
    "gateway.notify.media_kind.image gateway.notify.media_delivery_failed "
    "gateway.notify.media_delivery_failed_with_name gateway.notify.delivery_failed_retry "
    "gateway.notify.plain_fallback_prefix gateway.clarify.question gateway.clarify.option_line "
    "gateway.clarify.hint_single gateway.clarify.hint_multi "
    "platform.email.image_line platform.email.standalone_subject "
    "platform.whatsapp.clarify_other_title platform.whatsapp.clarify_other_description "
    "platform.whatsapp.clarify_list_button platform.whatsapp.clarify_list_section "
    "platform.whatsapp.clarify_type_answer platform.whatsapp.approve_button platform.whatsapp.deny_button "
    "platform.whatsapp.approved platform.whatsapp.denied platform.whatsapp.approval_expired "
    "platform.whatsapp.slash_confirm_once platform.whatsapp.slash_confirm_always "
    "platform.whatsapp.slash_confirm_cancel"
).split()
# Hermes gives this name to the module of the SMS channel when it loads the plugin.
SMS_LOG = "hermes_plugins.platforms__sms.adapter"
CLOUD_LOG = "hermes_plugins.platforms__whatsapp_cloud.adapter"
OWN_LOGS = (SMS_LOG, CLOUD_LOG, "gateway.platforms", "aiohttp")
OWN_COMPUTER = ("127.0.0.1", "0.0.0.0", "::1", "localhost", "192.0.2.1", "", None)
TEST_NAMES = {"one.test": ["127.0.0.1"], "two.test": ["127.0.0.1", "127.0.0.2"]}
KEPT_HEADERS = ("accept", "accept-encoding", "authorization", "content-type", "proxy-authorization", "user-agent")
TIME_OF_REQUEST = re.compile(r"\[\d\d/\w{3}/\d{4}:\d\d:\d\d:\d\d [+-]\d{4}\]")


class Log(logging.Handler):
    """Keeps each line that a channel writes to the log of Hermes."""

    def __init__(self):
        super().__init__()
        self.lines = []

    def emit(self, record):
        if record.name.startswith(OWN_LOGS):
            message = TIME_OF_REQUEST.sub("[TIME]", record.getMessage())
            if record.exc_info:
                # The last line of the Python stack. The others name the files of Hermes.
                message += f"\n{record.exc_info[0].__name__}: {record.exc_info[1]}"
            self.lines.append(f"{record.levelname} {record.name}: {message}")


def stay_on_this_computer():
    """Some DNS servers have an answer for each name. So no name is looked up, and no request can leave."""
    look_up = socket.getaddrinfo

    def look_up_here(host, *arguments, **options):
        if host in TEST_NAMES:
            return [found for address in TEST_NAMES[host] for found in look_up(address, *arguments, **options)]
        if host not in OWN_COMPUTER:
            raise socket.gaierror(socket.EAI_NONAME, "Name or service not known")
        return look_up(host, *arguments, **options)

    def loopback_only(event, args):
        if event == "socket.connect" and args[0].family in (socket.AF_INET, socket.AF_INET6):
            if not ip_address(args[1][0]).is_loopback:
                raise PermissionError("non-loopback connection")

    sys.addaudithook(loopback_only)
    socket.getaddrinfo = look_up_here


def start_log():
    log = Log()
    logging.basicConfig(handlers=[log], level=logging.NOTSET, force=True)
    return log


def result(sent):
    """A SendResult, without the values that say nothing."""
    values = {name: getattr(sent, name) for name in ("success", "message_id", "error", "raw_response", "retryable", "retry_after")}
    return {name: value for name, value in values.items() if value is not None and (name, value) != ("retryable", False)}


# The functions that all channels share.


def units(name):
    return base.utf16_len if name == "utf16" else None


def cached(cache, data, **options):
    """Writes one file, and says what is on the disk."""
    before = {path for path in Path(os.environ["HERMES_HOME"]).rglob("*") if path.is_file()}
    media = cache(data, **options)
    if media is None:
        return None
    path = Path(media if isinstance(media, str) else media.path)
    assert path not in before
    name = re.sub(r"_[0-9a-f]{12}(?=[._])", "_RANDOM", path.name)
    folder = path.parent
    answer = {
        "path": str(folder.relative_to(os.environ["HERMES_HOME"]) / name), "bytes": path.read_bytes().hex(),
        "rights": f"{path.stat().st_mode & 0o777:o}", "folder_rights": f"{folder.stat().st_mode & 0o777:o}",
    }
    if not isinstance(media, str):
        answer |= {"media_type": media.media_type, "kind": media.kind, "display_name": media.display_name}
    return answer


def cache_media(data, filename="", mime_type="", default_kind=None):
    return cached(base.cache_media_bytes, bytes.fromhex(data), filename=filename, mime_type=mime_type, default_kind=default_kind)


CACHES = {
    "image": base.cache_image_from_bytes, "audio": base.cache_audio_from_bytes, "video": base.cache_video_from_bytes,
}


def seen(size, ttl, steps):
    """Does the steps on the list of messages that were already seen. Each step has its own time."""
    store, answers = helpers.MessageDeduplicator(max_size=size, ttl_seconds=ttl), []
    clock = helpers.time.time
    try:
        for now, message in steps:
            helpers.time.time = lambda now=now: now
            answers.append(store.is_duplicate(message))
    finally:
        helpers.time.time = clock
    return answers


def json_mistake(text):
    try:
        json.loads(text)
    except json.JSONDecodeError as error:
        return str(error)


FUNCTIONS = {
    "split": lambda text, limit, unit="characters": base.BasePlatformAdapter.truncate_message(text, limit, units(unit)),
    "without_markdown": helpers.strip_markdown,
    "hide_phone": helpers.redact_phone,
    "url_for_log": base_log_safety.safe_url_for_log,
    "error_kind": lambda text: base.classify_send_error(None, text),
    "json_mistake": json_mistake,
    "seen": seen,
    "cache_media": cache_media,
    "cache_document": lambda data, name: cached(lambda data: base.cache_document_from_bytes(data, name), bytes.fromhex(data)),
    "cache": lambda kind, data, ext: cached(lambda data: CACHES[kind](data, ext), bytes.fromhex(data)),
}


def base_answers(cases):
    answers = {}
    for name, inputs in cases.items():
        answers[name] = []
        for arguments in inputs:
            try:
                answers[name].append(FUNCTIONS[name](*arguments))
            except Exception as error:
                answers[name].append({"raised": str(error)})
    return answers


# The SMS channel.


class Twilio:
    """A false Twilio server. It is a proxy too. It gives the answers of the scenario, one after another."""

    def __init__(self, answers):
        self.answers, self.requests = list(answers), []

    async def start(self):
        self.server = await asyncio.start_server(self.serve, "127.0.0.1", 0)
        self.port = self.server.sockets[0].getsockname()[1]

    async def serve(self, reader, writer):
        try:
            while head := await reader.readuntil(b"\r\n\r\n"):
                line, *headers = head.decode().rstrip().split("\r\n")
                headers = {name.lower(): value for name, value in (header.split(": ", 1) for header in headers)}
                body = await reader.readexactly(int(headers.get("content-length", 0)))
                kept = {name: headers[name] for name in KEPT_HEADERS if name in headers}
                self.requests.append({"line": line, "headers": kept, "body": body.decode()})
                answer = self.answers.pop(0)
                if answer == "hang up":
                    break
                if answer == "say nothing":
                    await asyncio.sleep(3600)
                writer.write(answer_bytes(answer))
                await writer.drain()
                if answer.get("then") == "hang up":
                    break
        except (asyncio.IncompleteReadError, ConnectionError):
            pass
        finally:
            writer.close()

    async def stop(self):
        self.server.close()


def answer_bytes(answer):
    body = bytes.fromhex(answer["hex"]) if "hex" in answer else answer.get("body", "").encode()
    headers = {"Content-Type": "application/json", "Content-Length": str(len(body)), **answer.get("headers", {})}
    lines = [f"HTTP/1.1 {answer['status']} {HTTPStatus(answer['status']).phrase}", *(f"{name}: {value}" for name, value in headers.items() if value is not None)]
    return "\r\n".join(lines).encode() + b"\r\n\r\n" + body


async def ask_half(port, step):
    """Sends the start of a request, and hangs up."""
    reader, writer = await asyncio.open_connection("127.0.0.1", port)
    writer.write(step.encode())
    await writer.drain()
    writer.close()
    await writer.wait_closed()
    await asyncio.sleep(0.2)


async def ask(url, step):
    """Sends a request to the web hook. "more" is a number of letters x at the end of the body."""
    body = bytes.fromhex(step["hex"]) if "hex" in step else step.get("body", "").encode() + b"x" * step.get("more", 0)

    async def parts():
        yield body

    data = parts() if step.get("chunked") else body
    headers = {"User-Agent": "oracle", **step.get("headers", {})}
    skipped = {"Accept", "Accept-Encoding", "Content-Type"}
    async with aiohttp.ClientSession(skip_auto_headers=skipped) as session:
        async with session.request(step["method"], url + step["path"], data=data or None, headers=headers) as response:
            kept = {name: response.headers[name] for name in ("Content-Type", "Allow", "Server") if name in response.headers}
            return {"status": response.status, "headers": kept, "body": await response.text()}


def short(text):
    return text if len(text) <= 1000 else f"{text[:10]}... {len(text)} characters"


def shown_event(message):
    source = message.source
    return {
        "text": short(message.text), "kind": message.message_type.value, "message_id": message.message_id,
        "raw": {name: [short(value) for value in values] for name, values in message.raw_message.items()},
        "source": {**source.to_dict(), "is_bot": source.is_bot},
    }


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


def load_sms():
    discover_plugins()
    platform_registry.get("sms")


async def do(adapter, step, log, twilio):
    (verb, values), = step.items()
    if verb == "connect":
        connected = await adapter.connect()
        answer = {"connected": connected, "listener": getattr(adapter, "_bound_listener_base", None)}
        if adapter.has_fatal_error:
            answer |= {"fatal": adapter.fatal_error_code, "message": adapter.fatal_error_message,
                       "retryable": adapter.fatal_error_retryable}
        return {name: value for name, value in answer.items() if value is not None}
    if verb == "disconnect":
        return await adapter.disconnect()
    if verb == "send_with_retry":
        return result(await adapter._send_with_retry(**values))
    if verb == "send_and_disconnect":
        # The channel disconnects while Twilio has this request and says nothing.
        request = values.pop("request")
        sending = asyncio.create_task(adapter.send(**values))
        while len(twilio.requests) < request and not sending.done():
            await asyncio.sleep(0.001)
        await adapter.disconnect()
        return result(await sending)
    if verb == "ask":
        lines = len(log.lines)
        answer = await ask(adapter._bound_listener_base, values)
        while not any(line.startswith("INFO aiohttp.access") for line in log.lines[lines:]):
            await asyncio.sleep(0.001)
        await asyncio.gather(*adapter._background_tasks)
        return answer
    if verb == "ask_half":
        return await ask_half(adapter._webhook_port, values)
    if verb == "chat_info":
        return await adapter.get_chat_info(values)
    if verb == "delete_message":
        return await adapter.delete_message(**values)
    if verb == "supports_exec_approval_buttons":
        return adapter.supports_exec_approval_buttons()
    if verb == "send_typing":
        return await adapter.send_typing(values)
    if verb == "send_clarify":
        from approval import clarify_gateway
        choices, multi = values["choices"], values.pop("multi_select", False)
        clarify_gateway.register("id", "key", values["question"], choices, multi_select=multi)
        try:
            sent = await adapter.send_clarify(clarify_id="id", session_key="key", **values)
            return {**result(sent), "awaits_text": clarify_gateway.get_pending("id").awaiting_text}
        finally:
            clarify_gateway.clear_session("key")
    return result(await getattr(adapter, verb)(**values))


async def scenario_answer(scenario, log):
    log.lines.clear()
    twilio = Twilio(scenario.get("twilio", []))
    await twilio.start()
    ports = {"PORT": free_port(), "TWILIO": twilio.port, "CLOSED": free_port()}

    def filled(value):
        for name, port in ports.items():
            value = value.replace(f"${name}", str(port))
        return value.replace("$HOME", home)

    def hidden(text):
        for name, port in ports.items():
            # The digits of a port can stand in a phone number too.
            text = re.sub(rf"(?<!\d){port}(?!\d)", f"${name}", text)
        return text.replace(home, "$HOME")

    environment = dict(os.environ)
    seen_events, steps, taken = [], [], None
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
        os.environ.update({"HERMES_HOME": home, "HOME": home, **{name: filled(value) for name, value in scenario["env"].items()}})
        for name, text in scenario.get("files", {}).items():
            (Path(home) / name).write_text(text)
        if "config" in scenario:
            (Path(home) / "config.yaml").write_text(json.dumps(scenario["config"]))
        i18n.reset_language_cache()
        if scenario.get("port_is_taken"):
            taken = socket.create_server(("127.0.0.1", ports["PORT"]))
        try:
            module = sys.modules[SMS_LOG]
            adapter = module.SmsAdapter(PlatformConfig(enabled=True, extra=scenario.get("extra", {})))
            address = ports["CLOSED" if scenario.get("twilio_is_down") else "TWILIO"]
            module.TWILIO_API_BASE = filled(scenario.get("twilio_url", f"http://127.0.0.1:{address}/2010-04-01/Accounts"))
            if "seconds" in scenario:
                timeout = aiohttp.ClientTimeout(total=scenario["seconds"])
                module._new_session = lambda **options: aiohttp.ClientSession(timeout=timeout, **options)

            async def handle_message(message):
                seen_events.append(shown_event(message))

            adapter.handle_message = handle_message
            for step in scenario["steps"]:
                try:
                    steps.append(await do(adapter, step, log, twilio))
                except Exception as error:
                    steps.append({"raised": str(error)})
            lines = len(log.lines)
            await adapter.disconnect()
            del log.lines[lines:]
        except Exception as error:
            steps.append({"raised": str(error)})
        finally:
            os.environ.clear()
            os.environ.update(environment)
            if taken:
                taken.close()
            await twilio.stop()
    answer = {"steps": steps, "events": seen_events, "requests": twilio.requests, "log": log.lines}
    return json.loads(hidden(json.dumps({"name": scenario["name"], **answer}, ensure_ascii=False)))


async def sms_answers(scenarios):
    load_sms()
    module = sys.modules[SMS_LOG]
    new_session, log = module._new_session, start_log()
    answers = []
    for scenario in scenarios:
        module._new_session = new_session
        answers.append(await scenario_answer(scenario, log))
    return answers


async def retry_answer(case, log):
    """Sends a text with results that are known before. Nobody waits here, and chance adds nothing to a wait."""
    results, sent, waits, final = list(case["results"]), [], [], []
    log.lines.clear()

    async def send(chat_id, content, reply_to=None, metadata=None):
        sent.append(content)
        values = results.pop(0)
        answer = base.SendResult(**{name: value for name, value in values.items() if name != "is_final"})
        if values.get("is_final"):
            final.append(answer)
        return answer

    async def wait(seconds):
        waits.append(seconds)

    adapter = sys.modules[SMS_LOG].SmsAdapter(PlatformConfig())
    adapter.send = send
    adapter._send_retry_is_final = lambda answer: any(answer is one for one in final)
    uniform, sleep = base.random.uniform, asyncio.sleep
    base.random.uniform, asyncio.sleep = lambda low, high: low, wait
    try:
        answer = result(await adapter._send_with_retry("+15550002222", case["text"]))
    finally:
        base.random.uniform, asyncio.sleep = uniform, sleep
    return {"name": case["name"], "result": answer, "sent": sent, "waits": waits, "log": list(log.lines)}


async def retry_answers(cases):
    load_sms()
    log = start_log()
    return [await retry_answer(case, log) for case in cases]


# The channel of WhatsApp Business.

# What the false gateway answers, and what it got.
TAPS = {"approval": 1, "clarify": True, "awaiting": True, "slash": "Done."}
BOUNDARY = re.compile(r"(?<=boundary=)[0-9a-f]{32}|(?<=--)[0-9a-f]{32}")


def tap_recorder(answers, taps):
    """Stands in for the parts of the gateway that a tap on a card reaches."""
    from approval import clarify_gateway, gate, slash_confirm

    def approval(session_key, choice, request_id, *, actor_id=None, extra=None):
        taps.append(["approval", session_key, choice, request_id, actor_id])
        return answers["approval"]

    def clarify(clarify_id, response):
        taps.append(["clarify", clarify_id, response])
        return answers["clarify"]

    def awaiting(clarify_id):
        taps.append(["awaiting", clarify_id])
        return answers["awaiting"]

    async def slash(session_key, confirm_id, choice, **options):
        taps.append(["slash", session_key, confirm_id, choice])
        return answers["slash"]

    gate.resolve_gateway_approval_card, clarify_gateway.resolve_gateway_clarify = approval, clarify
    clarify_gateway.mark_awaiting_text, slash_confirm.resolve = awaiting, slash


def cloud_event(message):
    shown = {
        "text": short(message.text), "kind": message.message_type.value, "message_id": message.message_id,
        "raw": message.raw_message, "source": {**message.source.to_dict(), "is_bot": message.source.is_bot},
    }
    for name in ("media_urls", "media_types", "media_text_inlined", "reply_to_message_id", "reply_to_text",
                 "reply_to_is_own_message"):
        shown[name] = getattr(message, name)
    return shown


async def cloud_do(adapter, step, log, graph, secret):
    (verb, values), = step.items()
    if verb == "ask" and values.pop("signed", False):
        body = bytes.fromhex(values["hex"]) if "hex" in values else values.get("body", "").encode()
        digest = hmac.new(secret.encode(), body, hashlib.sha256).hexdigest()
        values["headers"] = {**values.get("headers", {}), "X-Hub-Signature-256": f"sha256={digest}"}
    if verb == "ask":
        lines = len(log.lines)
        answer = await ask(adapter._bound_listener_base, values)
        while not any(line.startswith("INFO aiohttp.access") for line in log.lines[lines:]):
            await asyncio.sleep(0.001)
        return answer
    if verb == "send_clarify":
        sent = await adapter.send_clarify(clarify_id=values.pop("clarify_id", "id"), session_key="key", **values)
        return result(sent)
    if verb == "send_slash_confirm":
        return result(await adapter.send_slash_confirm(session_key="key", **values))
    return await do(adapter, step, log, graph)


async def cloud_answer(scenario, log):
    log.lines.clear()
    graph = Twilio([])
    await graph.start()
    ports = {"PORT": free_port(), "GRAPH": graph.port}
    # A file of a person comes from the address that Meta names.
    graph.answers = json.loads(json.dumps(scenario.get("graph", [])).replace("$GRAPH", str(graph.port)))
    answers, taps, seen_events, steps = {**TAPS, **scenario.get("taps", {})}, [], [], []

    def hidden(text):
        for name, port in ports.items():
            text = re.sub(rf"(?<!\d){port}(?!\d)", f"${name}", text)
        return BOUNDARY.sub("BOUNDARY", text.replace(home, "$HOME"))

    environment = dict(os.environ)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
        os.environ.update({"HERMES_HOME": home, "HOME": home, **scenario.get("env", {})})
        for name, text in scenario.get("files", {}).items():
            (Path(home) / name).parent.mkdir(parents=True, exist_ok=True)
            (Path(home) / name).write_text(text)
        if "config" in scenario:
            (Path(home) / "config.yaml").write_text(json.dumps(scenario["config"]))
        i18n.reset_language_cache()
        extra = {name: value.replace("$PORT", str(ports["PORT"])) if isinstance(value, str) else value
                 for name, value in scenario.get("extra", {}).items()}
        try:
            module = sys.modules[CLOUD_LOG]
            module._INBOUND_MEDIA_CACHE = Path(home, "platforms/whatsapp_cloud/media")
            module.GRAPH_API_BASE = f"http://127.0.0.1:{graph.port}"
            module._FFMPEG_PATH = None
            adapter = module.WhatsAppCloudAdapter(PlatformConfig(enabled=True, extra=extra))
            tap_recorder(answers, taps)

            async def handle_message(message):
                seen_events.append(cloud_event(message))

            adapter.handle_message = handle_message
            for step in scenario["steps"]:
                step = json.loads(json.dumps(step).replace("$HOME", home))
                try:
                    steps.append(await cloud_do(adapter, step, log, graph, extra.get("app_secret", "")))
                except Exception as error:
                    steps.append({"raised": str(error)})
            lines = len(log.lines)
            await adapter.disconnect()
            del log.lines[lines:]
        except Exception as error:
            steps.append({"raised": str(error)})
        finally:
            os.environ.clear()
            os.environ.update(environment)
            await graph.stop()
        answer = {"steps": steps, "events": seen_events, "taps": taps, "requests": graph.requests, "log": log.lines}
        return json.loads(hidden(json.dumps({"name": scenario["name"], **answer}, ensure_ascii=False)))


async def cloud_answers(scenarios):
    discover_plugins()
    platform_registry.get("whatsapp_cloud")
    log = start_log()
    return [await cloud_answer(scenario, log) for scenario in scenarios]


def notices():
    return {language: {key: i18n.t(key, lang=language) for key in NOTICES} for language in i18n.SUPPORTED_LANGUAGES}


stay_on_this_computer()
if WORK == "base":
    answers = base_answers(json.loads(Path(ARGUMENTS[0]).read_text()))
elif WORK == "sms":
    answers = asyncio.run(sms_answers(json.loads(Path(ARGUMENTS[0]).read_text())))
elif WORK == "whatsapp_cloud":
    answers = asyncio.run(cloud_answers(json.loads(Path(ARGUMENTS[0]).read_text())))
elif WORK == "retry":
    answers = asyncio.run(retry_answers(json.loads(Path(ARGUMENTS[0]).read_text())))
elif WORK == "notices":
    answers = notices()
else:
    raise SystemExit(__doc__)
print(json.dumps(answers, ensure_ascii=False, indent=1))
