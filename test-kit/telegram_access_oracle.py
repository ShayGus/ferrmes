"""Record what Hermes v1.0.8 decides before a message of a chat app starts a turn.

    telegram_access_oracle.py HERMES tests/gateway/hermes/telegram_access.json > NEW
    telegram_access_oracle.py HERMES tests/gateway/hermes/whatsapp_access.json > NEW

The name of the file begins with the name of the app. `email_access.json`, `sms_access.json` and `whatsapp_access.json`
have the parts that differ for these apps. `relay_access.json` has `keys`, `prompts`, `origins` and `displays` for the
apps that a relay connects, with the name of each one in `platform`, `threads` and `names`. The text below says Telegram
for the app.
Each part of the file is a list of cases, and each case gets `expected`:
  variables  a `.env` file, or `steps` that write and read it again -> the variables that it sets
  profiles   the files and variables of a profile -> the Telegram settings of the gateway
  changes    the files of a start, then files that change while the gateway runs -> what Telegram does, its home channel,
             the mistake in `config.yaml` and the variables. With `"is_live": false`, Telegram has no connection and waits
             for none. With `"turn": true`, a turn starts after the change and reads `.env` again
  chats      the same files, then messages -> what each sender gets, and what stays in the files
  loops      messages of bots at given seconds -> what the guard says
  keys       a sender and a chat -> the session key and the text with the name of the sender
  prompts    a chat -> the "Current Session Context" text
  clocks     `gateway.message_timestamps`, saved messages and a new one -> the texts with the time before them
  voices     voice clips while `stt.enabled` is off -> the note for the model
  origins    a message during a turn -> the text that joins the turn
  displays   a `display` section and the mode of the environment -> what the chat of Telegram shows
  threads    the title of a chat in Discord -> the name that a thread gets, and how the gateway asks for it. `sent` is the
             thread in the result of the answer
  approvals, long_approvals   a command that needs a yes -> the question, also where it is too long for one message
  quotes     an answered text -> the line that names it for the model
  names      the name of a file in the cache and the one of the sender -> the name for the model
  busy_modes the variables and the file of a start, then `/busy` commands and turns -> what a message and a text do during
             a turn, and if the bot says so; at the end also after a new start
  savings    a `config.yaml` and a new value of a command -> what the file says then
  commands   -> the names of all commands: those for a chat app, those of the terminal and the old ones
  menus      the commands of plugins, and `command_menu` -> the menu of the bot
  admins     the settings of a chat app, a sender and a command -> whether the sender may run it
  stores     calls of the pairing store -> their answers and the files
Each case runs in a process of its own with a temporary home. The script opens no connection: the bot only notes what
it would send. A random code becomes CODE. A file whose text starts with `hex:` holds those bytes. A message with
`"turn": false` comes in before a turn reads the variables again.
"""
import asyncio
import json
import logging
import multiprocessing
import os
from pathlib import Path
import re
import stat
import sys
import tempfile
from types import SimpleNamespace

if os.environ.get("PYTHONHASHSEED") != "0":  # the order of a set is in some answers
    os.execve(sys.executable, [sys.executable, "-B", *sys.argv], {**os.environ, "PYTHONHASHSEED": "0"})
root, source = sys.argv[1:]
APP = Path(source).stem.removesuffix("_access")
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(root).resolve()))
temporary = tempfile.TemporaryDirectory()
os.umask(0o022)  # the modes of the files are in some answers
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
from gateway import pairing
from gateway.bot_loop_guard import BotLoopGuard, settings_from_config
from gateway.config import HomeChannel, Platform, load_gateway_config
from gateway.platforms._shared import mark_live_gate_baseline
from gateway.platforms.base import MessageEvent, SendResult
from gateway.session import (SessionContext, SessionSource, build_session_context_prompt, build_session_key,
                             label_shared_sender)
from gateway.session_dm_threads import dm_thread_key_source
from hermes_cli.env_loader import load_hermes_dotenv
from plugins.platforms.email.adapter import EmailAdapter
from plugins.platforms.sms.adapter import SmsAdapter
from plugins.platforms.telegram.adapter import TelegramAdapter
from plugins.platforms.telegram.telegram_live_gates import refresh_telegram_gates
from plugins.platforms.whatsapp.adapter import WhatsAppAdapter
from plugins.platforms.whatsapp_cloud.adapter import WhatsAppCloudAdapter

LOGGERS = ("gateway.config", "gateway.config_env", "gateway.config_loader", "gateway.run", "gateway.authz_mixin",
           "gateway.platforms._shared", "gateway.bot_loop_guard", "gateway.pairing", "gateway.session_dm_threads",
           "gateway.display_config",
           "hermes_cli.config")
PLATFORM = Platform(APP)
VARIABLES = re.compile(f"({APP.upper()}|GATEWAY{'|TWILIO' * (APP == 'sms')})_[A-Z_]+")
lines = []


class Keep(logging.Handler):
    def emit(self, record):
        if record.name.startswith(LOGGERS) and record.levelno >= logging.INFO:
            lines.append(f"{record.levelname} {record.getMessage()}")


def clean(value, home):
    text = json.dumps(value, ensure_ascii=False).replace(str(home), "HOME")
    text = re.sub(rf"(pairing code: `|approve {APP} )[A-Z2-9]{{8}}`", r"\1CODE`", text)
    # The name of the copy of a broken file has the time in it.
    text = re.sub(r"corrupt\.\d{8}-\d{6}", "corrupt.TIME", text)
    return json.loads(text)


def write(home, files):
    for name, text in files.items():
        file = home / name
        file.parent.mkdir(parents=True, exist_ok=True)
        if text is None:
            file.unlink()
        elif text.startswith("hex:"):
            file.write_bytes(bytes.fromhex(text[4:]))
        else:
            file.write_text(text, encoding="utf-8", errors="surrogatepass")


def start(home, case):
    """The files and the variables of a gateway, as its start reads them."""
    write(home, case.get("files", {}))
    os.environ["HERMES_HOME"] = str(home)
    os.environ["HOME"] = str(home.parent)
    if (home / "managed").is_dir():
        os.environ["HERMES_MANAGED_DIR"] = str(home / "managed")
    os.environ.update(case.get("process", {}))
    gateway.run._hermes_home = home
    from hermes_cli import managed_scope
    for name in ("get_managed_dir", "load_managed_config", "load_managed_env"):
        getattr(getattr(managed_scope, name, None), "cache_clear", lambda: None)()
    load_hermes_dotenv(hermes_home=home)
    discover_plugins()  # Hermes knows the apps of each home on their own
    lines.clear()


def variables(home, case):
    start(home, case)
    for step in case.get("steps", []):  # each step is the start of a turn
        write(home, step["files"])
        load_hermes_dotenv(hermes_home=home)
    answer = {name: value for name, value in sorted(os.environ.items()) if name.startswith("X_")}
    if case.get("shows_file"):
        answer["file"] = (home / ".env").read_bytes().hex()
    return answer


def profiles(home, case):
    start(home, case)
    before = dict(os.environ)
    try:
        config = load_gateway_config()
    except Exception as error:
        return {"error": type(error).__name__}
    found = config.platforms.get(PLATFORM)
    answer = {
        "group_sessions_per_user": config.group_sessions_per_user,
        "thread_sessions_per_user": config.thread_sessions_per_user,
        "unauthorized_dm_behavior": config.unauthorized_dm_behavior,
        "unauthorized_dm_decline_message": config.unauthorized_dm_decline_message,
        "quick_commands": config.quick_commands,
        "stt_enabled": config.stt_enabled,
        "connected": PLATFORM in config.get_connected_platforms(),
        "variables": {name: value for name, value in sorted(os.environ.items())
                      if VARIABLES.fullmatch(name) and before.get(name) != value},
    }
    if found is not None:
        channel = found.home_channel
        answer |= {
            "enabled": found.enabled, "token": found.token, "reply_to_mode": found.reply_to_mode,
            "home_channel": channel and [str(channel.chat_id), channel.name, channel.thread_id],
            "gateway_restart_notification": found.gateway_restart_notification,
            "typing_indicator": found.typing_indicator, "typing_status_text": found.typing_status_text,
            "extra": found.extra,
        }
    return {**answer, "logs": lines[:]}


def changes(home, case):
    """The real reconcile of Hermes, with an adapter that connects at once and does nothing."""
    from gateway.run_platform_reconcile import GatewayPlatformReconcileMixin, boot_platform_baseline

    class Runner(GatewayPlatformReconcileMixin):
        _running, adapters = True, {}

        def _multiplex_on(self):
            return False

        def _recover_primary_plugins(self, home):
            return []

        def _reconcile_lock(self):
            return self.lock

        async def _run_housekeeping_in_executor(self, work):
            return work()

        async def _retire_primary_platform(self, platform):
            self.adapters.pop(platform)

        async def _hot_start_primary_platforms(self, items):
            for platform, settings, build_print in items:
                self.config.platforms[platform] = settings
                self._primary_build_prints[platform] = build_print
                self.adapters[platform] = object()

    async def follow():
        runner = Runner()
        runner.lock = asyncio.Lock()
        write(home, case["files"])
        runner._boot_platform_baseline = boot_platform_baseline(home)
        start(home, case)
        runner.config = load_gateway_config()
        await runner._note_boot_platform_signature()
        runner._primary_build_prints = {}
        await runner._hot_start_primary_platforms([
            (platform, settings, runner._primary_build_print(platform, settings))
            for platform, settings in list(runner.config.platforms.items()) if settings.enabled])
        answers = []
        for step in case["steps"]:
            write(home, step["files"])
            if not step.get("is_live", True):
                runner.adapters.clear()
            receipt = await runner.reconcile_profile_platforms(None, reason="watcher")
            did = [word for word in ("started", "restarted", "stopped") if APP in receipt[word]]
            if step.get("turn"):
                load_hermes_dotenv(hermes_home=home)
            settings = runner.config.platforms.get(PLATFORM)
            channel = settings and settings.home_channel
            answers.append({
                "did": did, "home_channel": channel and [str(channel.chat_id), channel.name, channel.thread_id],
                "error": receipt.get("error"),
                "variables": {name: value for name, value in sorted(os.environ.items()) if VARIABLES.fullmatch(name)}})
        return answers

    return asyncio.run(follow())


def sender(data):
    fields = {"platform": APP, "chat_id": "100", **data}
    relay = fields.pop("relay", False)
    origin = SessionSource(platform=Platform(fields.pop("platform")), **fields)
    origin.delivered_via_upstream_relay = relay
    return origin


def connected_whatsapp(config):
    adapter = WhatsAppAdapter(config.platforms[PLATFORM])
    adapter._register_lid_mapping_dir(adapter._profile_home, adapter._session_path)  # as its connection does
    return adapter


def chats(home, case):
    start(home, case)
    for user in case.get("approved", []):  # `hermes pairing approve` runs in a process of its own
        pairing.PairingStore()._approve_user(APP, user)
    config = load_gateway_config()
    runner = object.__new__(gateway.run.GatewayRunner)
    runner.config = config
    if APP == "whatsapp":
        adapter = connected_whatsapp(config)
    else:
        adapter = {
            "email": EmailAdapter,
            "sms": SmsAdapter,
            "telegram": TelegramAdapter,
            "whatsapp_cloud": WhatsAppCloudAdapter,
        }[APP](config.platforms[PLATFORM])
    sent = []

    async def send(chat_id, content, reply_to=None, metadata=None):
        sent.append([str(chat_id), content])
        return SendResult(success=True, message_id="1")

    adapter.send = send
    runner.adapters = {PLATFORM: adapter}
    runner.pairing_store = pairing.PairingStore()
    runner._scale_to_zero_note_real_inbound = lambda: None
    guard_clock = [1000.0]
    runner._bot_loop_guard = BotLoopGuard(clock=lambda: guard_clock[0])
    if APP not in ("whatsapp", "whatsapp_cloud"):  # its adapter is not a live gate adapter
        mark_live_gate_baseline(adapter)
    lines.clear()
    answers = []
    for step in case["steps"]:
        write(home, step.get("files", {}))
        if step.get("turn", True):  # a turn of another message started since the last step
            load_hermes_dotenv(hermes_home=home)
        if APP == "telegram":
            refresh_telegram_gates(adapter)
        guard_clock[0] += step.get("after", 0)
        sent.clear()
        origin = sender(step["source"])
        event = MessageEvent(text=step.get("text", "hello"), source=origin)
        admitted = asyncio.run(runner._hm_admit_event(event)) is not None
        answers.append({"admitted": admitted, "sent": sent[:]})
        if step.get("shows_privacy"):  # `gateway/run_turn_prepare.py` reads it so for each message
            privacy = gateway.run._load_gateway_config().get("privacy") or {}
            answers[-1]["hides_ids"] = bool(privacy.get("redact_pii", False))
    env = home / ".env"
    return {"steps": answers, "logs": lines[:], "env": env.read_text() if env.exists() else None}


def loops(home, case):
    clock = [0.0]
    settings = settings_from_config({"gateway": {"bot_loop_guard": case.get("settings")}})
    guard = BotLoopGuard(settings=lambda: settings, clock=lambda: clock[0])
    answers = []
    for step in case["steps"]:
        clock[0] = step["at"]
        chat = step.get("chat", "1")
        do = step["do"]
        if do == "message":
            answer = guard.admit(chat)[1] if step.get("bot", True) else "ok"
            if answer in ("ok", "disabled"):
                chain = guard.chain_admit(chat, step.get("sender", "b"), step.get("text", ""), is_bot=step.get("bot", True))
                answer = [chain[0], chain[1] if not chain[0] else ""]
            else:
                answer = [False, answer]
        elif do == "blocked":
            answer = guard.blocked(chat)
        elif do == "reply":
            answer = guard.note_reply(chat, step["sender"])
        elif do == "finished":
            answer = guard.settle_turn(chat, {"completed": True})
        else:
            guard.hold(chat, seconds=step.get("seconds"))
            answer = None
        answers.append(answer)
    return answers


def keys(home, case):
    write(home, case.get("files", {}))
    os.environ.update(HERMES_HOME=str(home), HOME=str(home.parent))
    if "session_path" in case:
        from gateway.whatsapp_identity import register_bridge_session_dir
        register_bridge_session_dir(home, home / case["session_path"])
    profile = {"group_sessions_per_user": case.get("group", True), "thread_sessions_per_user": case.get("thread", False)}
    origin = sender(case["source"])
    routing = SimpleNamespace(is_topic_mode_enabled=lambda **_: case.get("topic_mode", False))
    keyed = dm_thread_key_source(origin, case.get("extra", {}), SimpleNamespace(routing=routing))
    return {"key": build_session_key(keyed, profile=case.get("profile"), **profile),
            "text": label_shared_sender(origin, "hello", **profile), "logs": lines[:]}


def prompts(home, case):
    start(home, case)
    context = SessionContext(
        source=sender(case["source"]), connected_platforms=[Platform(name) for name in case.get("connected", [])],
        home_channels={Platform(name): HomeChannel(platform=Platform(name), chat_id=chat, name=title)
                       for name, chat, title in case.get("home_channels", [])},
        shared_multi_user_session=case.get("shared", False))
    return build_session_context_prompt(context, redact_pii=case.get("hides_ids", False))


def origins(home, case):
    (home / "config.yaml").write_text(f"privacy:\n  redact_pii: {str(case.get('hides_ids', False)).lower()}\n")
    gateway.run._hermes_home = home
    runner = object.__new__(gateway.run.GatewayRunner)
    runner.config = SimpleNamespace(group_sessions_per_user=case.get("group", True), thread_sessions_per_user=False,
                                    multiplex_profiles=False)
    event = MessageEvent(text=case["text"], source=sender(case["source"]), message_id=case.get("message_id"))
    return runner._steer_text_with_origin(event.text, event)


def displays(home, case):
    from gateway.display_config import resolve_display_setting, resolve_tool_progress
    from gateway.runtime_footer import resolve_footer_config
    config, app = {"display": case["display"]}, case.get("platform", APP)
    names = ("tool_progress", "tool_progress_grouping", "show_reasoning", "reasoning_style", "tool_preview_length",
             "interim_assistant_messages", "suppress_warning_notifications", "long_running_notifications",
             "busy_ack_detail", "busy_steer_ack_enabled", "cleanup_progress", "friendly_tool_labels")
    names += ("live_status",) * (APP == "relay")
    lines.clear()
    mode = resolve_tool_progress(config, app, case.get("mode"))[0]
    answer = {name: resolve_display_setting(config, app, name) for name in names}
    # `gateway/run_turn.py` gives these casts and this default.
    answer["tool_preview_length"] = max(int(answer["tool_preview_length"] or 0), 0)
    labels = answer["friendly_tool_labels"]
    answer["friendly_tool_labels"] = True if labels is None else bool(labels)
    answer["thinking_progress"] = bool(resolve_display_setting(config, app, "thinking_progress", False))
    footer = resolve_footer_config(config, app)
    return {**answer, "mode": mode, "footer": [footer["enabled"], footer["fields"]], "logs": lines[:]}


def threads(home, case):
    asked = []

    async def rename(thread, name, **more):
        asked.append([thread, name, more])
        return True

    async def wait(chat, timeout):
        return case.get("sent") and (case["sent"], "")

    runner = object.__new__(gateway.run.GatewayRunner)
    adapter = SimpleNamespace(rename_thread=rename, auto_thread_info_for_chat=lambda chat: None, wait_for_auto_thread_info=wait)
    runner.adapters = {PLATFORM: adapter}
    runner._delivery_adapter_for = lambda _: adapter
    origin = sender(case["source"])
    if runner._is_discord_auto_thread_lane(origin) or runner._is_relay_discord_channel_lane(origin):
        known = None if runner._is_discord_auto_thread_lane(origin) else runner._relay_auto_thread_info(origin)
        asyncio.run(runner._rename_discord_auto_thread_for_session_title(origin, "s", case["title"], known))
    return asked


def quotes(home, case):
    from gateway.inbound_reply_context import reply_pointer
    return reply_pointer(case["text"], own_message=case.get("own", False))


def names(home, case):
    return gateway.run.GatewayRunner._inbound_attachment_display_name(case["path"], case.get("original", ""))[0]


def contexts(home, case):
    rows = [{"role": role, "content": text, **({"observed": True} if kind == "overheard" else {})}
            for role, kind, text in case["chat"]]
    history, overheard = gateway.run._build_gateway_agent_history(rows, channel_prompt=case.get("prompt"))
    message = gateway.run._wrap_current_message_with_observed_context(case["text"], overheard)
    return {"history": [[row["role"], row["content"]] for row in history], "message": message}


def times(home, case):
    from gateway.message_timestamps import strip_leading_message_timestamps
    return strip_leading_message_timestamps(case["text"])[0]


def clocks(home, case):
    from gateway.message_timestamps import render_user_content_with_timestamp
    from hermes_time import get_timezone
    os.environ["HERMES_TIMEZONE"] = case["zone"]
    is_on = gateway.run._message_timestamps_enabled(case["settings"])
    rows = [{"role": "user", **row} for row in case.get("chat", [])]
    history, _ = gateway.run._build_gateway_agent_history(rows, inject_timestamps=is_on)
    text, sent_at = case.get("message", ["", None])
    return {"is_on": is_on, "history": [[row["content"], row.get("api_content") or row["content"]] for row in history],
            "message": render_user_content_with_timestamp(text, sent_at, tz=get_timezone()) if is_on else text}


def voices(home, case):
    write(home, case["files"])
    runner = object.__new__(gateway.run.GatewayRunner)
    runner.config = SimpleNamespace(stt_enabled=False)
    clips = [str(home / clip) for clip in case["clips"]]
    return asyncio.run(runner._enrich_message_with_transcription("", clips))[0]


def failures(home, case):
    """The answers of a model server that failed, and other texts of an answer."""
    return gateway.run._sanitize_gateway_final_response("telegram", case["text"])


def statuses(home, case):
    return gateway.run._prepare_gateway_status_message("telegram", "status", case["text"])


def nothings(home, case):
    """The end of a turn without a text."""
    return gateway.run._normalize_empty_agent_response(case["end"], case.get("response", ""))


def thoughts(home, case):
    display = {"show_reasoning": True, "reasoning_style": case.get("style", "code")}
    (home / "config.yaml").write_text(json.dumps({"display": display}))
    gateway.run._hermes_home = home
    runner = object.__new__(gateway.run.GatewayRunner)
    return runner._hmwa_reasoning_block({"last_reasoning": case["text"]}, "Yes.",
                                        SessionSource(platform=Platform.TELEGRAM, chat_id="1"), False)


def footers(home, case):
    from gateway.runtime_footer import format_runtime_footer
    os.environ["HOME"] = "/home/ann"
    return format_runtime_footer(**case["facts"], fields=case["fields"])


def tool_lines(home, case):
    """The lines that a chat shows for the calls of one turn."""
    from queue import SimpleQueue

    from agent import display
    from gateway.run_turn_progress import GatewayTurnProgressMixin
    from tools.registry import discover_builtin_tools
    discover_builtin_tools()  # a tool brings its emoji
    display.set_tool_preview_max_len(case.get("length", 40))
    display.set_friendly_tool_labels(case.get("friendly", True))
    turn = object.__new__(GatewayTurnProgressMixin)
    queue = SimpleQueue()
    turn._ctx = SimpleNamespace(progress_mode=case.get("mode", "all"), last_was_terminal_block=[False],
                                progress_queue=queue, source=None)
    adapter = object.__new__(TelegramAdapter)
    turn._runner = SimpleNamespace(_delivery_adapter_for=lambda source: adapter)
    shown = []
    for name, args in case["calls"]:
        line = turn._progress_build_message(name, display.build_tool_preview(name, args) or "", args)
        shown.append(queue.get() if line is None else line)
    return shown


def words(home, case):
    from approval.slash_confirm import typed_choice
    return typed_choice(case["text"])


def approvals(home, case):
    from approval import context
    context._get_approval_config = lambda: {"timeout": case.get("timeout", 300)}
    given = {name: case[name] for name in ("allow_permanent", "allow_session", "smart_denied") if name in case}
    return gateway.run._format_exec_approval_fallback(case["command"], case["reason"], "/", **given)


def long_approvals(home, case):
    """The question where the usual one is too long for one message."""
    from approval import context
    from gateway.platforms import base_exec_approval
    from gateway.platforms.base import utf16_len
    from gateway.run_turn_runner_approval_text import _cutting_text_prompt
    header = base_exec_approval.ea_header_text().replace("Hermes", "ferrmes")  # its length moves the place of the cut
    base_exec_approval.ea_header_text = lambda: header
    context._get_approval_config = lambda: {"timeout": 300}
    adapter = SimpleNamespace(max_message_length_for_chat=lambda chat: 4096,
                              message_len_fn_for_chat=lambda chat: utf16_len)
    given = {name: case[name] for name in ("allow_permanent", "allow_session", "smart_denied") if name in case}
    return list(_cutting_text_prompt(adapter, "1", case["start"] + case["command"] * case["times"], case["reason"], "/", **given))


def messages(home, case):
    """The whole text that the model gets for a message."""
    import asyncio

    from gateway.platforms.base import MessageType
    given = dict(case["event"])
    source = sender(given.pop("source"))
    event = MessageEvent(source=source, message_type=MessageType(given.pop("type", "text")), **given)
    runner = object.__new__(gateway.run.GatewayRunner)
    runner.config = SimpleNamespace(group_sessions_per_user=True, thread_sessions_per_user=False,
                                    multiplex_profiles=False, stt_enabled=True)
    runner.adapters = {}
    runner._consume_pending_native_image_paths = lambda key: []

    async def look(**kwargs):  # ferrmes has no tool for images
        return '{"success": false}'

    async def with_images(source, key, text, images):
        return await runner._enrich_message_with_vision(text, images)

    async def listen(path, *tools):  # and none for speech
        return None, runner._untranscribed_audio_note(path)

    async def as_they_are(source, key, sounds, videos):
        return sounds, videos

    import tools.vision_tools
    tools.vision_tools.vision_analyze_tool = look
    runner._enrich_inbound_images = with_images
    runner._transcribe_one_clip = listen
    runner._route_inbound_native_media = as_they_are
    return asyncio.run(runner._prepare_inbound_message_text(event=event, source=source, history=[],
                                                            session_key="agent:main:telegram:dm:1"))


def busy_modes(home, case):
    """What a message and a text do during a turn, after each step. The last answer is that of a new start."""
    import asyncio

    before = dict(os.environ)

    def begin(files):
        start(home, {**case, "files": files})
        gateway.run._bridge_config_to_env(gateway.run._load_bridge_config(home / "config.yaml"))
        runner = object.__new__(gateway.run.GatewayRunner)
        runner.session_store, runner.config, runner.adapters = None, None, {}
        runner._busy_input_mode, runner._busy_text_mode = runner._load_busy_input_mode(), runner._load_busy_text_mode()
        return runner

    def told(runner):
        # As `gateway/run_busy.py` asks before it answers.
        says_so = os.environ.get("HERMES_GATEWAY_BUSY_ACK_ENABLED", "true").lower() == "true"
        return [runner._busy_input_mode, runner._busy_text_mode, says_so]

    runner = begin(case["files"])
    answer = [told(runner)]
    for step in case["steps"]:
        if step == "turn":
            gateway.run._reload_runtime_env_preserving_config_authority()
        else:
            event = MessageEvent(text=f"/busy {step}", source=sender({"user_id": "7"}))
            asyncio.run(runner._handle_busy_command(event))
        answer.append(told(runner))
    os.environ.clear()
    os.environ.update(before)
    return [*answer, told(begin({}))]


def savings(home, case):
    """What `config.yaml` says after a command changed a setting."""
    import gateway.run
    from gateway.slash_commands_model import GatewayModelCommandsMixin as Commands
    from utils.files import fast_safe_load

    file = home / "config.yaml"
    if case["config"] is not None:
        file.write_text(case["config"])
    os.environ["HERMES_HOME"] = str(home)
    gateway.run._hermes_home = home
    saved = Commands._save_gateway_config_key(SimpleNamespace(), case["key"], case["value"])
    text = file.read_text()
    return [saved, fast_safe_load(text), re.findall("#.*", text)]


def commands(home, case):
    start(home, case)
    from hermes_cli import commands
    terminal = {name for command in commands.COMMAND_REGISTRY for name in (command.name, *command.aliases)}
    return {"chats": sorted(commands.GATEWAY_KNOWN_COMMANDS), "terminal": sorted(terminal - commands.GATEWAY_KNOWN_COMMANDS),
            "retired": sorted(commands.RETIRED_COMMANDS)}


def menus(home, case):
    start(home, case)
    from hermes_cli import commands_platforms, plugins
    plugins.get_plugin_commands = lambda: case["commands"]
    return commands_platforms.telegram_menu_commands(case.get("most", 100))[0]


def admins(home, case):
    from gateway.slash_access import policy_for_source
    start(home, case)
    config = load_gateway_config()
    if APP == "whatsapp":
        connected_whatsapp(config)
    return [policy_for_source(config, sender(step["source"])).can_run(step["source"].get("user_id"), step["command"])
            for step in case["steps"]]


def stores(home, case):
    start(home, case)
    clock = [1_767_225_600.0]
    pairing.time = SimpleNamespace(time=lambda: clock[0], monotonic=__import__("time").monotonic,
                                   sleep=__import__("time").sleep)
    store = pairing.PairingStore()
    codes, answers = {}, []
    for step in case["steps"]:
        do, platform, user = step["do"], step.get("platform", APP), step.get("user", "")
        clock[0] += step.get("after", 0)
        if do == "write":
            write(home, step["files"])
            answer = None
        elif do == "generate":
            code = store.generate_code(platform, user, step.get("name", ""))
            codes[user] = code
            answer = code is not None
        elif do in ("approve", "approve_request"):
            code = step["code"] if "code" in step else codes[user]
            if step.get("spaced"):
                code = f" {code[:4].lower()} {code[4:]} "
            if do == "approve_request":
                pending = [entry for entry in store.list_pending(platform) if entry["user_id"] == user]
                code = step["code"] if "code" in step else pending[0]["request_id"]
                answer = store.approve_request(platform, code)
            else:
                answer = store.approve_code(platform, code)
        elif do == "revoke":
            answer = store.revoke(platform, user)
        elif do == "is_approved":
            answer = store.is_approved(platform, user)
        elif do == "pending":
            rows = store.list_pending()
            answer = sorted([row["platform"], row["user_id"], row["user_name"], row["age_minutes"]] for row in rows)
        elif do == "approved":
            rows = store.list_approved()
            answer = sorted([row["platform"], row["user_id"], row.get("user_name", "")] for row in rows)
        elif do == "clear":
            answer = store.clear_pending()
        elif do == "locked":
            answer = store._is_locked_out(platform)
        elif do == "limited":
            answer = store._is_rate_limited(platform, user)
        elif do == "decline":
            answer = store.record_decline(platform, user)
        elif do == "declined":
            answer = store.has_recent_decline(platform, user)
        else:
            raise ValueError(do)
        answers.append(answer)
    files = {}
    for file in sorted(home.rglob("*")):
        name = str(file.relative_to(home))
        if file.is_file() and ("pairing" in name or name == ".env"):
            mode = oct(stat.S_IMODE(file.stat().st_mode))
            text = file.read_text(errors="replace")
            if "-pending" in name or name.endswith(".lock"):
                text = None  # the ids and the hashes are random
            files[name] = [mode, text]
    return {"steps": answers, "files": files, "logs": lines[:]}


def answer(task):
    part, case = task
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder) / "home"
        home.mkdir()
        logging.disable(logging.NOTSET)
        logging.getLogger().handlers[:] = [Keep()]
        logging.getLogger().setLevel(logging.INFO)
        return clean(globals()[part](home, case), home)


cases = json.loads(Path(source).read_text())
tasks = [(part, case) for part, rows in cases.items() for case in rows]
# A case changes the variables and the modules of its process, so each one gets a new process.
with multiprocessing.get_context("fork").Pool(min(8, os.cpu_count()), maxtasksperchild=1) as pool:
    for (_, case), expected in zip(tasks, pool.map(answer, tasks, chunksize=1)):
        case["expected"] = expected
parts = (f'"{part}": [\n' + ",\n".join(json.dumps(case) for case in rows) + "\n]" for part, rows in cases.items())
print("{" + ",\n".join(parts) + "}", file=answers)
