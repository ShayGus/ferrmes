"""Record conversations in WhatsApp Business with the whole gateway of Hermes v1.0.8.

    whatsapp_business_talks_oracle.py HERMES tests/gateway/hermes/whatsapp_business_talks.json > NEW [NAME...]

The talks have the form of email_talks_oracle.py, with a stand-in for the Graph API of Meta instead of the mail servers.
Hermes reaches it as `https://graph.facebook.com`, because the variable `HTTPS_PROXY` names it. It refuses each other
server. Hermes trusts its certificate for this talk only, with `SSL_CERT_FILE`. A step can also be a message that Meta
brings to the web hook:
  {"from": NUMBER, "text": TEXT}   a text. With "id", the message has this id, else one of its own. With "signed": false,
                                   its signature is wrong
  {"from": NUMBER, "tap": N}       the person taps the button or the line N of the last card to this number. With
                                   "as": NUMBER, another person taps it
  {"from": NUMBER, "file": FILE}   a file, such as {"type": "document", "id": ID, "filename": NAME}. Meta gives the file
                                   with this id from `media`, such as {ID: {"mime": TYPE, "hex": DIGITS}}, or none with an id
                                   that is not there
`fails` has the answers of Meta to a text that begins with its key, such as [[400, {"error": {"code": 131047}}]]. After
the last one, Meta takes the message. Each step gets in `expected` the messages to Meta as [TO, TYPE, CONTENT, STATUS]
and what the model got. CONTENT is the text of a text, and the card of a card. An upload of a file is
["upload", TYPE, NAME, STATUS]. The typing signs are not in `expected`:
`typing` says if the agent sent at least one in the talk, with the id of the message that it marks as read.
It comes every two seconds and marks the last message, so a command that runs after a yes must take longer than that.
"""
from datetime import datetime, timedelta, timezone
import hashlib
import hmac
import http.server
import itertools
import json
import os
from pathlib import Path
import re
import socket
import ssl
import urllib.error
import urllib.request

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.x509.oid import NameOID

from email_talks_oracle import Talk, record

HOST, PHONE, TOKEN, SECRET = "graph.facebook.com", "1000100", "made-up-token", "made-up-secret"


def certificate():
    """A new certificate of the stand-in, and its key."""
    key = ec.generate_private_key(ec.SECP256R1())
    name, now = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, HOST)]), datetime.now(timezone.utc)
    made = (x509.CertificateBuilder().subject_name(name).issuer_name(name).serial_number(1).public_key(key.public_key())
            .not_valid_before(now - timedelta(days=1)).not_valid_after(now + timedelta(days=1))
            .add_extension(x509.SubjectAlternativeName([x509.DNSName(HOST)]), critical=False).sign(key, hashes.SHA256()))
    pem = serialization.Encoding.PEM
    return made.public_bytes(pem), key.private_bytes(pem, serialization.PrivateFormat.PKCS8, serialization.NoEncryption())


def without_ids(text):
    """The ids of the cards are random."""
    text = re.sub(r"\b(appr|cl):[^:\s'\"]+:", r"\1:ID:", text)
    return re.sub(r"\bsc:(once|always|cancel):[^\s'\"]+", r"sc:\1:ID", text)


class WhatsAppBusinessTalk(Talk):
    app, sent_name = "whatsapp_cloud", "messages"

    def __init__(self, case):
        super().__init__(case)
        self.ids, self.typing = itertools.count(1), []
        self.fails = {start: list(answers) for start, answers in case.get("fails", {}).items()}
        self.cards = {}

    def meta(talk, context):
        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *args):
                pass

            def do_CONNECT(self):
                if self.path != f"{HOST}:443":
                    return self.send_error(502)
                self.send_response(200)
                self.end_headers()
                self.connection = context.wrap_socket(self.connection, server_side=True)
                self.rfile, self.wfile = self.connection.makefile("rb"), self.connection.makefile("wb", 0)
                self.close_connection = False

            def answer(self, status, answer, kind="application/json"):
                answer = answer if isinstance(answer, bytes) else json.dumps(answer).encode()
                self.send_response(status)
                self.send_header("Content-Type", kind)
                self.send_header("Content-Length", str(len(answer)))
                self.end_headers()
                self.wfile.write(answer)

            def do_GET(self):
                name = os.path.basename(self.path)
                file = talk.case.get("media", {}).get(name)
                if self.headers["Authorization"] != f"Bearer {TOKEN}" or file is None:
                    return self.answer(404, {"error": {"message": "Unknown", "code": 100}})
                if self.path.startswith("/media/"):
                    return self.answer(200, bytes.fromhex(file["hex"]), file["mime"])
                self.answer(200, {"url": f"https://{HOST}/media/{name}", "mime_type": file["mime"], "id": name})

            def do_POST(self):
                raw = self.rfile.read(int(self.headers["Content-Length"]))
                if self.path == f"/v20.0/{PHONE}/media":
                    name = re.search(rb'filename="([^"]*)"', raw)[1].decode()
                    kind = re.search(rb'name="type"\r\n\r\n([^\r]*)', raw)[1].decode()
                    talk.note(talk.sent, ["upload", kind, name, 200])
                    return self.answer(200, {"id": f"MEDIA{next(talk.ids)}"})
                payload = json.loads(raw)
                known = (self.path, self.headers["Authorization"]) == (f"/v20.0/{PHONE}/messages", f"Bearer {TOKEN}")
                if payload.get("status") == "read":
                    status, answer = (200, {"success": True}) if known else (401, {"error": {"code": 190}})
                    with talk.lock:
                        talk.typing += [] if payload in talk.typing else [payload]
                else:
                    kind = payload["type"]
                    text = payload[kind].get("body", "") if kind == "text" else ""
                    status, answer = next(
                        (answers.pop(0) for start, answers in talk.fails.items() if answers and text.startswith(start)),
                        (200, {"messages": [{"id": f"wamid.OUT{next(talk.ids)}"}]}))
                    if not known:
                        status, answer = 401, {"error": {"message": "Invalid OAuth access token.", "code": 190}}
                    if kind == "interactive":
                        talk.cards[payload["to"]] = payload[kind]
                    content = text if kind == "text" else payload[kind]
                    talk.note(talk.sent, [payload["to"], kind, talk.clean_all(content), status])
                self.answer(status, answer)

        return Handler

    def servers(self):
        public, key = certificate()
        trust, both = Path(self.folder, "meta.pem"), Path(self.folder, "both.pem")
        trust.write_bytes(public)
        both.write_bytes(public + key)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(both)
        both.unlink()
        meta = self.serve(http.server.ThreadingHTTPServer, self.meta(context))
        with socket.create_server(("127.0.0.1", 0)) as free:
            self.port = free.getsockname()[1]
        return [meta], {
            "WHATSAPP_CLOUD_PHONE_NUMBER_ID": PHONE, "WHATSAPP_CLOUD_ACCESS_TOKEN": TOKEN,
            "WHATSAPP_CLOUD_APP_SECRET": SECRET, "WHATSAPP_CLOUD_WEBHOOK_HOST": "127.0.0.1",
            "WHATSAPP_CLOUD_WEBHOOK_PORT": self.port, "WHATSAPP_CLOUD_ALLOWED_USERS": "15550111"}, {
            "HTTPS_PROXY": f"http://127.0.0.1:{meta.server_port}", "NO_PROXY": "127.0.0.1,localhost",
            "SSL_CERT_FILE": str(trust)}

    def clean(self, text):
        return without_ids(super().clean(text).replace(str(self.port), "PORT"))

    def clean_all(self, value):
        if isinstance(value, str):
            return self.clean(value)
        if isinstance(value, list):
            return [self.clean_all(item) for item in value]
        if isinstance(value, dict):
            return {name: self.clean_all(item) for name, item in value.items()}
        return value

    def message(self, step):
        """What Meta says about a message of a person."""
        message = {"from": step.get("as", step["from"]), "id": step.get("id") or f"wamid.IN{next(self.ids)}", "timestamp": "1767225600"}
        if "file" in step:
            file = dict(step["file"])
            kind = file.pop("type")
            return message | {"type": kind, kind: file | {"mime_type": self.case["media"].get(file["id"], {"mime": "text/plain"})["mime"]}}
        if "tap" not in step:
            return message | {"type": "text", "text": {"body": step["text"]}}
        card = self.cards[step["from"]]
        if card["type"] == "button":
            kind, chosen = "button_reply", card["action"]["buttons"][step["tap"]]["reply"]
        else:
            kind, chosen = "list_reply", card["action"]["sections"][0]["rows"][step["tap"]]
        return message | {"type": "interactive", "interactive": {"type": kind, kind: {"id": chosen["id"], "title": chosen["title"]}}}

    def give(self, step):
        if "from" not in step:
            return False
        value = {"messaging_product": "whatsapp", "metadata": {"display_phone_number": "15550100", "phone_number_id": PHONE},
                 "contacts": [{"profile": {"name": "Ann"}, "wa_id": step.get("as", step["from"])}], "messages": [self.message(step)]}
        body = json.dumps({"object": "whatsapp_business_account",
                           "entry": [{"id": "2000200", "changes": [{"field": "messages", "value": value}]}]},
                          separators=(",", ":")).encode()
        key = SECRET.encode() if step.get("signed", True) else b"another-secret"
        signature = "sha256=" + hmac.new(key, body, hashlib.sha256).hexdigest()
        heads = {"Content-Type": "application/json", "X-Hub-Signature-256": signature}
        request = urllib.request.Request(f"http://127.0.0.1:{self.port}/whatsapp/webhook", body, heads)
        try:
            urllib.request.build_opener(urllib.request.ProxyHandler({})).open(request, timeout=10).close()
        except urllib.error.HTTPError as refused:
            refused.close()
        return True

    def run(self):
        answer = super().run()
        return {**answer, "typing": sorted({sign["message_id"] for sign in self.typing})}


if __name__ == "__main__":
    record(WhatsAppBusinessTalk)
