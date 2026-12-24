"""A false Telegram. It has the part of the Bot API that the gateway of Hermes uses for chats with some people."""
import email
import hashlib
import json
import threading
import time
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PATIENCE = 60


class Refusal(Exception):
    """The answer of Telegram to a call that it does not do: its code, its reason and more about it."""


class Bot:
    """One bot. `ann.says("Hello")` sends it a message, and `sent` has everything that the bot sent.

    `files` has the bytes of each file that a person sent, by its number. `also` names more calls that `sent` shows, in
    small letters. `troubles` has pairs of a word and a refusal: the next message with this word gets the refusal."""

    def __init__(self, server, token):
        self.server, self.token = server, token
        self.sent, self.inbox, self.last = [], [], 0
        self.files, self.also, self.troubles = {}, (), []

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
        if method == "getfile":
            name = given["file_id"]
            return {"file_id": name, "file_unique_id": name, "file_size": len(self.files[name]), "file_path": f"files/{name}"}
        if method == "sendchataction" or not method.startswith(("send", "edit")):
            if method in self.also:
                self.sent.append({"do": method, **given})
                self.server.change.notify_all()
            return True
        for trouble in self.troubles:
            if trouble[0] in json.dumps(given, ensure_ascii=False):
                self.troubles.remove(trouble)
                self.sent.append({"do": method, "refused": trouble[1:], **given})
                self.server.change.notify_all()
                raise Refusal(*trouble[1:])
        chat = {"id": int(given["chat_id"]), "type": "private"}
        if chat["id"] < 0:
            chat |= {"type": "supergroup", "title": "Team"}
        place = {name: int(given[name]) for name in ("message_thread_id",) if given.get(name)}
        if method == "sendmediagroup":
            media = given["media"] if type(given["media"]) is list else json.loads(given["media"])
            numbers = [self.number() for _ in media]
            self.sent.append({"do": method, "numbers": numbers, **given})
            self.server.change.notify_all()
            return [{"message_id": number, "date": int(time.time()), "chat": chat, **place} for number in numbers]
        number = int(given.get("message_id") or self.number())
        self.sent.append({"do": method, "number": number, **given})
        self.server.change.notify_all()
        return {"message_id": number, "date": int(time.time()), "text": given.get("text", "x"), "chat": chat, **place}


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
        self.sends(text=text)

    def sends(self, chat=None, kind="message", **content):
        """Sends a message with anything in it. `kind` can say that it changes an older one."""
        self._update(**{kind: {"date": int(time.time()), "chat": chat or self.chat, "from": self.user, **content}})

    def file(self, name, content, **more):
        """What a message says about a file of this person."""
        self.bot.files[name] = content
        return {"file_id": name, "file_unique_id": name, "file_size": len(content), **more}

    def reacts(self, message, *signs, chat=None):
        """Puts these signs on a message of the bot, in place of older ones."""
        new = [{"type": "emoji", "emoji": sign} for sign in signs]
        with self.bot.server.change:
            self.bot.inbox.append({"update_id": self.bot.number(), "message_reaction": {
                "chat": chat or self.chat, "message_id": message["number"], "user": self.user, "date": int(time.time()),
                "old_reaction": [], "new_reaction": new}})
            self.bot.server.change.notify_all()

    def presses(self, message, label, chat=None):
        """Presses the button with this text."""
        keys = message["reply_markup"]
        keys = json.loads(keys) if type(keys) is str else keys
        time.sleep(1)  # as a person does. Hermes expects a press only after it knows that the message was sent
        data = next(key["callback_data"] for row in keys["inline_keyboard"] for key in row if label in key["text"])
        self._update(callback_query={"chat_instance": "1", "from": self.user, "data": data, "message": {
            "message_id": message["number"], "date": int(time.time()), "chat": chat or self.chat, "text": message["text"]}})


def fields(kind, body):
    """What a call says, in the three forms that the Bot API takes. Of a file it has the name and a check sum."""
    if "json" in kind:
        return json.loads(body)
    if "multipart" not in kind:
        return {name: values[0] for name, values in urllib.parse.parse_qs(body.decode()).items()}
    given, files = {}, []
    for part in email.message_from_bytes(b"content-type: " + kind.encode() + b"\r\n\r\n" + body).get_payload():
        content = part.get_payload(decode=True)
        if part.get_filename():
            files.append([part.get_filename(), part.get_content_type(), hashlib.md5(content).hexdigest()[:10]])
        else:
            given[part.get_param("name", header="content-disposition")] = content.decode()
    return given | {"files": files}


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
                _, name, method, *file = urllib.parse.unquote(self.path.split("?")[0]).split("/")
                bot, status = telegram.bots[name.removeprefix("bot")], 200
                if file:
                    return self.give(200, "application/octet-stream", bot.files[file[0]])
                try:
                    with telegram.change:
                        given = fields(self.headers.get("content-type", ""), body)
                        result = {"ok": True, "result": bot.answer(method.lower(), given)}
                except Refusal as refusal:
                    status, reason, *more = refusal.args
                    result = {"ok": False, "error_code": status, "description": reason, **dict(*more)}
                self.give(status, "application/json", json.dumps(result).encode())

            def give(self, status, kind, answer):
                self.send_response(status)
                self.send_header("content-type", kind)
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
