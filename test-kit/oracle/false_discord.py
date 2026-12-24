"""A false Discord, for a chat between one person and the bot."""
import json
import time
from datetime import UTC, datetime

from chat_server import PATIENCE, ChatServer

ANN = {"id": "700000000000000007", "username": "ann", "global_name": "Ann", "discriminator": "0", "avatar": None}
BOT = {"id": "700000000000000001", "username": "test_bot", "global_name": None, "discriminator": "0", "avatar": None,
       "bot": True}
APP, CHAT = "700000000000000002", "700000000000000003"


class Discord(ChatServer):
    TIMES, MESSAGES = r"(?<!\d)\d{19}(?!\d)", ("send", "edit", "answer")
    BEFORE = "api/v10/"  # the library of Python gets the address of this server without it

    def __init__(self):
        super().__init__()
        self.last, self.messages, self.number, self.commands = 0, {}, 0, []
        # The first name is for Hermes (see `false_hosts`), the second one for ferrmes.
        here = f"http://127.0.0.1:{self.port}"
        self.env = {"FALSE_DISCORD": here, "FERRMES_FALSE_HOSTS": json.dumps({"discord.com": here, "gateway.discord.gg": here})}
        self.settings = {"enabled": True, "token": "discord-1"}

    def command_id(self):
        """A new name for a command. The bot never writes it, and the number of commands says nothing about its messages."""
        self.last += 1
        return str((int(time.time() * 1000) - 1420070400000) << 22 | self.last)

    def id(self):
        """A new name. It has the time in it."""
        return self.name(self.command_id())

    def talk(self, line):
        line.send({"op": 10, "d": {"heartbeat_interval": 41250}, "s": None, "t": None})
        for message in line:
            if message["op"] == 1:
                line.send({"op": 11, "d": None, "s": None, "t": None})
            elif message["op"] == 2:
                self.line = line
                self.happens("READY", {
                    "v": 10, "user": BOT, "guilds": [], "session_id": "s", "resume_gateway_url": f"ws://127.0.0.1:{self.port}",
                    "application": {"id": APP, "flags": 0}})
                with self.change:
                    self.change.notify_all()
            else:
                self.asks(message)

    def asks(self, message):
        """What the bot wants besides its start."""

    def happens(self, kind, what):
        self.number += 1
        self.line.send({"op": 0, "t": kind, "s": self.number, "d": what})

    def message(self, author, number, **more):
        return {"id": number, "channel_id": CHAT, "author": author, "content": "", "edited_timestamp": None, "tts": False,
                "timestamp": datetime.now(UTC).isoformat(), "mention_everyone": False, "mentions": [], "mention_roles": [],
                "attachments": [], "embeds": [], "components": [], "pinned": False, "type": 0, "channel_type": 1, **more}

    def answer(self, method, path, given):
        match [method, *path.split("/")]:
            case ["GET", "users", "@me"]:
                return 200, BOT
            case ["GET", "oauth2", "applications", "@me"] | ["GET", "applications", "@me"]:
                return 200, {"id": APP, "name": "Bot", "icon": None, "description": "", "bot_public": True,
                             "bot_require_code_grant": False, "summary": "", "verify_key": "", "team": None,
                             "owner": ANN, "flags": 0}
            case ["GET", "applications", _, "commands"]:
                return 200, self.commands
            case ["PUT", "applications", _, "commands"]:
                self.commands = [{"application_id": APP, "version": "1", "id": self.command_id(), **one} for one in given["list"]]
                return 200, self.commands
            case ["POST", "applications", _, "commands"]:
                self.commands.append({"application_id": APP, "version": "1", "id": self.command_id(), **given})
                return 201, self.commands[-1]
            case ["GET", "channels", number]:
                return 200, {"id": number, "type": 1, "recipients": [ANN], "last_message_id": None}
            case ["POST", "users", "@me", "channels"]:
                return 200, {"id": CHAT, "type": 1, "recipients": [ANN], "last_message_id": None}
            case ["GET", "channels", _, "messages"]:
                return 200, []
            case ["GET", "channels", _, "messages", number]:
                return 200, self.messages[number]
            case ["POST", "channels", _, "typing"]:
                return 204, None
            case ["POST", "channels", _, "messages"]:
                found = self.messages[number] = self.message(BOT, number := self.id(), **self.kept(given))
                self.note("send", **given)
                return 200, found
            case ["PATCH", "channels", _, "messages", number]:
                self.messages[number] |= self.kept(given)
                self.note("edit", message=number, **given)
                return 200, self.messages[number]
            case ["POST", "interactions", number, _, "callback"]:
                self.note("answer", **given)
                return 200, {"interaction": {"id": number, "type": 3, "response_message_loading": False,
                                             "response_message_ephemeral": False}, "resource": {"type": given["type"]}}
            case [_, "webhooks", *_]:
                self.note("answer", **given)
                return 200, self.message(BOT, self.id(), **self.kept(given))
        self.note(f"{method} {path}", **given)
        return 204, None

    @staticmethod
    def kept(given):
        given.pop("nonce", None)  # a new one in each run
        return {name: given[name] for name in ("content", "components", "embeds") if given.get(name)}

    def says(self, text):
        with self.change:
            assert self.change.wait_for(lambda: self.line, 60), "the gateway did not connect"
            number = self.id()
            self.messages[number] = message = self.message(ANN, number, content=text)
        self.happens("MESSAGE_CREATE", message)

    def _acts(self, kind, data, **more):
        with self.change:
            number = self.id()
        self.happens("INTERACTION_CREATE", {
            "id": number, "application_id": APP, "type": kind, "data": data, "channel_id": CHAT, "token": "t", "version": 1,
            "channel": {"id": CHAT, "type": 1, "recipients": [ANN]}, "user": ANN, "locale": "en-US", "entitlements": [],
            "authorizing_integration_owners": {}, "context": 1, "app_permissions": "0", "attachment_size_limit": 10485760,
            **more})

    def uses(self, name, **options):
        def known():
            return next((command for command in self.commands if command["name"] == name), None)
        with self.change:
            assert self.change.wait_for(known, PATIENCE), f"the bot has no command {name!r}: {self.commands}"
        self._acts(2, {"id": known()["id"], "name": name, "type": 1,
                       "options": [{"name": option, "type": 3, "value": value} for option, value in options.items()]})

    def presses(self, label):
        """Presses the button with this text in the last message that has one."""
        time.sleep(1)  # as a person does
        message = next(message for message in reversed(self.messages.values()) if message["components"])
        button = next(button for row in message["components"] for button in row["components"] if label in button.get("label", ""))
        self._acts(3, {"component_type": 2, "custom_id": button["custom_id"]}, message=message)
