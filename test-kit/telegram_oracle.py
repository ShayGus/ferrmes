"""Save Telegram behavior from Hermes v1.0.8 for ferrmes-channels.

    telegram_oracle.py HERMES cases TELEGRAM_CASES
    telegram_oracle.py HERMES macros
    telegram_oracle.py HERMES notices
    telegram_oracle.py HERMES serve

Use the test kit Python environment. No Telegram account is used. Network operations
are confined to an ephemeral loopback TLS peer. Profile data goes to a temporary home.
The generated tables and texts are covered by test-kit/HERMES-LICENSE.
"""

import asyncio
import base64
import json
import os
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

from channel_logs import recorded_log


tls_port = None


def offline(event, args):
    if tls_port is not None:
        if event == "socket.connect" and args[1] == ("127.0.0.1", tls_port):
            return
        if event == "socket.getaddrinfo" and args[0] in ("127.0.0.1", b"127.0.0.1") and args[1] == tls_port:
            return
    if event in {"socket.connect", "socket.getaddrinfo", "socket.gethostbyname", "socket.sendto"}:
        raise PermissionError("unexpected network access in Telegram oracle")


sys.addaudithook(offline)
sys.dont_write_bytecode = True
sys.path.insert(0, sys.argv[1])
temporary = tempfile.gettempdir()
media_path = os.environ.get("PATH", os.defpath)
home = tempfile.TemporaryDirectory(dir=temporary)
os.environ.clear()
tempfile.tempdir = home.name
os.environ.update(HERMES_HOME=home.name, HOME=home.name, TMPDIR=home.name,
                  HERMES_DISABLE_LAZY_INSTALLS="1")

from gateway.config import PlatformConfig
from gateway.platforms.event import MessageEvent, MessageType
from gateway.platforms.base import utf16_len
from telegram import Bot, Update
from telegram.error import BadRequest, Conflict, Forbidden, InvalidToken, NetworkError, RetryAfter, TelegramError, TimedOut
from telegram.ext import Updater
from telegram.request import BaseRequest
from plugins.platforms.telegram.adapter import TelegramAdapter
from plugins.platforms.telegram.telegram_chunking import split_formatted_mdv2
from plugins.platforms.telegram.telegram_latex import _MACROS
from plugins.platforms.telegram.telegram_network import bot_api_urls, ptb_request_kwargs
from plugins.platforms.telegram.telegram_outbound import is_visually_empty
from plugins.platforms.telegram.telegram_outbound import resolve_notifications_mode
from plugins.platforms.telegram.telegram_split import _strip_mdv2, quotable_text
from plugins.platforms.telegram.telegram_dice import handle_dice_message
from plugins.platforms.telegram.rich_parts import split_rich_parts


def adapter_for(scenario):
    config = PlatformConfig.from_dict({
        "enabled": True, "token": "123456:made-up", "extra": scenario.get("extra", {}),
        **scenario.get("config", {}),
    })
    return TelegramAdapter(config)


def group_mentions(step):
    with patch.dict(os.environ, step.get("env", {})), recorded_log(TelegramAdapter.__module__) as lines:
        adapter = adapter_for(step)
        matches = [
            adapter._message_matches_mention_patterns(SimpleNamespace(text=text))
            for text in step["messages"]
        ]
    return {"log": lines, "matches": matches}


def lock(step):
    from gateway import status

    adapter = adapter_for({})
    adapter._platform_lock_takeover_allowed = step["replace"]
    scope, identity, desc = "telegram-bot-token", adapter.config.token, "Telegram bot token"
    holder = {"pid": 4242, "profile": "blue", "start_time": 123,
              "hermes_home": home.name if step.get("same_home") else str(Path(home.name)/"other")}
    with tempfile.TemporaryDirectory(dir=home.name) as directory, patch.dict(
        os.environ, HERMES_GATEWAY_LOCK_DIR=directory
    ):
        assert adapter._acquire_platform_lock(scope, identity, desc)
        path, = Path(directory).iterdir()
        record = json.loads(path.read_text())
        adapter._release_platform_lock()
        assert not path.exists()

    results = []
    with patch.object(status, "acquire_scoped_lock", return_value=(False, holder)), \
            patch.object(status, "take_over_scoped_lock_holder", return_value=4242) as takeover, \
            patch.object(status, "publish_runtime_status"):
        for _ in range(2):
            assert not adapter._acquire_platform_lock(scope, identity, desc)
            results.append([takeover.call_count, adapter.fatal_error_code,
                            adapter.fatal_error_message, adapter.fatal_error_retryable])
    return {
        "path": path.name, "record": {key: record[key] for key in
            ("scope", "identity_hash", "kind", "metadata")}, "results": results
    }


def settings(adapter):
    from plugins.platforms.telegram.update_admission import build_update_processor

    return {
        "max_concurrent_updates": build_update_processor(adapter).max_concurrent_updates,
        "base": bot_api_urls(adapter.config.extra),
        "pool": ptb_request_kwargs(),
        "fallback_ips": adapter._fallback_ips(),
        "drop_pending": [adapter._cold_boot_drop_pending(is_reconnect=v) for v in (False, True)],
        "reply_mode": adapter._reply_to_mode,
        "anchor": adapter._anchor_multipart_replies,
        "disable_previews": adapter._disable_link_previews,
        "media_delay": adapter._media_batch_delay_seconds,
        "text_delay": adapter._text_batch_delay_seconds,
        "split_delay": adapter._text_batch_split_delay_seconds,
        "require_mention": adapter._telegram_require_mention(),
        "exclusive": adapter._telegram_exclusive_bot_mentions(),
        "guest": adapter._telegram_guest_mode(),
        "allowed_chats": sorted(adapter._telegram_allowed_chats()),
        "ignored_threads": sorted(adapter._telegram_ignored_threads()),
        "free_topics": sorted(adapter._telegram_free_response_topics()),
    }


def event_record(event):
    source = event.source
    return {
        "text": event.text, "kind": event.message_type.value, "message": event.message_id,
        "edit": event.edit_revision, "update": event.platform_update_id,
        "source": [source.chat_id, source.chat_name, source.chat_type, source.chat_topic,
                   source.thread_id, source.user_id, source.user_name, source.is_bot,
                   source.message_id, source.shared_session],
        "actor": [event.user_id, event.user_name],
        "reply": [event.reply_to_message_id, event.reply_to_text, event.reply_expected],
        "prompt": event.channel_prompt, "skill": event.auto_skill,
    }


async def incoming(step):
    adapter = adapter_for(step)
    adapter._bot = SimpleNamespace(id=123456, username="ExampleBot")
    adapter._authorization_check = lambda *args, **kwargs: step.get("authorize")
    adapter._ensure_forum_commands = AsyncMock()
    adapter.handle_message = AsyncMock()
    submitted = []
    adapter._enqueue_text_event = submitted.append
    stored = []
    adapter._session_store = SimpleNamespace(
        get_or_create_session=lambda s: SimpleNamespace(session_id="observed"),
        append_to_transcript=lambda _, item: stored.append(item["content"]),
    )
    update = Update.de_json(step["update"], None)
    msg = adapter._effective_update_message(update)
    if not msg:
        return None
    if msg.contact:
        await adapter._handle_contact_message(update, None)
    elif msg.dice:
        await handle_dice_message(adapter, update, None)
    elif msg.location or msg.venue:
        await adapter._handle_location_message(update, None)
    elif msg.entities and msg.entities[0].type == "bot_command" and msg.entities[0].offset == 0:
        await adapter._handle_command(update, None)
    elif msg.photo or msg.document or msg.audio or msg.video or msg.video_note or msg.voice:
        adapter._enqueue_photo_event = lambda _, event: submitted.append(event)
        adapter._queue_media_group_event = AsyncMock(side_effect=lambda _, event: submitted.append(event))
        file = SimpleNamespace(file_path="sample.jpg" if msg.photo else "note.txt")
        data = b"GIF89a" if msg.photo else b"example"
        with patch(
            TelegramAdapter.__module__ + ".fetch_telegram_file", new=AsyncMock(return_value=(file, data))
        ), patch(TelegramAdapter.__module__ + ".cache_image_from_bytes_async", new=AsyncMock(return_value="sample.jpg")):
            await adapter._handle_media_message(update, None)
    else:
        await adapter._handle_text_message(update, None)
    if stored:
        return {"observed": stored}
    if adapter.handle_message.await_count:
        submitted.append(adapter.handle_message.await_args.args[0])
    if submitted:
        event, = submitted
        return event_record(event)
    return None


class BotApi(BaseRequest):
    """Intercept PTB after it has converted the adapter arguments to wire fields."""

    read_timeout = 20.0

    def __init__(self, step):
        self.step = step
        self.calls = []
        self.errors = iter(step.get("errors", []))
        self.sent = 0
        self.topics = 0
        self.polls = 0
        self.description = step.get("description", "")

    async def initialize(self):
        pass

    async def shutdown(self):
        pass

    async def do_request(self, url, method, request_data=None, **kwargs):
        name = url.rsplit("/", 1)[-1]
        assert method == "POST"
        fields = request_data.json_parameters if request_data else {}
        files = {}
        if request_data:
            for key, (filename, data, mime) in request_data.multipart_data.items():
                data = data if isinstance(data, bytes) else data.read()
                files[key] = [filename, mime, data.hex()]
        if name == "getUpdates":
            self.polls += 1
            if self.polls > 1 and fields.get("timeout") not in ("0", "0.0"):
                await asyncio.sleep(0.2)
                return 200, b'{"ok": true, "result": []}'
        self.calls.append([name, fields, files])
        failure = next(self.errors, None)
        if failure:
            code = failure[0]
            response = {"ok": False, "error_code": code, "description": failure[1]}
            if len(failure) == 3:
                response["parameters"] = {"retry_after": failure[2]}
            return code, json.dumps(response).encode()

        chat = {"id": -12, "type": "supergroup", "title": "Sample",
                "username": "ExampleRoom", "is_forum": True}
        if name == "getUpdates":
            result = []
        elif name == "getMyShortDescription":
            result = {"short_description": self.description}
        elif name == "setMyShortDescription":
            self.description = fields["short_description"]
            result = True
        elif name == "createForumTopic":
            self.topics += 1
            result = {"message_thread_id": 400 + self.topics, "name": fields["name"], "icon_color": 7322096}
        elif name == "editForumTopic":
            result = True
        elif name == "getChat":
            result = dict(chat, accent_color_id=1, max_reaction_count=4)
        elif name == "getMe":
            result = {"id": 123456, "is_bot": True, "first_name": "Example", "username": "ExampleBot"}
        elif name.startswith(("send", "edit")) and name not in (
            "sendChatAction", "sendMessageDraft", "sendRichMessageDraft"
        ):
            self.sent += 1
            result = {"message_id": int(fields.get("message_id", 210 + self.sent)),
                      "date": 1700000000, "chat": chat, "text": fields.get("text", "sent")}
        else:
            result = True
        return 200, json.dumps({"ok": True, "result": result}).encode()


async def outgoing(step, adapter=None):
    api = None
    if adapter is None:
        api = BotApi(step)
        adapter = adapter_for(step)
        adapter._bot = Bot(token=adapter.config.token, request=api, get_updates_request=api)
    adapter._notifications_mode = resolve_notifications_mode()
    adapter._approval_counter = iter(range(400, 500))
    index = []

    async def record(chat_id, message_id, text):
        index.append([str(chat_id), str(message_id), text])

    if "pruning" in step:
        adapter._hermes_profile_name = step.get("env", {}).get("HERMES_PROFILE")
        def remove(**fields):
            step["pruning"].append(fields)
            return 1
        routing = SimpleNamespace(delete_topic_binding=remove)
        adapter._session_store = SimpleNamespace(persistence=SimpleNamespace(routing=routing))
    adapter._record_sent_text = record
    metadata = step.get("metadata", {})
    chat = step.get("chat", "-12")
    text = step.get("text", "Hello **world**!") * step.get("repeat", 1)
    reply = step.get("reply")
    match op := step["op"]:
        case "send":
            result = await adapter.send(chat, text, reply, metadata)
        case "edit":
            result = await adapter.edit_message(chat, "45", text, finalize=step.get("last", False))
        case "draft":
            # A frame skipped because of a 429 includes the remaining interval.
            # Freeze the instant across this in-memory round trip.
            loop = asyncio.get_running_loop()
            with patch.object(loop, "time", return_value=loop.time()):
                result = await adapter.send_draft(chat, 51, text, metadata)
        case "delete":
            result = await adapter.delete_message(chat, "45")
        case "typing":
            result = await adapter.send_typing(chat, metadata)
        case "info":
            result = await adapter.get_chat_info(chat)
        case "approval":
            result = await adapter.send_exec_approval(chat, text, "test", "Check output", metadata,
                                                       request_id="req-01")
        case "confirm":
            result = await adapter.send_slash_confirm(chat, "Clear <this>?", text, "test", "confirm-01", metadata)
        case "question":
            result = await adapter.send_clarify(chat, text, step.get("choices", []), "which", "test", metadata)
        case "image" | "animation":
            fn = getattr(adapter, "send_" + op)
            with patch("utils.url_safety.is_safe_url", return_value=True):
                result = await fn(chat, "https://example.org/file.gif", text, reply, metadata)
        case "document" | "image_file" | "voice" | "video":
            file = Path(home.name) / step["name"]
            file.write_bytes(b"sample bytes")
            fn = getattr(adapter, "send_" + op)
            result = await fn(chat, str(file), caption=text, reply_to=reply, metadata=metadata)
            if step.get("finish_upload"):
                file.unlink()
                await asyncio.gather(*tuple(adapter._background_tasks))
        case _:
            raise ValueError(op)
    if step.get("resume"):
        assert not result.success
        result = await adapter._resume_partial_send(chat, result, reply_to=reply, metadata=metadata)
    if pending := tuple(adapter._telegram_typing_retrigger_tasks.values()):
        await asyncio.gather(*pending)
    # Like disconnect, wait for the cooldown writer before removing its profile.
    if flush := getattr(adapter, "_telegram_send_cooldown_flush", None):
        await flush
    if hasattr(result, "success"):
        result = {"ok": result.success, "id": result.message_id, "error": result.error,
                  "retry": result.retryable, "after": result.retry_after, "raw": result.raw_response}
    return {"calls": api.calls if api is not None else [], "index": index, "result": result}


async def deferred(step):
    loop = asyncio.get_running_loop()
    now = loop.time()
    sleep = asyncio.sleep

    async def elapse(seconds):
        nonlocal now
        now += seconds
        await sleep(0)

    with patch.object(loop, "time", side_effect=lambda: now), patch("asyncio.sleep", new=elapse):
        return await outgoing({**step, "finish_upload": True})


async def connect(step):
    api = BotApi(step)
    adapter = adapter_for(step)
    polling = adapter._instrument_polling_request(BotApi({}))
    polling.calls = api.calls
    adapter._build_ptb_requests = AsyncMock(return_value=(api, polling))
    adapter._start_post_connect_housekeeping = lambda: None
    # Keep PTB's actual bootstrap parameters, but replace the socket listener.
    server = SimpleNamespace(serve_forever=AsyncMock(side_effect=lambda ready: ready.set()),
                             shutdown=AsyncMock())
    with patch("gateway.status.publish_runtime_status"), patch(
        "telegram.ext._updater.WebhookServer", return_value=server
    ), recorded_log(TelegramAdapter.__module__) as log:
        connected = await asyncio.wait_for(
            adapter.connect(is_reconnect=step.get("reconnect", False)), 5)
        result = [connected, adapter.fatal_error_code, adapter.fatal_error_message,
                  adapter.fatal_error_retryable]
        if connected:
            await asyncio.sleep(0.05)
            for action in step.get("drain", []):
                if action == "stop":
                    result.append(await adapter.stop_inbound())
                elif action == "settle":
                    result.append(await adapter.settle_inbound_for_restart())
                elif action == "resume":
                    result.append(await adapter.resume_inbound_after_restart())
                    await asyncio.sleep(0.05)
                elif action == "poll":
                    await asyncio.sleep(0.25)
                elif action == "send":
                    delivery = await adapter.send("42", "Drain notice")
                    result.append(delivery.message_id)
                else:
                    raise ValueError(action)
        if connected or getattr(adapter._app, "running", False):
            await asyncio.wait_for(adapter.disconnect(), 5)
    return {"calls": api.calls, "result": result, "log": log}


class Outage(BotApi):
    """Answers each request for messages from a list: messages, an error, or nothing until the connection ends it."""

    async def do_request(self, url, method, request_data=None, **kwargs):
        name = url.rsplit("/", 1)[-1]
        if name != "getUpdates":
            return await super().do_request(url, method, request_data, **kwargs)
        fields = request_data.json_parameters
        self.calls.append([name, fields["timeout"], fields["offset"]])
        self.polls += 1
        answer = self.step["polls"].pop(0) if self.step["polls"] else None
        if answer is None and fields["timeout"] == "0":
            answer = []
        # A failure during the start of the connection ends the connection.
        await asyncio.sleep(0.05 if answer is not None else 3600)
        if isinstance(answer, int):
            return answer, json.dumps({"ok": False, "error_code": answer, "description": "outage"}).encode()
        return 200, json.dumps({"ok": True, "result": answer}).encode()


async def outage(step):
    """What happens between a failed request for messages and the restart. `until` is the number of requests before
    the connection sends a message, and `end` the number before it ends."""
    api = BotApi({})
    adapter = adapter_for(step)
    polling = adapter._instrument_polling_request(Outage({"polls": list(step["polls"])}))
    polling.calls = api.calls
    adapter._build_ptb_requests = AsyncMock(return_value=(api, polling))
    adapter._start_post_connect_housekeeping = lambda: None
    received = []

    async def handle(event):
        received.append(event.text)

    adapter.handle_message = handle
    with patch("gateway.status.publish_runtime_status"), patch.dict(os.environ, TELEGRAM_ALLOWED_USERS="7"), \
            recorded_log(TelegramAdapter.__module__) as log, recorded_log("telegram.ext.Updater") as library:
        assert await asyncio.wait_for(adapter.connect(), 5)
        while polling.polls < step["until"]:
            await asyncio.sleep(0.01)
        # The answer to the last request arrives, and the short wait for more parts of a message ends.
        await asyncio.sleep(0.5)
        delivery = await adapter.send("7", "Answer")
        while polling.polls < step["end"]:
            await asyncio.sleep(0.01)
        await asyncio.wait_for(adapter.disconnect(), 5)
    # The rest of a record is the traceback of Python.
    return {"calls": [call[:3] if call[0] == "getUpdates" else call[0] for call in api.calls],
            "received": received, "sent": [delivery.success, delivery.error], "log": [line.split("\n")[0] for line in log + library if "Flushing" not in line]}


async def held(step):
    adapter = adapter_for({})
    adapter._text_batch_delay_seconds = 60
    adapter._media_batch_delay_seconds = 60
    source = adapter.build_source(chat_id="42", user_id="42")
    for family, text, fenced in step:
        if fenced:
            adapter._mark_disconnected()
        event = MessageEvent(text=text, source=source)
        if family == "text":
            adapter._enqueue_text_event(event)
        else:
            event.message_type = MessageType.PHOTO
            event.media_urls, event.media_types = [text + ".jpg"], ["image/jpeg"]
            if family == "photo":
                adapter._enqueue_photo_event("burst", event)
            else:
                await adapter._queue_media_group_event("album", event)
    adapter._mark_disconnected()
    await adapter._cancel_pending_delivery_tasks()
    return [event.text for event in adapter._held_inbound_events]


async def failed_download(step):
    from telegram.error import BadRequest

    adapter = adapter_for({})
    source = adapter.build_source(chat_id="42", user_id="42")
    event = MessageEvent(text="Requested content", source=source)
    message = SimpleNamespace(reply_text=AsyncMock())
    with tempfile.TemporaryDirectory(dir=home.name) as routed:
        config = {"display": {"language": step["language"],
                              "suppress_warning_notifications": not step["shows_warnings"]}}
        Path(routed, "config.yaml").write_text(json.dumps(config))
        with patch.object(adapter, "_media_delivery_scope", side_effect=lambda source:
                          patch.dict(os.environ, HERMES_HOME=routed, HERMES_LANGUAGE=step["language"])):
            await adapter._surface_media_cache_failure(
                message, event, step["kind"], BadRequest("file refused"), step.get("name"))
    return {"event": event.text, "warnings": [call.args[0] for call in message.reply_text.await_args_list]}


async def callback(step):
    from approval import clarify_gateway
    from gateway import approval_actor

    api = BotApi(step)
    adapter = adapter_for({})
    adapter._bot = Bot(token=adapter.config.token, request=api, get_updates_request=api)
    adapter._approval_counter = iter(range(400, 500))
    adapter.set_authorization_check(lambda user, *args, **kwargs: user != "41")
    adapter.resume_typing_for_chat = lambda *args: None
    entry = SimpleNamespace(multi_select=step.get("many", False), choices=["Red <x>", "Blue", "☀️"])
    pending = entry
    answers = []

    def requester(user):
        return "Ada" if user == 43 else None

    def approve(session, choice, request, *, actor_id, **kwargs):
        answers.append(["approval", session, request, choice, str(actor_id)])
        return not step.get("expired")

    async def confirm(session, key, choice):
        answers.append(["confirm", session, key, choice])
        return step.get("reply")

    def question(key, text):
        answers.append(["question", key, text])
        return not step.get("expired")

    def typed(key):
        answers.append(["typed", key])
        return not step.get("expired")

    with (
        patch.object(approval_actor, "approval_refusal", lambda _, actor, **kw: requester(actor)),
        patch.object(approval_actor, "slash_confirm_refusal", lambda _, key, actor, **kw: requester(actor)),
        patch.object(approval_actor, "clarify_refusal", lambda _, actor, **kw: requester(actor)),
        patch.object(approval_actor, "refusal_text", return_value="Only Ada"),
        patch("approval.gate.resolve_gateway_approval_card", approve),
        patch("approval.slash_confirm.resolve", confirm),
        patch.object(clarify_gateway, "get_pending", side_effect=lambda _: pending),
        patch.object(clarify_gateway, "mark_awaiting_text", typed),
        patch.object(clarify_gateway, "resolve_gateway_clarify", question),
    ):
        if step["op"] == "approval":
            result = await adapter.send_exec_approval("-12", "Prompt", "test", "Check output",
                                                       request_id="req-01")
        elif step["op"] == "confirm":
            result = await adapter.send_slash_confirm("-12", "Clear <this>?", "Prompt", "test", "confirm-01")
        else:
            result = await adapter.send_clarify("-12", "Prompt", entry.choices, "which", "test")
        assert result.success
        if step.get("expired"):
            pending = None
        for i, (data, actor) in enumerate(step["taps"]):
            query = {
                "id": f"tap-{i}", "chat_instance": "chat", "data": data,
                "from": {"id": actor, "first_name": "Sam <S>", "is_bot": False},
            }
            if not step.get("no_message"):
                query["message"] = {
                    "message_id": step.get("message_id", 211), "date": 1700000000,
                    "chat": {"id": -12, "type": "supergroup", "title": "Sample"},
                    "text": "Prompt <X>",
                }
            update = Update.de_json({"update_id": i + 10, "callback_query": query}, adapter._bot)
            await adapter._handle_callback_query(update, None)
    return {"calls": api.calls, "answers": answers}

async def pickers(step):
    api = BotApi(step)
    adapter = adapter_for(step)
    adapter._bot = Bot(token=adapter.config.token, request=api, get_updates_request=api)
    adapter.set_authorization_check(lambda user, *args, **kwargs: user != "41")
    picks = []

    async def pick(chat, value, provider=None):
        picks.append([value, provider])
        if step.get("fails"):
            raise RuntimeError("server *gone*")
        return step.get("answer", "Now *new*.")

    pick.prompt_authority = {"requester_id": "42", "requester_name": "Ada", "chat_type": "group", "approvers": []}
    for _ in range(step.get("cards", 1)):
        if "choices" in step:
            result = await adapter.send_choice_picker("-12", "🧠 **Which one?**", step["choices"], "test", pick)
        else:
            result = await adapter.send_model_picker("-12", step["providers"], step.get("model", "small"), "custom",
                                                     "test", pick)
    if result.success is not True:
        return {"calls": api.calls, "picks": picks, "error": result.error}
    for i, (data, actor) in enumerate(step["taps"]):
        query = {"id": f"tap-{i}", "chat_instance": "chat", "data": data,
                 "from": {"id": actor, "first_name": "Sam", "is_bot": False}}
        if not step.get("no_message"):
            query["message"] = {"message_id": step.get("message_id", 210 + step.get("cards", 1)), "date": 1700000000,
                                "chat": {"id": -12, "type": "supergroup", "title": "Sample"}, "text": "Card",
                                **step.get("place", {})}
        update = Update.de_json({"update_id": i + 10, "callback_query": query}, adapter._bot)
        await adapter._handle_callback_query(update, None)
    from hermes_cli.model_selection_guards import combined_selection_warning
    warnings = {}
    for model in [model for provider in step.get("providers", []) for model in provider["models"]]:
        if warning := combined_selection_warning(model, provider="custom"):
            warnings[model] = [warning.title, warning.message]
    return {"calls": api.calls, "picks": picks, "warnings": warnings}


async def lifecycle(step):
    from gateway.platforms.event import ProcessingOutcome

    with tempfile.TemporaryDirectory(dir=home.name) as state, patch.dict(
        os.environ, step.get("env", {}), HERMES_HOME=state
    ):
        api = BotApi(step)
        bot = Bot(token="123456:made-up", request=api, get_updates_request=api)
        await bot.initialize()
        api.calls.clear()
        adapter = adapter_for(step)
        adapter._bot = bot
        event = MessageEvent(text="hello", message_id="72", source=adapter.build_source(chat_id="42"))
        snapshots = []
        sidecar = Path(state)/"telegram_status_description.json"
        for op in step["actions"]:
            if op == "start":
                await adapter.on_processing_start(event)
            elif op in {"SUCCESS", "FAILURE", "CANCELLED"}:
                await adapter.on_processing_complete(event, ProcessingOutcome[op])
            elif op in {"online", "offline"}:
                await adapter._set_status_indicator(online=op == "online")
                snapshots.append(json.loads(sidecar.read_text()) if sidecar.exists() else None)
            elif op == "disable":
                adapter = adapter_for({})
                adapter._bot = bot
            elif op == "customize":
                api.description = "Updated by operator"
            elif op.startswith("status:"):
                _, key, body = op.split(":", 2)
                with patch.object(adapter, "_record_sent_text", AsyncMock(return_value=True)):
                    answer = await adapter.send_or_update_status("42", key, body)
                    snapshots.append([answer.message_id, answer.success])
            else:
                raise ValueError(op)
        await bot.shutdown()
        return {"calls": api.calls, "snapshots": snapshots}


async def media_upload(step):
    """Record the calls after routing and budgeting, without a live Bot API."""
    import wave
    from plugins.platforms.telegram import adapter as telegram, standalone
    from plugins.platforms.telegram.telegram_network import ptb_request_kwargs

    calls = []
    deadlines = []
    real = telegram._await_with_thread_deadline

    async def observe_deadline(coro, *, timeout, **kwargs):
        deadlines.append(timeout)
        return await real(coro, timeout=timeout, **kwargs)

    def sender(name):
        async def send(**kwargs):
            if step["test"] == "caption":
                calls.append([name, kwargs.get("text"), kwargs.get("caption")])
            elif step["test"] == "budget":
                write = kwargs.get("write_timeout", ptb_request_kwargs()["media_write_timeout"])
                calls.append([name, kwargs["read_timeout"], write, deadlines[-1] if deadlines else None])
            else:
                calls.append([name, kwargs.get("duration")])
            return SimpleNamespace(message_id=7)
        return send

    bot = SimpleNamespace(**{f"send_{name}": sender(f"send{name.title()}")
                             for name in ("audio", "voice", "document", "photo", "message")})
    with tempfile.TemporaryDirectory(dir=home.name) as root, patch.dict(os.environ, PATH=media_path), \
            patch.object(telegram, "_await_with_thread_deadline", observe_deadline), \
            patch.object(standalone, "_telegram_bot", return_value=bot):
        path = Path(root) / step["name"]
        if step["test"] == "wave":
            with wave.open(str(path), "wb") as audio:
                audio.setparams((1, 1, step["rate"], 0, "NONE", "not compressed"))
                audio.writeframes(bytes(step["frames"]))
            return telegram._probe_voice_duration_seconds(str(path))
        if "bytes" in step:
            path.write_bytes(base64.b64decode(step["bytes"]))
        elif not step.get("missing"):
            with path.open("wb") as output:
                output.truncate(step.get("size", 0))
        if step["standalone"]:
            text = step.get("template", "").replace("{}", step.get("char", "a") * step.get("repeat", 0))
            result = await standalone._send_telegram(
                "123456:synthetic", "123", text, [(str(path), step.get("voice", False))])
            assert result.get("success"), result
        else:
            adapter = adapter_for({})
            adapter._bot = bot
            method = adapter.send_document if step["test"] == "budget" else adapter.send_voice
            result = await method("123", str(path))
            assert result.success, result
    return calls


def metadata(step):
    from plugins.platforms.telegram import telegram_audio_meta as probe

    reply = SimpleNamespace(returncode=0, stdout=json.dumps(step))
    with patch("shutil.which", return_value="offline"), patch("subprocess.run", return_value=reply), \
            patch.object(probe, "_extract_cover_jpeg", return_value="cover.jpg"):
        return {
            "duration": probe._coerce_duration_seconds(step.get("format", {}).get("duration")),
            "geometry": probe._probe_video_geometry("clip.mp4"),
            "player": probe.audio_player_fields("clip.mp3"),
        }


def lobby_continuation(adapter, step):
    command, length, sender, text = step
    pending = SimpleNamespace(_last_chunk_len=length)
    if command:
        pending._lobby_split_owner = ("42", "7")
    with patch.object(adapter, "_pending_text_batches", {"batch": pending}):
        return adapter._continues_lobby_split(SimpleNamespace(text=text), ("42", str(sender)))


def lanes(step):
    from plugins.platforms.telegram.update_admission import build_update_processor

    adapter = adapter_for({})
    processor = build_update_processor(adapter)
    results = []
    for seq, body in enumerate(step):
        message = Update.de_json({"update_id": seq, "message": body}, None).message
        results.append(processor._lane_keys(message.chat, message))
    return results



async def heartbeat(step):
    import time
    from plugins.platforms.telegram.adapter import _PollingStallError

    adapter = adapter_for({})
    adapter._webhook_mode = False
    adapter._begin_polling_generation()
    bot = SimpleNamespace(get_me=AsyncMock(), username="ExampleBot")
    adapter._app = SimpleNamespace(updater=SimpleNamespace(running=True), bot=bot)
    adapter._bot = bot
    adapter._running = True
    calls = []
    failure = None
    is_published = False
    position = 0
    pause = asyncio.sleep
    recover = adapter._handle_polling_network_error

    async def tick(delay):
        nonlocal position
        # The recovery is a task of its own.
        await pause(0)
        if position == len(step) or failure:
            adapter._polling_teardown_started = True
            return
        queued, received, dispatched, age = step[position]
        position += 1
        calls.append(delay)
        adapter._polling_last_progress_monotonic = time.monotonic() - age
        adapter._updates_received_total = received
        adapter._updates_dispatched_total = dispatched
        failures = {None: OSError("probe failed"), "network": NetworkError("Bad Gateway"), "refused": Forbidden("no")}
        bot.get_webhook_info = (AsyncMock(side_effect=failures[queued]) if queued in failures
                                else AsyncMock(return_value=SimpleNamespace(pending_update_count=queued)))

    async def report(error):
        nonlocal failure
        failure = error
        if isinstance(error, _PollingStallError):
            await recover(error)

    def publish():
        nonlocal is_published
        is_published = True

    adapter._handle_polling_network_error = report
    adapter._handoff_polling_fatal_error = AsyncMock()
    adapter._mark_degraded = publish
    with patch("asyncio.sleep", new=tick), patch("gateway.status.publish_runtime_status"), recorded_log(
        TelegramAdapter.__module__
    ) as log:
        await adapter._polling_heartbeat_loop()
    if isinstance(failure, _PollingStallError):
        end = [adapter.fatal_error_code, adapter.fatal_error_message]
    else:
        end = ["retry" if failure else None, str(failure) if failure else None]
    return {"pauses": calls, "end": end, "is_published": is_published, "log": log}


async def recovery(step):
    """Each word of a step is a failure: of a request for messages, of a check of the connection, or of the restart
    that follows the failure before it. A list has the seconds between answers of Telegram."""
    adapter = adapter_for({})
    adapter._webhook_mode = False
    adapter._app = SimpleNamespace(updater=None)
    adapter._stop_updater_or_go_fatal = AsyncMock(return_value=True)
    adapter._drain_polling_connections = AsyncMock()
    adapter._handoff_polling_fatal_error = AsyncMock()
    adapter._start_polling_resilient = AsyncMock(return_value=True)
    await adapter._start_polling_mode(is_reconnect=True)
    calls = []
    failures = []
    stamp = 1_000_000

    async def tick(seconds):
        nonlocal stamp
        stamp += seconds
        calls.append(seconds)

    async def restart(app, **options):
        adapter._begin_polling_generation()
        if failures:
            raise failures.pop(0)

    adapter._start_polling_once = restart
    adapter._begin_polling_generation()
    with patch("asyncio.sleep", new=tick), recorded_log(TelegramAdapter.__module__) as log:
        for index, op in enumerate(step):
            if isinstance(op, list):
                for dt in op:
                    stamp += dt
                    with patch("time.monotonic", return_value=stamp):
                        adapter._record_polling_progress(adapter._polling_generation)
                continue
            if op == "restart":
                continue
            for following in step[index + 1:]:
                if following != "restart":
                    break
                failures.append(NetworkError("Bad Gateway"))
            if op == "conflict":
                adapter._polling_error_callback_ref(Conflict("conflict"))
            elif op == "network":
                adapter._polling_error_callback_ref(NetworkError("network"))
            elif op == "wedged":
                adapter._escalate_stuck_consumer(
                    "[%s] getUpdates consumer appears wedged (queue not draining); triggering polling restart",
                    "getUpdates consumer wedged: pending updates not draining",
                )
            else:
                adapter._schedule_polling_recovery(NetworkError("network"), reason=op)
            while not adapter._polling_error_task.done():
                await adapter._polling_error_task
    return {"pauses": calls, "end": [adapter.fatal_error_code, adapter.fatal_error_message], "log": log}


async def polling(step):
    """The failures of requests for messages, one after another, as PTB hands them to Hermes. The answer has each wait
    of PTB, the recovery that Hermes starts, whether PTB gave up, and the log."""
    failures = {"network": NetworkError("Bad Gateway"), "timeout": TimedOut(), "flood": RetryAfter(3),
                "conflict": Conflict("conflict"), "invalid": TelegramError("Invalid server response"),
                "bad request": BadRequest("wrong"), "forbidden": Forbidden("no"), "token": InvalidToken("no")}
    adapter = adapter_for({})
    adapter._webhook_mode = False
    adapter._start_polling_resilient = AsyncMock(return_value=True)
    adapter._app = SimpleNamespace(updater=None)
    await adapter._start_polling_mode(is_reconnect=True)
    done = asyncio.Event()
    recovered = []

    def recover(loop, coro):
        recovered.append(coro.__name__)
        coro.close()
        done.set()

    remaining = iter(step)

    async def get_updates(**options):
        failure = next(remaining, None)
        if failure:
            raise failures[failure]
        done.set()
        await asyncio.Event().wait()

    adapter._spawn_polling_recovery = recover
    updater = Updater(SimpleNamespace(initialize=AsyncMock(), delete_webhook=AsyncMock(), get_updates=get_updates),
                      asyncio.Queue())
    await updater.initialize()
    waits = []

    async def tick(seconds):
        waits.append(seconds)

    with patch("telegram.ext._utils.networkloop.asyncio.sleep", new=tick), recorded_log(
        TelegramAdapter.__module__
    ) as log, recorded_log("telegram.ext") as library:
        await updater.start_polling(error_callback=adapter._polling_error_callback_ref)
        task = updater._Updater__polling_task
        await asyncio.wait([asyncio.ensure_future(done.wait()), task], return_when=asyncio.FIRST_COMPLETED)
        ended = task.done()
        task.cancel()
    # The rest of a record is the traceback of Python.
    return {"pauses": waits, "recovery": recovered, "has_ended": ended,
            "log": [line.split("\n")[0] for line in log + library]}


def raster(step):
    import hashlib
    from PIL import Image

    source = Path(home.name, step["name"])
    with source.open("wb") as file:
        file.write(bytes.fromhex(step["data"]))
        if size := step.get("size"):
            file.truncate(size)
    adapter = adapter_for({})
    result = {"raster": adapter._sniff_raster_format(str(source))}
    save = Image.Image.save

    def capture(pixels, *args, **kwargs):
        result["pixels"] = hashlib.sha256(pixels.tobytes()).hexdigest()
        result["dimensions"] = pixels.size
        return save(pixels, *args, **kwargs)

    with patch.object(Image.Image, "save", new=capture):
        output = adapter._compress_image_to_jpeg(str(source))
    if output:
        result["jpeg"] = hashlib.sha256(Path(output).read_bytes()).hexdigest()
        Path(output).unlink()
    source.unlink()
    return result



async def stickers(step):
    import plugins.platforms.telegram.adapter as telegram
    from gateway import sticker_cache

    adapter = adapter_for({})
    event = SimpleNamespace(text="")
    fetch = AsyncMock(return_value=(None, b"RIFF0000WEBPSAMPLE"))
    vision = AsyncMock(return_value=json.dumps(step.get("response", {"success": False})))
    if step.get("cached"):
        sticker_cache.cache_sticker_description("sample", **step["cached"])
    events = []
    with patch.object(telegram, "fetch_telegram_file", new=fetch), patch.dict(
        sys.modules, {"tools.vision_tools": SimpleNamespace(vision_analyze_tool=vision)}
    ):
        for fields in step["items"]:
            sticker = SimpleNamespace(**{"file_id":"test", "file_unique_id":"sample", "emoji":"",
                                         "set_name":"", "is_animated":False, "is_video":False,
                                         **fields})
            await adapter._handle_sticker(SimpleNamespace(sticker=sticker), event)
            events.append(event.text)
    entry = sticker_cache.get_cached_description("sample")
    if entry:
        assert entry.pop("cached_at") > 0
    return {"events": events, "downloads": fetch.await_count,
            "prompts": [args.kwargs["user_prompt"] for args in vision.await_args_list], "cache": entry}


async def menu(step):
    api = BotApi(step)
    adapter = adapter_for(step)
    adapter._bot = Bot(token=adapter.config.token, request=api, get_updates_request=api)
    caps, rows = [], step["rows"]
    def commands(*, max_commands):
        caps.append(max_commands)
        return rows[:max_commands], max(0, len(rows) - max_commands)
    config = {"platforms": {"telegram": {"extra": step.get("extra", {})}}}
    for action in step["actions"]:
        if "rows" in action:
            rows = action["rows"]
        with patch("hermes_cli.config.read_raw_config", return_value=config), patch(
            "hermes_cli.commands_platforms.telegram_menu_commands", side_effect=commands
        ), patch("plugins.platforms.telegram.adapter.get_language", return_value=action.get("language", "en")):
            if "chat" in action:
                chat = SimpleNamespace(id=action["chat"], is_forum=action.get("forum", True))
                await adapter._ensure_forum_commands(SimpleNamespace(chat=chat))
            else:
                await adapter._register_command_menu()
    return {"caps": caps, "calls": api.calls}


async def topics(step):
    import hermes_yaml as yaml

    api = BotApi(step)
    profile = Path(os.environ["HERMES_HOME"])/"config.yaml"
    extra = json.loads(json.dumps(step.get("extra", {})))
    if "raw" in step:
        profile.write_text(step["raw"])
    elif "saved" in step:
        profile.write_text(yaml.safe_dump(step["saved"], sort_keys=False, allow_unicode=True))
    def build():
        adapter = adapter_for({"extra": json.loads(json.dumps(extra))})
        adapter._bot = Bot(token=adapter.config.token, request=api, get_updates_request=api)
        return adapter
    adapter = build()
    answers = []
    for op, *args in step["steps"]:
        if op == "setup":
            await adapter._setup_dm_topics()
        elif op == "replace":
            adapter = build()
        elif op == "list":
            answers.append(adapter.configured_channels())
        elif op == "ensure":
            answers.append(await adapter.ensure_dm_topic(*args))
        elif op == "handoff":
            answers.append(await adapter.create_handoff_thread(*args))
        elif op == "rename":
            await adapter.rename_dm_topic(*args)
        elif op == "info":
            answers.append(adapter._get_dm_topic_info(*args))
        elif op == "cache":
            adapter._cache_dm_topic_from_message(*args)
        else:
            raise ValueError(op)
    result = {"calls": api.calls, "answers": answers, "saved": yaml.safe_load(profile.read_text()) if profile.exists() else None}
    if "raw" in step:
        result["raw"] = profile.read_text()
    return result


async def pruning(step):
    removed = []
    result = await outgoing({**step, "pruning": removed})
    result["removed"] = removed
    return result


async def identity(step):
    adapter = adapter_for(step)
    me = AsyncMock()
    if step.get("error"):
        me.side_effect = TimeoutError("identity")
    else:
        me.return_value = SimpleNamespace(username=step.get("handle"))
    adapter._bot = SimpleNamespace(username="ExampleBot", get_me=me)
    adapter._note_bot_username(adapter._bot.username)
    delays = []
    async def tick(delay):
        delays.append(delay)
        if len(delays) > 2:
            raise asyncio.CancelledError
        if len(delays) > 1:
            adapter._polling_teardown_started = True
    with patch("asyncio.sleep", side_effect=tick):
        await adapter._bot_identity_refresh_loop()
    return {"handle": adapter._current_bot_username(), "probes": me.await_count,
            "delay": int(delays[0]), "timeout": int(adapter._BOT_IDENTITY_PROBE_TIMEOUT)}


async def certificate(step):
    from channel_tls import rejecting_server
    from plugins.platforms.telegram.adapter import _shutdown_abandoned_app

    global tls_port
    slept = []
    wait = asyncio.sleep

    async def skip_backoff(delay, *args, **kwargs):
        if delay:
            slept.append([peer.attempts, delay])
        return await wait(0, *args, **kwargs)

    with rejecting_server() as peer, patch("asyncio.sleep", new=skip_backoff):
        tls_port = peer.port
        try:
            extra = {**step.get("extra", {}), "base_url": f"https://127.0.0.1:{peer.port}"}
            adapter = adapter_for({"extra": extra})
            if step["op"] == "connect":
                with patch("gateway.status.publish_runtime_status"):
                    connected = await asyncio.wait_for(adapter.connect(), timeout=15)
                assert not connected
                result = [connected, adapter.fatal_error_code, adapter.fatal_error_message,
                          adapter.fatal_error_retryable]
                await _shutdown_abandoned_app(adapter._app)
            else:
                request, polling = await adapter._build_ptb_requests()
                adapter._bot = Bot(token=adapter.config.token, request=request, get_updates_request=polling,
                                   **bot_api_urls(extra))
                try:
                    result = (await asyncio.wait_for(outgoing(step, adapter), timeout=15))["result"]
                finally:
                    await request.shutdown()
                    await polling.shutdown()
        finally:
            tls_port = None
    return {"attempts": peer.attempts, "waits": slept, "result": result}


async def compare(cases):
    adapter = adapter_for({})
    output = {}
    for work, steps in cases.items():
        answers = []
        for step in steps:
            if work == "markdown":
                answer = adapter.format_message(step)
            elif work == "plain":
                answer = [_strip_mdv2(step), quotable_text(step, mdv2=True)]
            elif work == "empty":
                answer = is_visually_empty(step)
            elif work == "chunks":
                body = adapter.format_message(step["unit"] * step["repeat"])
                answer = split_formatted_mdv2(body, step["limit"], adapter.truncate_message, utf16_len)
            elif work == "rich":
                answer = adapter._rich_message_payload(step)
            elif work == "rich_chunks":
                answer = split_rich_parts(step["text"], step["limit"])
            elif work == "settings":
                with patch.dict(os.environ, step.get("env", {})):
                    answer = settings(adapter_for(step))
            elif work == "group_mentions":
                answer = group_mentions(step)
            elif work == "lock":
                answer = lock(step)
            elif work == "lobby_continuation":
                answer = lobby_continuation(adapter, step)
            elif work == "callback":
                answer = await callback(step)
            elif work == "pickers":
                answer = await pickers(step)
            elif work == "lanes":
                with patch.dict(os.environ, TELEGRAM_ALLOWED_USERS="7"):
                    answer = lanes(step)
            elif work == "heartbeat":
                answer = await heartbeat(step)
            elif work == "deferred":
                with tempfile.TemporaryDirectory(dir=home.name) as state, patch.dict(
                    os.environ, HERMES_HOME=state, HERMES_GATEWAY_LOCK_DIR=state
                ):
                    answer = await deferred(step)
            elif work == "recovery":
                answer = await recovery(step)
            elif work == "polling":
                answer = await polling(step)
            elif work == "raster":
                answer = raster(step)
            elif work == "stickers":
                with tempfile.TemporaryDirectory(dir=home.name) as state, patch.dict(
                    os.environ, HERMES_HOME=state
                ):
                    answer = await stickers(step)
            elif work == "menu":
                answer = await menu(step)
            elif work in {"topics", "topic_flow"}:
                with tempfile.TemporaryDirectory(dir=home.name) as state, patch.dict(
                    os.environ, HERMES_HOME=state
                ):
                    answer = await topics(step)
            elif work == "pruning":
                with tempfile.TemporaryDirectory(dir=home.name) as state, patch.dict(
                    os.environ, step.get("env", {}), HERMES_HOME=state, HERMES_GATEWAY_LOCK_DIR=state
                ):
                    answer = await pruning(step)
            elif work == "identity":
                answer = await identity(step)
            elif work == "certificate":
                with tempfile.TemporaryDirectory(dir=home.name) as state, patch.dict(
                    os.environ, HERMES_HOME=state, HERMES_GATEWAY_LOCK_DIR=state,
                    HERMES_TELEGRAM_DISABLE_FALLBACK_IPS="1"
                ):
                    answer = await certificate(step)
            elif work == "metadata":
                answer = metadata(step)
            elif work == "media_upload":
                answer = await media_upload(step)
            elif work == "lifecycle":
                answer = await lifecycle(step)
            elif work == "held":
                answer = await held(step)
            elif work == "failed_download":
                answer = await failed_download(step)
            elif work == "incoming":
                with patch.dict(os.environ, step.get("env", {})):
                    answer = await incoming(step)
            elif work in {"outgoing", "connect", "settlement"}:
                # The durable flood window from one case must not affect another.
                with tempfile.TemporaryDirectory(dir=home.name) as state, patch.dict(
                    os.environ, step.get("env", {}), HERMES_HOME=state,
                    HERMES_GATEWAY_LOCK_DIR=state
                ):
                    answer = await (outgoing(step) if work == "outgoing" else connect(step))
            elif work == "outage":
                with tempfile.TemporaryDirectory(dir=home.name) as state, patch.dict(
                    os.environ, HERMES_HOME=state, HERMES_GATEWAY_LOCK_DIR=state
                ):
                    answer = await outage(step)
            else:
                raise ValueError(work)
            answers.append(answer)
        output[work] = answers
    return output


def notices():
    from agent import i18n

    keys = (
        "approval.action_once approval.action_session approval.action_always approval.action_deny "
        "approval.resolved_once approval.resolved_session approval.resolved_always approval.resolved_deny "
        "approval.resolved_by_user approval.expired approval.expired_detail "
        "approval.toast_invalid_data approval.toast_already_resolved "
        "slash_confirm.approve_once slash_confirm.always_approve slash_confirm.cancel "
        "slash_confirm.already_resolved slash_confirm.resolved_once slash_confirm.resolved_always "
        "slash_confirm.resolved_cancel user_fallback prompt.other prompt.send prompt.multi_hint "
        "prompt.type_answer prompt.awaiting_typed prompt.invalid_choice prompt.expired_toast "
        "prompt.expired_body prompt.select_one prompt.toggle_failed prompt.selected_count "
        "media.kind_attachment media.kind_photo media.kind_voice media.kind_audio media.kind_video "
        "media.named_suffix media.download_failed"
    ).split()
    names = {key: f"platform.telegram.{key}" for key in keys}
    for key in ("header", "reason_label", "deadline", "default_reason",
                "truncated_deny_only", "truncated_full_above"):
        names[key] = f"gateway.exec_approval.{key}"
    names["unauthorized"] = "gateway.unauthorized.action_notice"
    names["response_as_file"] = "platform.shared.response_as_file"
    for key in "hour_one hour_other minute_one minute_other second_one second_other".split():
        names[key] = f"approval.window.{key}"
    names["smart_deny_line"] = "gateway.exec_approval.smart_deny_line"
    names["admin_only"] = "gateway.unauthorized.admin_only"
    names["not_requester"] = "gateway.exec_approval.not_requester"
    names["not_requester_admins_only"] = "gateway.exec_approval.not_requester_admins_only"
    for group, fields in (
        ("picker", "expired_rerun invalid_selection expired apply_error prev next back cancel more_available title provider_label select_model current_model select_provider unknown_model provider_family invalid_model_index switch_error switch_failed switched invalid_page expired_model provider_not_found switch_anyway confirm_selection group_not_found cancelled"),
        ("gmail_triage", "done_send done_archive done_draft done_spam done_mute done_mute_domain done_trust done_trust_domain done_vip done_vip_domain invalid_data unknown_verb script_missing exit_code failed timed_out error appended_by"),
        ("prompt", "default_hint update_header affirm negate update_sent update_answered affirm_word negate_word"),
    ):
        for field in fields.split():
            names[f"{group}.{field}"] = f"platform.telegram.{group}.{field}"
    for key in "confirm_approve_once confirm_always_approve confirm_cancel prompt_other prompt_expired".split():
        names[f"relay.{key}"] = f"platform.relay.{key}"
    for key in "action_once action_session action_always action_deny".split():
        names[key] = f"gateway.exec_approval.{key}"
    names["picker.page_info"] = "gateway.picker.page_info"
    for scope, fields in (("shared", "title ended submitted_footer input_label"),
                          ("telegram", "body delete_failed")):
        for field in fields.split():
            names[f"vault_code.{field}"] = f"platform.{scope}.vault_code.{field}"
    return {language: {key: i18n.t(name, lang=language) for key, name in names.items()}
            for language in i18n.SUPPORTED_LANGUAGES}


async def serve():
    for line in sys.stdin:
        step = json.loads(line)
        section = step["section"]
        answers = await compare({section: [step["input"]]})
        print(json.dumps(answers[section][0]), flush=True)


if __name__ == "__main__":
    match sys.argv[2]:
        case "notices":
            answers = notices()
        case "serve":
            asyncio.run(serve())
            home.cleanup()
            sys.exit()
        case "macros":
            answers = _MACROS
        case "cases":
            answers = asyncio.run(compare(json.loads(Path(sys.argv[3]).read_text())))
        case _:
            raise ValueError(sys.argv[2])
    print(json.dumps(answers, ensure_ascii=False, indent=2))
    home.cleanup()
