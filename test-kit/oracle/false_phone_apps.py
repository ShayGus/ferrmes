"""False servers for WhatsApp, WhatsApp Cloud, Signal and Email. In each one a person, Ann, writes to the bot alone."""
import email
import email.policy
import email.utils
import hashlib
import hmac
import imaplib
import json
import os
import re
import shutil
import signal
import ssl
import subprocess
import tempfile
import threading
import time
from pathlib import Path

from chat_server import PATIENCE
from false_internet import FalseInternet, folder
from false_small_apps import SmallApp, free_port

HERE = Path(__file__).resolve().parent


class WhatsApp(SmallApp):
    """Hermes starts a bridge in Node.js that speaks with WhatsApp. `false_whatsapp_bridge.js` takes its place."""

    CHAT = "15550000007@s.whatsapp.net"

    def __init__(self):
        super().__init__()
        tools = HERE.parent / "tools"
        assert tools.exists(), "Hermes has no Node.js of its own. The README says how to get it."
        self.folder, self.waiting = tempfile.TemporaryDirectory(prefix="hko."), []
        bridge, session = Path(self.folder.name, "bridge"), Path(self.folder.name, "session")
        (bridge / "node_modules").mkdir(parents=True)
        session.mkdir()
        (session / "creds.json").write_text("{}")  # the phone is known already
        shutil.copy(HERE / "false_whatsapp_bridge.js", bridge / "bridge.js")
        shutil.copy(HERE.parent / "hermes/scripts/whatsapp-bridge/bridge_auth.js", bridge)
        (bridge / "whatsapp").write_text(self.url)
        (bridge / "package.json").write_text('{"type": "module"}')
        # Hermes installs the packages of the bridge if this is not the sum of its list.
        (bridge / "node_modules/.hermes-pkg-hash").write_text(hashlib.sha256(b'{"type": "module"}').hexdigest()[:16])
        self.env = {"WHATSAPP_ENABLED": "true", "WHATSAPP_MODE": "bot", "WHATSAPP_ALLOWED_USERS": "15550000007",
                    "HERMES_RUNTIME_DIR": str(tools)}
        self.settings = {"enabled": True, "extra": {"bridge_script": str(bridge / "bridge.js"), "bridge_port": free_port(),
                                                    "session_path": str(session)}}

    def answer(self, method, path, given):
        if path == "messages":
            new, self.waiting = self.waiting, []
            return 200, [*new, {"event": "session_health", "state": "ok", "failedMessages": 0}]
        if path == "typing":  # the time decides how often it comes
            return 200, {"success": True}
        if path == "started":
            port = str(self.settings["extra"]["bridge_port"])
            given["words"] = [word.replace(self.folder.name, "<phone>").replace(port, "<port>") for word in given["words"]]
        self.note(path, **given)
        return 200, {"success": True, "messageId": f"BOT{self.next()}", "name": "Ann", "isGroup": False}

    def says(self, text):
        with self.change:
            self.waiting.append({
                "messageId": f"ANN{self.next()}", "chatId": self.CHAT, "senderId": self.CHAT, "senderName": "Ann", "chatName": "Ann",
                "isGroup": False, "body": text, "hasMedia": False, "mediaType": "", "mediaUrls": [], "mentionedIds": [],
                "hasQuotedMessage": False, "botIds": ["15550000001@s.whatsapp.net"], "timestamp": int(time.time())})

    def close(self):
        super().close()
        self.folder.cleanup()


class WhatsAppCloud(FalseInternet):
    """WhatsApp for companies. Meta sends the messages to the gateway, and the bot answers at `graph.facebook.com`."""

    ANN, NUMBER, SECRET = "15550000007", "100000000000001", "secret-of-meta"

    def __init__(self):
        super().__init__()
        self.hook, self.asked = free_port(), None
        self.settings = {"enabled": True}
        self.env |= {"WHATSAPP_CLOUD_PHONE_NUMBER_ID": self.NUMBER, "WHATSAPP_CLOUD_ACCESS_TOKEN": "token-of-meta",
                     "WHATSAPP_CLOUD_APP_SECRET": self.SECRET, "WHATSAPP_CLOUD_VERIFY_TOKEN": "verify-1",
                     "WHATSAPP_CLOUD_WEBHOOK_HOST": "127.0.0.1", "WHATSAPP_CLOUD_WEBHOOK_PORT": str(self.hook)}

    def answer(self, method, path, given):
        assert self.headers["authorization"] == "Bearer token-of-meta"
        if "typing_indicator" in given:  # the time decides how often it comes
            return 200, {"success": True}
        self.note(f"{method} {path}", **given)
        if "interactive" in given:
            self.asked = given["interactive"]["action"]["buttons"]
        return 200, {"messaging_product": "whatsapp", "contacts": [{"input": self.ANN, "wa_id": self.ANN}],
                     "messages": [{"id": f"wamid.bot{self.next()}"}]}

    def sends(self, kind, content):
        message = {"from": self.ANN, "id": f"wamid.ann{self.next()}", "timestamp": str(int(time.time())), "type": kind, kind: content}
        value = {"messaging_product": "whatsapp", "metadata": {"display_phone_number": "15550000001", "phone_number_id": self.NUMBER},
                 "contacts": [{"profile": {"name": "Ann"}, "wa_id": self.ANN}], "messages": [message]}
        body = json.dumps({"object": "whatsapp_business_account",
                           "entry": [{"id": "200000000000002", "changes": [{"field": "messages", "value": value}]}]}).encode()
        sign = hmac.new(self.SECRET.encode(), body, hashlib.sha256).hexdigest()
        self.delivers(f"http://127.0.0.1:{self.hook}/whatsapp/webhook", body,
                      **{"X-Hub-Signature-256": f"sha256={sign}", "Content-Type": "application/json"})

    def says(self, text):
        self.sends("text", {"body": text})

    def permits(self):
        """Presses the first button of the last question."""
        self.sends("interactive", {"type": "button_reply", "button_reply": self.asked[0]["reply"]})


class Signal(SmallApp):
    """The program `signal-cli`, which has the account of the bot and answers over HTTP."""

    ANN, BOT = "+15550000007", "+15550000001"
    TIMES = r"\b\d{13}\b"

    def __init__(self):
        super().__init__()
        self.settings = {"enabled": True}
        self.env = {"SIGNAL_HTTP_URL": self.url, "SIGNAL_ACCOUNT": self.BOT, "SIGNAL_ALLOWED_USERS": self.ANN}

    def time(self):
        """The time in milliseconds, which is the name of a message. No two are the same."""
        self.last = max(self.last + 1, int(time.time() * 1000))
        self.name(str(self.last))
        return self.last

    def answer(self, method, path, given):
        if path == "api/v1/check":
            return 200, {}
        if path == "api/v1/events":
            assert given == {"account": self.BOT}, given
            return 200, self.talk_for_ever
        assert path == "api/v1/rpc", path
        do, what, result = given["method"], given["params"], {}
        if do != "sendTyping":  # the time decides how often it comes
            self.note(do, **what)
        if do == "send":
            result = {"timestamp": self.time(), "results": [{"recipientAddress": {"number": self.ANN}, "type": "SUCCESS"}]}
        return 200, {"jsonrpc": "2.0", "id": given["id"], "result": result}

    def talk_for_ever(self, output):
        output.write(b": hello\n\n")
        with self.change:
            self.line = output
            self.change.notify_all()
            self.change.wait_for(lambda: self.line is not output)

    def says(self, text):
        with self.change:
            assert self.change.wait_for(lambda: self.line, PATIENCE), "the gateway did not connect"
            now = self.time()
            envelope = {"source": self.ANN, "sourceNumber": self.ANN, "sourceUuid": "aaaaaaaa-1111-2222-3333-444444444444",
                        "sourceName": "Ann", "sourceDevice": 1, "timestamp": now,
                        "dataMessage": {"timestamp": now, "message": text, "expiresInSeconds": 0, "viewOnce": False}}
            event = json.dumps({"envelope": envelope, "account": self.BOT})
            self.line.write(f"event:receive\ndata:{event}\n\n".encode())

    def close(self):
        with self.change:
            self.line = None
            self.change.notify_all()
        super().close()


class Email(SmallApp):
    """`false_mail.py` has the mailbox of the bot, and gives the mails that the bot sends. Both ways are encrypted."""

    BOT, ANN, PASSWORD = "bot@example.com", "ann@example.com", "password-1"

    def __init__(self):
        super().__init__()
        place, smtp, self.imap = folder(), free_port(), free_port()
        self.server = subprocess.Popen(
            ["uv", "run", "--script", HERE / "false_mail.py", self.BOT, self.PASSWORD, str(smtp), str(self.imap), place / "host.pem",
             place / "host.key"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, start_new_session=True)
        self.tls = ssl.create_default_context(cafile=str(place / "ca.pem"))
        self.settings, self.answered = {"enabled": True}, None
        self.env = {"EMAIL_ADDRESS": self.BOT, "EMAIL_PASSWORD": self.PASSWORD, "EMAIL_POLL_INTERVAL": "1", "EMAIL_ALLOWED_USERS": self.ANN,
                    "EMAIL_IMAP_HOST": "localhost", "EMAIL_IMAP_PORT": str(self.imap), "EMAIL_IMAP_SECURITY": "starttls",
                    "EMAIL_SMTP_HOST": "localhost", "EMAIL_SMTP_PORT": str(smtp), "EMAIL_AUTHSERV_ID": "mx.example.com",
                    "SSL_CERT_FILE": str(place / "ca.pem")}
        with self.mailbox():  # the gateway may not start before the server
            pass
        threading.Thread(target=self.read, daemon=True).start()

    def mailbox(self):
        end = time.monotonic() + PATIENCE
        while True:
            try:
                box = imaplib.IMAP4("localhost", self.imap)
                break
            except OSError:
                assert time.monotonic() < end, "the mail server did not start"
                time.sleep(0.1)
        box.starttls(self.tls)
        box.login(self.BOT, self.PASSWORD)
        box.select("INBOX")
        return box

    def read(self):
        for line in self.server.stdout:
            sent = json.loads(line)
            mail = email.message_from_string(sent.pop("mail"), policy=email.policy.default)
            head = {name: str(value) for name, value in sorted(mail.items())}  # their order has no meaning (RFC 5322, 3.6)
            head["Date"] = str(email.utils.parsedate_to_datetime(head["Date"]).utcoffset())
            head["Content-Type"] = re.sub(r'boundary=".*"', "boundary", head["Content-Type"])
            parts = [[part["content-type"], part["content-transfer-encoding"], part.get_content()] for part in mail.iter_parts()]
            with self.change:
                self.answered = head["Message-ID"]
                self.note("mail", **sent, head=[*map(list, head.items())], parts=parts)
                self.change.notify_all()

    def says(self, text):
        now, name = email.utils.formatdate(), f"<ann-{self.next()}@example.com>"
        answers = f"In-Reply-To: {self.answered}\r\n" if self.answered else ""
        mail = (f"Authentication-Results: mx.example.com; dmarc=pass header.from=example.com\r\nFrom: Ann <{self.ANN}>\r\n"
                f"To: {self.BOT}\r\nSubject: {'Re: ' if answers else ''}A question\r\nDate: {now}\r\nMessage-ID: {name}\r\n{answers}"
                f"Content-Type: text/plain; charset=utf-8\r\n\r\n{text}\r\n")
        with self.mailbox() as box:
            box.append("INBOX", None, None, mail.encode())

    def flags(self):
        """What the mailbox says about each mail."""
        with self.mailbox() as box:
            return [line.decode() for line in box.uid("fetch", "1:*", "(FLAGS)")[1]]

    def close(self):
        os.killpg(self.server.pid, signal.SIGKILL)
        self.server.wait()
        super().close()
