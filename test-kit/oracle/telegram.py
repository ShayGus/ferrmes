"""A false Telegram. It has the part of the Bot API that the gateway of Hermes uses for a chat with one person."""
import json
import threading
import time
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PATIENCE = 60


class Bot:
    """One bot. `ann.says("Hello")` sends it a message, and `sent` has everything that the bot sent."""

    def __init__(self, server, token):
        self.server, self.token = server, token
        self.sent, self.inbox, self.last = [], [], 0

    def number(self):
        self.last += 1
        return self.last

    def person(self, number, name):
        return Person(self, number, name)

    def wait(self, text, count=1):
        """The message with this text. `count` says which one."""
        def found():
            return [message for message in self.sent if text in json.dumps(message, ensure_ascii=False)][count - 1:]
        with self.server.change:
            assert self.server.change.wait_for(found, PATIENCE), f"the bot did not send {text!r}: {self.sent}"
            return found()[0]

    def answer(self, method, given):
        if method == "getme":
            return {"id": 1, "is_bot": True, "first_name": "Bot", "username": "test_bot", "can_join_groups": True,
                    "can_read_all_group_messages": True, "supports_inline_queries": False}
        if method == "getupdates":
            first = int(given.get("offset") or 0)
            def new():
                return [update for update in self.inbox if update["update_id"] >= first]
            self.server.change.wait_for(new, min(float(given.get("timeout") or 0), 5))
            return new()
        if method == "getwebhookinfo":
            return {"url": "", "has_custom_certificate": False, "pending_update_count": 0}
        if method == "sendchataction" or not method.startswith(("send", "edit")):
            return True
        number = int(given.get("message_id") or self.number())
        self.sent.append({"do": method, "number": number, **given})
        self.server.change.notify_all()
        return {"message_id": number, "date": int(time.time()), "text": given.get("text", "x"),
                "chat": {"id": int(given["chat_id"]), "type": "private"}}


class Person:
    """Someone who writes to the bot."""

    def __init__(self, bot, number, name):
        self.bot, self.user = bot, {"id": number, "is_bot": False, "first_name": name}
        self.chat = {"id": number, "type": "private", "first_name": name}

    def _update(self, **content):
        with self.bot.server.change:
            number = self.bot.number()
            for value in content.values():
                value.setdefault("message_id" if "chat" in value else "id", number if "chat" in value else str(number))
            self.bot.inbox.append({"update_id": number, **content})
            self.bot.server.change.notify_all()

    def says(self, text):
        self._update(message={"date": int(time.time()), "chat": self.chat, "from": self.user, "text": text})

    def presses(self, message, label):
        """Presses the button with this text."""
        keys = message["reply_markup"]
        keys = json.loads(keys) if type(keys) is str else keys
        time.sleep(1)  # as a person does. Hermes expects a press only after it knows that the message was sent
        data = next(key["callback_data"] for row in keys["inline_keyboard"] for key in row if label in key["text"])
        self._update(callback_query={"chat_instance": "1", "from": self.user, "data": data, "message": {
            "message_id": message["number"], "date": int(time.time()), "chat": self.chat, "text": message["text"]}})


class Telegram:
    def __init__(self):
        self.change, self.bots = threading.Condition(), {}
        telegram = self

        class Handler(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *_):
                pass

            def do_POST(self):
                body = self.rfile.read(int(self.headers.get("content-length") or 0))
                given = json.loads(body) if "json" in self.headers.get("content-type", "") else {
                    name: values[0] for name, values in urllib.parse.parse_qs(body.decode()).items()}
                _, bot, method = self.path.split("?")[0].split("/")
                with telegram.change:
                    result = telegram.bots[bot.removeprefix("bot")].answer(method.lower(), given)
                answer = json.dumps({"ok": True, "result": result}).encode()
                self.send_response(200)
                self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(answer)))
                self.end_headers()
                self.wfile.write(answer)

            do_GET = do_POST

        self.http = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.http.daemon_threads = True
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def bot(self, token):
        self.bots[token] = Bot(self, token)
        return self.bots[token]

    def config(self, bot, **more):
        """The settings of a gateway with this bot."""
        url = f"http://127.0.0.1:{self.http.server_port}/bot"
        return {"enabled": True, "token": bot.token, "extra": {"base_url": url, "base_file_url": url, **more}}

    def close(self):
        self.http.shutdown()
        self.http.server_close()
