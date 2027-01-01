"""Record webhooks with the whole gateway of Hermes v1.0.8.

    webhook_talks_oracle.py HERMES tests/gateway/hermes/webhook_talks.json > NEW [NAME...]

The talks are those of email_talks_oracle.py, so a subscription can send its answers by email, and with `sms` also by SMS
as in sms_talks_oracle.py. Messages by SMS are among the letters then. With `telegram` the gateway has a bot too, and its
messages are among the letters. `webhooks` are the settings of the webhooks beside their address, and `app` is more of the
settings of the app beside those. More steps are
  {"post": ROUTE, "json": VALUE, "id": ID}  a signed request as GitHub sends it. `secret` signs it, or "made-up-secret".
                        With `signs_id` it is as Svix sends it, whose signature also covers the id. With `path` it goes
                        to another address
  {"write": NAME, "text": TEXT}  this file of the home folder of the user changes
  {"sql": [TEXT, ...]}  these statements change `state.db`
  {"stop": "begins"}    the gateway gets the signal to stop, and nobody waits for its end
  {"kill": true}        the gateway ends at once
  [STEP, ...]           these steps are one
The model refuses each text that ends with one in `breaks`. With `taken` another program listens at the address.

Each step also gets the answers to its requests, and why each chat of a webhook ended. At the end, `chats` has these chats
with their messages and what became of their turns, and `log` has the lines of the parts in LOGGERS, also those that are
no warning. ferrmes does not write the note `session_meta` into a chat, so it is left out. With `tools` the questions to
the model have the names of its tools, and with `instructions` what the model reads about its chat. With `fails_to_start`,
`exit` has the exit code of the gateway and what its state file says.
"""
import base64
import hashlib
import hmac
import http.client
import json
import os
from pathlib import Path
import random
import re
import signal
import socket
import sqlite3
import time
import urllib.parse

import email_talks_oracle as base
from sms_talks_oracle import SmsTalk

WEBHOOK = ("gateway.platforms.webhook", "gateway.platforms.webhook_filters", "gateway.mirror", "gateway.session_authority",
           "gateway.session_unattended_unknown", "gateway.platforms.webhook_ingress")
OWNER = {"id": 42, "type": "private", "first_name": "Ada"}


def free_port():
    """A port for the webhooks. The system gives the other servers only higher ones."""
    while True:
        port = random.randrange(20_000, 30_000)
        with socket.socket() as free:
            try:
                free.bind(("127.0.0.1", port))
            except OSError:
                continue
        return port


class Talk(SmsTalk):
    app, sent_name, levels = "webhook", "letters", "INFO|WARNING|ERROR"

    def __init__(self, case):
        super().__init__(case)
        self.replies, self.given = [], case
        self.port = self.hooks = free_port()

    def loggers(self):
        return WEBHOOK

    def clean(self, text):
        text = super().clean(text).replace(str(self.hooks), "PORT")
        text = re.sub(r"\d{8}_\d{6}_[0-9a-f]{8}|(?<=automation admission )[0-9a-f]{32}", "ID", text)
        return re.sub(r"\d+\.\ds elapsed", "0.0s elapsed", text)

    def post(self, request):
        body = json.dumps(request["json"], separators=(",", ":")).encode()
        secret = request.get("secret", "made-up-secret").encode()
        fields = {"Content-Type": "application/json", "X-GitHub-Event": request.get("event", "push")}
        if request.get("signs_id"):
            now = str(int(time.time()))
            signature = hmac.new(secret, f"{request['id']}.{now}.".encode() + body, hashlib.sha256).digest()
            fields |= {"svix-id": request["id"], "svix-timestamp": now,
                       "svix-signature": "v1," + base64.b64encode(signature).decode()}
        else:
            fields["X-Hub-Signature-256"] = "sha256=" + hmac.new(secret, body, hashlib.sha256).hexdigest()
            fields["X-GitHub-Delivery"] = request["id"]
        connection = http.client.HTTPConnection("127.0.0.1", self.hooks, timeout=60)
        try:
            connection.request("POST", request.get("path", f"/webhooks/{request['post']}"), body, fields)
            answer = connection.getresponse()
            self.replies.append([answer.status, self.clean(answer.read().decode())])
        except OSError:
            self.replies.append(None)
        finally:
            connection.close()
        self.last = time.time()

    def give(self, step):
        return base.Talk.give(self, step) if isinstance(step, str) else super().give(step)

    def do(self, step):
        if isinstance(step, list):
            for part in step:
                self.do(part)
            return
        if not isinstance(step, str) and "post" in step:
            self.post(step)
            return
        if "write" in step:
            path = Path(self.folder, step["write"])
            path.write_text(step["text"])
        elif "sql" in step:
            database = sqlite3.connect(Path(self.folder, "home/state.db"), timeout=30)
            with database:
                for statement in step["sql"]:
                    database.execute(statement)
            database.close()
        elif step == {"stop": "begins"}:
            os.killpg(self.process.pid, signal.SIGTERM)
            time.sleep(1)
        elif "kill" in step:
            os.killpg(self.process.pid, signal.SIGKILL)
            self.process.wait()
        else:
            super().do(step)
        self.last = time.time()

    def model(self, body, write, refuse):
        if self.case.get("tools"):
            self.tools = sorted(tool["function"]["name"] for tool in body.get("tools", []))
        text = next(m["content"] for m in body["messages"] if m["role"] == "system")
        if "## Current Session Context" in text:
            self.context = self.clean(text[text.index("## Current Session Context"):])
        super().model(body, write, refuse)

    def chats(self, home):
        database = sqlite3.connect(f"file:{home / 'state.db'}?mode=ro", uri=True)
        try:
            chats = []
            for id_, key, end in database.execute(
                    "SELECT id, session_key, end_reason FROM sessions WHERE source = 'webhook' ORDER BY started_at, id"):
                said = database.execute("SELECT role, content FROM messages WHERE session_id = ? "
                                        "AND role != 'session_meta' ORDER BY id", (id_,))
                turns = database.execute(
                    "SELECT status, outcome FROM session_admissions WHERE target_session_id = ? ORDER BY seq", (id_,))
                messages = [[role, self.clean(content or "")] for role, content in said]
                chats.append({"key": key, "end": end, "messages": messages, "turns": [list(turn) for turn in turns]})
            return chats
        finally:
            database.close()

    def more(self, home):
        self.last_chats = self.chats(home)
        self.exit = [self.process.poll(), json.loads((home / "gateway_state.json").read_text())["gateway_state"]]
        replies, self.replies = self.replies, []
        return {"replies": replies, "ends": [chat["end"] for chat in self.last_chats]}

    def serve(self, kind, handler):
        server = super().serve(kind, handler)
        if kind is base.http.server.ThreadingHTTPServer:
            self.base = f"http://127.0.0.1:{server.server_port}"
            self.case = {**self.given, "config": self.config()}
        return server

    def config(self):
        extra = {"host": "127.0.0.1", "port": self.hooks, **self.given["webhooks"]}
        platforms = {"webhook": {**self.given.get("app", {}), "extra": extra}}
        if self.given.get("by_variables"):
            del extra["port"]
        else:
            platforms["webhook"]["enabled"] = True
        if self.given.get("telegram"):
            platforms["telegram"] = {"extra": {"base_url": f"{self.base}/bot"}}
        return f"platforms: {json.dumps(platforms)}\n" + self.given.get("config", "")

    def servers(self):
        servers, names, more = base.Talk.servers(self)
        if self.given.get("sms"):
            twilio, others, more = super().servers()
            servers, names = servers + twilio, names | others
        if self.given.get("telegram"):
            names |= {"TELEGRAM_BOT_TOKEN": "123456:made-up-token", "TELEGRAM_ALLOWED_USERS": "42"}
        if self.given.get("by_variables"):
            names |= {"WEBHOOK_ENABLED": "true", "WEBHOOK_PORT": self.hooks, "WEBHOOK_SECRET": "made-up-secret"}
        return servers, names, more

    def telegram(self, method, fields):
        if method == "getUpdates":
            time.sleep(0.5)
            return []
        if method == "getMe":
            return {"id": 123456, "is_bot": True, "first_name": "Example", "username": "ExampleBot"}
        if method == "getChat":
            gifts = ("unlimited_gifts", "limited_gifts", "unique_gifts", "premium_subscription", "gifts_from_channels")
            return {**OWNER, "accent_color_id": 0, "max_reaction_count": 1,
                    "accepted_gift_types": dict.fromkeys(gifts, False)}
        if method == "getWebhookInfo":
            return {"url": "", "has_custom_certificate": False, "pending_update_count": 0}
        if method == "sendMessage":
            kept = ("chat_id", "message_thread_id", "text", "parse_mode", "disable_notification")
            self.note(self.sent, {name: str(fields[name]) for name in kept if name in fields})
            return {"message_id": 1000 + len(self.sent), "chat": OWNER, "date": int(time.time()), "text": fields["text"]}
        return True

    def brain(talk):
        class Handler(super().brain()):
            def bot(self, raw):
                is_json = "json" in self.headers.get("Content-Type", "")
                fields = json.loads(raw) if is_json else dict(urllib.parse.parse_qsl(raw.decode()))
                result = talk.telegram(self.path.rsplit("/", 1)[1].split("?")[0], fields)
                data = json.dumps({"ok": True, "result": result}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                try:
                    self.wfile.write(data)
                except OSError:  # Hermes ends
                    pass

            def do_GET(self):
                return self.bot(b"{}") if self.path.startswith("/bot") else super().do_GET()

            def do_POST(self):
                length = int(self.headers.get("Content-Length") or 0)
                if self.path.startswith("/bot"):
                    return self.bot(self.rfile.read(length))
                raw = self.rfile.read(length)
                body = json.loads(raw)
                users = [m["content"] for m in body.get("messages", []) if m["role"] == "user"]
                if users and any(users[-1].split(base.FIRST_NOTE)[0].endswith(end) for end in talk.case.get("breaks", [])):
                    talk.note(talk.asked, [len(body["messages"]) - 1, "breaks"])
                    return self.send_error(400)
                self.rfile = base.io.BytesIO(raw)
                return super().do_POST()

        return Handler

    def run(self):
        self.tools, self.context, self.last_chats, self.exit = None, None, [], None
        taken = socket.socket()
        if self.given.get("taken"):
            taken.bind(("127.0.0.1", self.hooks))
            taken.listen()
        with taken:
            found = super().run()
        del found["hint"]
        found["chats"] = self.last_chats
        # Hermes reads a new file of subscriptions once more when it is two seconds old, as the time falls.
        again = lambda place, line: "Reloaded" in line and line in found["log"][:place]
        found["log"] = [line for place, line in enumerate(found["log"]) if not again(place, line)]
        del found["config"]
        if "config" in self.given:
            found["config"] = self.given["config"]
        if self.given.get("fails_to_start"):
            found["exit"] = self.exit
        if self.given.get("tools"):
            found["offers"] = self.tools
        if self.given.get("instructions"):
            found["reads"] = self.context
        return found


if __name__ == "__main__":
    base.record(Talk)
