"""False servers for the smaller chat apps. In each one a person, Ann, writes to the bot alone."""
import base64
import hashlib
import hmac
import http.client
import json
import socket
import threading
import time
import urllib.parse
from datetime import UTC, datetime

from chat_server import PATIENCE, ChatServer


def free_port():
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


class SmallApp(ChatServer):
    TIMES = r"(?!)"  # these servers count their names, so they are the same in each run

    def __init__(self):
        super().__init__()
        self.url, self.env, self.last = f"http://127.0.0.1:{self.port}", {}, 0

    def next(self):
        self.last += 1
        return self.last

    def permits(self):
        self.says("/approve")

    def rest(self):
        """Waits until the bot sent nothing for some time, because one answer can have many messages."""
        with self.change:
            while self.change.wait_for(lambda count=len(self.sent): len(self.sent) > count, 2):
                pass

    def delivers(self, url, body, **headers):
        """Sends an event to the gateway, which can still be on its way up."""
        parts, end = urllib.parse.urlsplit(url), time.monotonic() + PATIENCE
        while True:
            connection = http.client.HTTPConnection("127.0.0.1", parts.port, timeout=PATIENCE)
            try:
                connection.request("POST", f"{parts.path}?{parts.query}", body, headers)
                answer = connection.getresponse()
                assert answer.status == 200, answer.read()
                return
            except ConnectionRefusedError:
                assert time.monotonic() < end, "the gateway did not open its port"
                time.sleep(0.1)
            finally:
                connection.close()


class Irc(SmallApp):
    """The server reads lines, and the answer to a long message has one line for each line of the text."""

    def __init__(self):
        super().__init__()
        self.lines = socket.create_server(("127.0.0.1", 0))
        self.settings = {"enabled": True, "extra": {"port": self.lines.getsockname()[1], "use_tls": False, "nickname": "hermes"}}
        self.env = {"IRC_SERVER": "127.0.0.1", "IRC_CHANNEL": "#room"}
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            try:
                connection, _ = self.lines.accept()
            except OSError:
                return
            threading.Thread(target=self.read, args=[connection], daemon=True).start()

    def read(self, connection):
        with connection, connection.makefile("r", encoding="utf-8") as lines:
            for line in lines:
                command, _, rest = line.strip().partition(" ")
                if command == "USER":
                    connection.sendall(b":server 001 hermes :Welcome\r\n")
                with self.change:
                    if command == "JOIN":
                        self.line = connection
                    if command != "PONG":
                        self.note(command, text=rest)
                    self.change.notify_all()

    def says(self, text):
        with self.change:
            assert self.change.wait_for(lambda: self.line, PATIENCE), "the gateway did not connect"
            self.line.sendall(f":ann!ann@home PRIVMSG hermes :{text}\r\n".encode())

    def close(self):
        self.line = None
        super().close()
        self.lines.close()


class Ntfy(SmallApp):
    """The bot reads and writes in one topic, so the server also sends the bot its own messages."""

    def __init__(self):
        super().__init__()
        self.settings, self.env = {"enabled": True}, {"NTFY_TOPIC": "ann", "NTFY_SERVER_URL": self.url}
        self.stream = None

    def answer(self, method, path, given):
        if method == "GET":
            return 200, self.talk_for_ever
        text, tags = given.get("text", ""), self.headers.get("x-tags", "")
        self.note(method, topic=path, text=text, tags=tags)
        return 200, self.publish(text, tags.split(","))

    def publish(self, text, tags):
        number = self.next()
        event = {"id": f"m{number}", "time": int(time.time()), "event": "message", "topic": "ann", "message": text, "tags": tags}
        if self.stream:
            try:
                self.stream.write(json.dumps(event).encode() + b"\n")
            except OSError:
                self.stream = None
        return event

    def talk_for_ever(self, output):
        output.write(b'{"event": "open", "topic": "ann"}\n')
        with self.change:
            self.stream = self.line = output
            self.change.notify_all()
            self.change.wait_for(lambda: self.stream is not output)

    def says(self, text):
        with self.change:
            assert self.change.wait_for(lambda: self.line, PATIENCE), "the gateway did not connect"
            self.publish(text, [])

    def close(self):
        with self.change:
            self.stream = self.line = None
            self.change.notify_all()
        super().close()


class Line(SmallApp):
    SECRET = "secret-of-line"

    def __init__(self):
        super().__init__()
        self.hook = free_port()
        self.env = {"FALSE_LINE": self.url, "LINE_ALLOW_ALL_USERS": "true", "LINE_CHANNEL_ACCESS_TOKEN": "token-1",
                    "LINE_CHANNEL_SECRET": self.SECRET}
        self.settings = {"enabled": True, "extra": {"host": "127.0.0.1", "port": self.hook}}

    def answer(self, _, path, given):
        method = path.removeprefix("v2/bot/")
        if method == "info":
            return 200, {"userId": "Ubot"}
        if method.startswith("message/"):
            self.note(method, **given)
        return 200, {}

    def says(self, text):
        number = self.next()
        event = {"type": "message", "webhookEventId": f"e{number}", "replyToken": f"r{number}", "timestamp": int(time.time() * 1000),
                 "source": {"type": "user", "userId": "Uann"}, "message": {"type": "text", "id": str(number), "text": text}}
        body = json.dumps({"destination": "Ubot", "events": [event]}).encode()
        sign = base64.b64encode(hmac.digest(self.SECRET.encode(), body, hashlib.sha256)).decode()
        self.delivers(f"http://127.0.0.1:{self.hook}/line/webhook", body, **{"X-Line-Signature": sign})


class Sms(SmallApp):
    TOKEN = "token-of-twilio"

    def __init__(self):
        super().__init__()
        self.hook = free_port()
        self.address = "https://sms.example.com/webhooks/twilio"
        self.env = {"FALSE_TWILIO": self.url, "TWILIO_ACCOUNT_SID": "AC1", "TWILIO_AUTH_TOKEN": self.TOKEN,
                    "TWILIO_PHONE_NUMBER": "+15550000001", "SMS_WEBHOOK_URL": self.address, "SMS_WEBHOOK_HOST": "127.0.0.1",
                    "SMS_WEBHOOK_PORT": str(self.hook)}
        self.settings = {"enabled": True}

    def answer(self, method, path, given):
        self.note(method, path=path, login=self.headers.get("authorization"), **given)
        return 201, {"sid": f"SM{self.next()}"}

    def says(self, text):
        form = {"MessageSid": f"SMann{self.next()}", "AccountSid": "AC1", "From": "+15550000007", "To": "+15550000001", "Body": text}
        signed = self.address + "".join(name + form[name] for name in sorted(form))
        sign = base64.b64encode(hmac.digest(self.TOKEN.encode(), signed.encode(), hashlib.sha1)).decode()
        self.delivers(f"http://127.0.0.1:{self.hook}/webhooks/twilio", urllib.parse.urlencode(form),
                      **{"X-Twilio-Signature": sign, "Content-Type": "application/x-www-form-urlencoded"})


class BlueBubbles(SmallApp):
    CHAT = "iMessage;-;+15550000007"

    def __init__(self):
        super().__init__()
        self.env = {"BLUEBUBBLES_SERVER_URL": self.url, "BLUEBUBBLES_PASSWORD": "password-1",
                    "BLUEBUBBLES_WEBHOOK_PORT": str(free_port())}
        self.settings, self.hooks = {"enabled": True}, {}

    def answer(self, method, path, given):
        do = urllib.parse.unquote(path).removeprefix("api/v1/")
        assert given.pop("password") == "password-1"
        if do == "server/info":
            return 200, {"status": 200, "data": {"private_api": True, "helper_connected": True}}
        if do == "webhook" and method == "GET":
            return 200, {"status": 200, "data": [{"id": number, "url": url} for number, url in self.hooks.items()]}
        if do == "webhook":
            self.hooks[len(self.hooks) + 1] = given["url"]
        elif do.startswith("webhook/"):
            self.hooks.pop(int(do.rpartition("/")[2]))
        elif do == "chat/query":
            return 200, {"status": 200, "data": [{"guid": self.CHAT, "chatIdentifier": "+15550000007"}]}
        elif do.startswith("message/") or do.endswith("/read"):
            given.pop("tempGuid", None)
            self.note(do, **given)
            return 200, {"status": 200, "data": {"guid": f"bot-{self.next()}"}}
        return 200, {"status": 200, "data": {}}

    def says(self, text):
        with self.change:
            assert self.change.wait_for(lambda: self.hooks, PATIENCE), "the gateway did not connect"
        person = {"address": "+15550000007"}
        data = {"guid": f"ann-{self.next()}", "text": text, "handle": person, "isFromMe": False, "chats": [{"guid": self.CHAT}]}
        self.delivers(self.hooks[max(self.hooks)], json.dumps({"type": "new-message", "data": data}))


class SimpleX(SmallApp):
    def __init__(self):
        super().__init__()
        self.settings, self.env = {"enabled": True}, {"SIMPLEX_WS_URL": f"ws://127.0.0.1:{self.port}"}

    def talk(self, line):
        with self.change:
            self.line = line
            self.change.notify_all()
        for message in line:
            with self.change:
                self.note("command", text=message["cmd"])
                self.change.notify_all()
            line.send({"corrId": message["corrId"], "resp": {"type": "cmdOk"}})
        with self.change:
            if self.line is line:  # the gateway first tries if it can connect
                self.line = None

    def says(self, text):
        person = {"contactId": 7, "localDisplayName": "ann", "profile": {"displayName": "Ann"}}
        item = {"chatDir": {"type": "directRcv"}, "meta": {"itemId": self.next(), "itemTs": datetime.now(UTC).isoformat()},
                "content": {"type": "rcvMsgContent", "msgContent": {"type": "text", "text": text}}}
        items = [{"chatInfo": {"type": "direct", "contact": person}, "chatItem": item}]
        self.event({"resp": {"type": "newChatItems", "chatItems": items}})


class Matrix(SmallApp):
    """The bot asks for new events again and again, and each answer waits for the next event."""

    ROOM, ANN, BOT = "!room:test", "@ann:test", "@bot:test"
    MISSING = 404, {"errcode": "M_NOT_FOUND", "error": "there is nothing"}

    def __init__(self):
        super().__init__()
        self.settings = {"enabled": True}
        self.env = {"MATRIX_HOMESERVER": self.url, "MATRIX_ACCESS_TOKEN": "token-1", "MATRIX_USER_ID": self.BOT}
        self.events, self.count, self.texts = [], {}, {}

    def answer(self, method, path, given):
        do = urllib.parse.unquote(path).partition("/client/")[2].partition("/")[2]
        if path.endswith("versions"):
            return 200, {"versions": ["v1.1", "v1.11"]}
        if do == "account/whoami":
            return 200, {"user_id": self.BOT, "device_id": "D1"}
        if do == "joined_rooms":
            return 200, {"joined_rooms": [self.ROOM]}
        if do == "sync":
            return 200, self.sync(given)
        if do.endswith("/joined_members"):
            return 200, {"joined": {self.BOT: {}, self.ANN: {"display_name": "Ann"}}}
        if do.endswith("/members"):
            return 200, {"chunk": [self.member(self.BOT), self.member(self.ANN)]}
        if do.startswith("profile/"):
            return 200, {"displayname": "Ann"}
        if method == "PUT" and ("/send/" in do or "/redact/" in do):
            kind = do.split("/")[3 if "/send/" in do else 2]
            self.count[kind] = self.count.get(kind, 0) + 1
            name = f"${kind}-{self.count[kind]}"
            changed, new = given.get("m.relates_to", {}).get("event_id"), given.get("m.new_content")
            if not new or self.texts.get(changed) != new["body"]:  # the time decides if the same text is sent again
                self.note(kind, **given)
            self.texts[changed if new else name] = (new or given).get("body")
            return 200, {"event_id": name}
        return self.MISSING if method == "GET" else (200, {})

    def member(self, who):
        return {"type": "m.room.member", "state_key": who, "sender": who, "event_id": f"$member-{who}", "origin_server_ts": 1,
                "room_id": self.ROOM, "content": {"membership": "join"}}

    def sync(self, given):
        since = int(given.get("since") or 0)
        if "since" in given:
            self.line = True
            self.change.notify_all()
            self.change.wait_for(lambda: len(self.events) > since, min(int(given.get("timeout") or 0) / 1000, 20))
        room = {"timeline": {"events": self.events[since:], "limited": False, "prev_batch": "0"}, "state": {"events": []}}
        return {"next_batch": str(len(self.events)), "rooms": {"join": {self.ROOM: room}} if self.events[since:] or not since else {}}

    def happens(self, kind, content):
        with self.change:
            assert self.change.wait_for(lambda: self.line, PATIENCE), "the gateway did not connect"
            self.events.append({"type": kind, "sender": self.ANN, "event_id": f"$ann-{len(self.events)}", "room_id": self.ROOM,
                                "origin_server_ts": int(time.time() * 1000), "content": content})
            self.change.notify_all()

    def says(self, text):
        self.happens("m.room.message", {"msgtype": "m.text", "body": text})

    def close(self):
        self.line = None
        super().close()
