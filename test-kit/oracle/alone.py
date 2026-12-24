#!/usr/bin/env python3
"""One chat app without the rest of the gateway: a person writes, and the bot answers with fixed words.

usage: alone.py PROGRAM [NAME...] [-j N] [--log FOLDER]

Each app runs with the code of Hermes and with Rust, against the same false server, and the results must be the same.
PROGRAM is the test program of ferrmes (`cargo test --lib --no-run`). `src/gateway/live/alone.rs` is the part in Rust.
"""
import argparse
import asyncio
import concurrent.futures as cf
import difflib
import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import time
import traceback
from pathlib import Path

HERE = Path(__file__).resolve().parent
KIT = HERE.parent
CLASSES = {
    "a2a": "adapter:A2AAdapter", "bluebubbles": "adapter:BlueBubblesAdapter", "buzz": "adapter:BuzzAdapter",
    "discord": "adapter:DiscordAdapter", "email": "adapter:EmailAdapter", "google_chat": "adapter:GoogleChatAdapter",
    "irc": "adapter:IRCAdapter", "line": "adapter:LineAdapter", "matrix": "adapter:MatrixAdapter",
    "mattermost": "adapter:MattermostAdapter", "ntfy": "adapter:NtfyAdapter", "photon": "adapter:PhotonAdapter",
    "raft": "adapter:RaftAdapter", "signal": "adapter:SignalAdapter", "simplex": "adapter:SimplexAdapter",
    "slack": "adapter:SlackAdapter", "sms": "adapter:SmsAdapter", "teams": "adapter:TeamsAdapter",
    "telegram": "adapter:TelegramAdapter", "whatsapp": "adapter:WhatsAppAdapter", "whatsapp_cloud": "adapter:WhatsAppCloudAdapter"}
SAY = {
    "MARKDOWN": "# Title\n\n**bold**, *thin*, `code` and a [link](https://example.org/a?b=1&c=2)\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n"
                "```py\nx = 1 < 2 & 3\n```\n- one\n- two\n\n> The end of the marks",
    "LONG": "\n\n".join(" ".join(f"word{number}" for number in range(part * 100, part * 100 + 100)) for part in range(15))}


PLAIN = "buzz", "irc", "line", "ntfy", "photon", "simplex", "teams"  # their check has no name of the app


async def hermes(place, check):
    """The part in Python. It does the same as `alone.rs`."""
    import importlib

    from gateway.config import Platform, load_gateway_config

    def look_up(place):
        module, _, name = place.partition(":")
        return getattr(importlib.import_module(module), name)

    print("CHECKED", look_up(check)(), file=sys.stderr, flush=True)
    adapter = look_up(place)(load_gateway_config().platforms.get(Platform(os.environ["APP"])))

    async def answer(event):
        if "Say " in event.text:
            return os.environ.get("SAY_" + event.text.partition("Say ")[2].strip(), "")
        source = event.source
        return " | ".join([event.text, *map(repr, (
            event.message_type.value, source.chat_type, source.user_id, source.user_name, event.media_types))])

    adapter.set_message_handler(answer)
    print("CONNECTED", await adapter.connect(), file=sys.stderr, flush=True)
    await asyncio.Event().wait()


def place(name):
    return f"plugins.platforms.{name}.{CLASSES[name]}"


def check(name):
    if name == "a2a":
        return "plugins.platforms.a2a:check_requirements"
    return f"plugins.platforms.{name}.adapter:" + ("check_requirements" if name in PLAIN else f"check_{name}_requirements")


def run(name, make, command, log):
    server = make()
    with tempfile.TemporaryDirectory(prefix="alone.", ignore_cleanup_errors=True) as top, open(log, "w") as out:
        settings = {"platforms": {name: server.settings}, **server.more_settings}
        Path(top, "config.yaml").write_text("".join(f"{key}: {json.dumps(value)}\n" for key, value in settings.items()))
        env = {"PATH": f"{server.programs or '/usr/bin'}:{KIT / 'venv/bin'}:{os.environ['PATH']}", "HOME": top, "HERMES_HOME": top, "TZ": "UTC",
               "LANG": "C.UTF-8", "TMPDIR": top, "PYTHONPATH": f"{HERE / 'false_hosts'}:{KIT / 'hermes'}", "GATEWAY_ALLOW_ALL_USERS": "true",
               "HERMES_DISABLE_LAZY_INSTALLS": "1", "FERRMES_HERMES": str(KIT / "venv/bin/hermes"), "APP": name,
               "CLASS": place(name), "CHECK": check(name), "RUST_MIN_STACK": str(8 << 20),  # as the main thread of the real program
               "FERRMES_LOG": os.environ.get("FERRMES_LOG", "warn,ferrmes_objects=debug"),
               **{key: os.environ[key] for key in ("HERMES_RUNTIME_DIR",) if key in os.environ},
               **{f"SAY_{key}": value for key, value in SAY.items()}, **server.env}
        process = subprocess.Popen(command, cwd=top, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=out, start_new_session=True)
        steps = []
        try:
            end = time.monotonic() + 60
            while "CONNECTED" not in Path(log).read_text():
                assert time.monotonic() < end and process.poll() is None, "it did not connect"
                time.sleep(0.1)
            for text, last in ("Hello bot", "Hello bot"), ("Say MARKDOWN", "The end of the marks"), ("Say LONG", "word9 "):
                server.says(text)
                server.wait(last)
                server.rest()
                steps.append(text)
        except Exception:
            steps.append(traceback.format_exc().splitlines()[-1][:300])
        finally:
            process.terminate()
            try:
                process.wait(10)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                steps.append("it did not end")
            result = json.dumps({"steps": steps, "sent": server.sent}).replace(top, "<home>").replace(str(server.port), "<port>")
            result = re.sub(r"(?<=<hermes-)[0-9a-f]{12}(?=@)", "<id>", result)
            server.close()
    return json.loads(result)


def telegram():
    """The false Telegram with the methods of the other false servers."""
    from chat_server import ChatServer
    from telegram import Telegram

    server = Telegram()
    bot = server.bot("1:AAAA")
    server.sent, server.settings, server.env, server.more_settings, server.programs = bot.sent, server.config(bot), {}, {}, None
    server.port, server.says, server.wait, server.rest = server.http.server_port, bot.person(7, "Ann").says, bot.wait, lambda: ChatServer.rest(server)
    return server


def main():
    sys.path.append(str(KIT / "sessions"))
    import chat_server
    import telegram as bot_api
    from false_discord import Discord
    from false_internet import GoogleChat, Teams
    from false_phone_apps import Email, Signal, WhatsApp, WhatsAppCloud
    from false_slack import Slack
    from false_small_apps import BlueBubbles, Irc, Line, Matrix, Ntfy, Photon, SimpleX, Sms
    from false_team_apps import A2A, Buzz, Mattermost

    servers = {"a2a": A2A, "bluebubbles": BlueBubbles, "buzz": Buzz, "discord": Discord, "email": Email, "google_chat": GoogleChat,
               "irc": Irc, "line": Line, "matrix": Matrix, "mattermost": Mattermost, "ntfy": Ntfy, "photon": Photon, "signal": Signal,
               "simplex": SimpleX, "slack": Slack, "sms": Sms, "teams": Teams, "telegram": telegram, "whatsapp": WhatsApp, "whatsapp_cloud": WhatsAppCloud}
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("program", type=Path)
    parser.add_argument("names", nargs="*")
    parser.add_argument("--log", type=Path, default=Path(tempfile.gettempdir(), "ferrmes-alone"))
    parser.add_argument("-j", type=int, default=3)
    args = parser.parse_args()
    args.log.mkdir(exist_ok=True)
    chat_server.PATIENCE = bot_api.PATIENCE = 30
    bad = 0

    def both(name):
        python = [KIT / "venv/bin/python", __file__, "--hermes", place(name), check(name)]
        rust = [args.program.absolute(), "--ignored", "--exact", "--nocapture", "gateway::live::alone::one_chat_app"]
        return [run(name, servers[name], command, args.log / f"{name}.{word}.log") for word, command in (("hermes", python), ("rust", rust))]

    with cf.ThreadPoolExecutor(args.j) as pool:
        names = args.names or [*servers]
        for name, results in zip(names, pool.map(both, names)):
            python, rust = [json.dumps(result, indent=1, ensure_ascii=False, sort_keys=True).splitlines() for result in results]
            bad += python != rust
            print("same     " if python == rust else "DIFFERENT", name, results[1]["steps"], flush=True)
            if python != rust:
                print(*[line[:300] for line in difflib.unified_diff(python, rust, "Hermes", "Rust", lineterm="", n=2)][:60], sep="\n")
    print(f"{len(names) - bad} of {len(names)} are the same")
    return bool(bad)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--hermes"]:
        sys.path.remove(str(HERE))  # the module `telegram` here is not the library
        asyncio.run(hermes(*sys.argv[2:]))
    else:
        sys.exit(main())
