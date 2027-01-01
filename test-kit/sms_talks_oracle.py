"""Record conversations by SMS with the whole gateway of Hermes v1.0.8.

    sms_talks_oracle.py HERMES tests/gateway/hermes/sms_talks.json > NEW [NAME...]

The talks have the form of email_talks_oracle.py, with a stand-in for Twilio instead of the mail servers. Hermes reaches
it as `https://api.twilio.com`, because the variable `HTTPS_PROXY` names it. It refuses each other server. Hermes trusts its
certificate for this talk only, with `SSL_CERT_FILE`. A step can also be a message that Twilio brings to the web hook:
  {"from": NUMBER, "text": TEXT, "sid": ID}   without an `sid`, each message has its own. With "signed": false, it has no
                        signature
`fails` has the answers of Twilio to a message that begins with its key, such as [[500, {"message": "Down"}]]. After the
last one, Twilio takes the message. Each message has an ID of its own, as Hermes takes an ID that comes twice for a failure.
Each step gets in `expected` the messages to Twilio as [FROM, TO, TEXT, STATUS] and what the model got.
"""
import base64
from datetime import datetime, timedelta, timezone
import hashlib
import hmac
import http.server
import itertools
import json
from pathlib import Path
import socket
import ssl
import urllib.error
import urllib.parse
import urllib.request

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.x509.oid import NameOID

from email_talks_oracle import Talk, record

HOST, ACCOUNT, TOKEN, URL = "api.twilio.com", "AC0", "made-up-token", "https://agent.example.test/webhooks/twilio"


def certificate():
    """A new certificate of the stand-in, and its key."""
    key = ec.generate_private_key(ec.SECP256R1())
    name, now = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, HOST)]), datetime.now(timezone.utc)
    made = (x509.CertificateBuilder().subject_name(name).issuer_name(name).serial_number(1).public_key(key.public_key())
            .not_valid_before(now - timedelta(days=1)).not_valid_after(now + timedelta(days=1))
            .add_extension(x509.SubjectAlternativeName([x509.DNSName(HOST)]), critical=False).sign(key, hashes.SHA256()))
    pem = serialization.Encoding.PEM
    return made.public_bytes(pem), key.private_bytes(pem, serialization.PrivateFormat.PKCS8, serialization.NoEncryption())


class SmsTalk(Talk):
    app, sent_name = "sms", "messages"

    def __init__(self, case):
        super().__init__(case)
        self.ids, self.fails = itertools.count(1), {start: list(answers) for start, answers in case.get("fails", {}).items()}

    def twilio(talk, context):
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

            def do_POST(self):
                form = urllib.parse.parse_qs(self.rfile.read(int(self.headers["Content-Length"])).decode(), keep_blank_values=True)
                number, to, text = (form[name][0] for name in ("From", "To", "Body"))
                status, answer = next((answers.pop(0) for start, answers in talk.fails.items() if answers and text.startswith(start)),
                                      (201, {"sid": f"SM{next(talk.ids):032}"}))
                login = base64.b64encode(f"{ACCOUNT}:{TOKEN}".encode()).decode()
                if (self.path, self.headers["Authorization"]) != (f"/2010-04-01/Accounts/{ACCOUNT}/Messages.json", f"Basic {login}"):
                    status, answer = 401, {"message": "Authenticate"}
                talk.note(talk.sent, [number, to, talk.clean(text), status])
                answer = json.dumps(answer).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(answer)))
                self.end_headers()
                self.wfile.write(answer)

        return Handler

    def servers(self):
        public, key = certificate()
        trust, both = Path(self.folder, "twilio.pem"), Path(self.folder, "both.pem")
        trust.write_bytes(public)
        both.write_bytes(public + key)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(both)
        both.unlink()
        twilio = self.serve(http.server.ThreadingHTTPServer, self.twilio(context))
        with socket.create_server(("127.0.0.1", 0)) as free:
            self.port = free.getsockname()[1]
        return [twilio], {
            "TWILIO_ACCOUNT_SID": ACCOUNT, "TWILIO_AUTH_TOKEN": TOKEN, "TWILIO_PHONE_NUMBER": "+15550100",
            "SMS_WEBHOOK_PORT": self.port, "SMS_WEBHOOK_URL": URL, "SMS_ALLOWED_USERS": "+15550111"}, {
            "HTTPS_PROXY": f"http://127.0.0.1:{twilio.server_port}", "NO_PROXY": "127.0.0.1,localhost",
            "SSL_CERT_FILE": str(trust)}

    def clean(self, text):
        return super().clean(text).replace(str(self.port), "PORT")

    def give(self, step):
        if "from" not in step:
            return False
        form = {"From": step["from"], "To": "+15550100", "Body": step["text"],
                "MessageSid": step.get("sid") or f"SM{next(self.ids):032}"}
        signed = URL + "".join(name + form[name] for name in sorted(form))
        signature = base64.b64encode(hmac.digest(TOKEN.encode(), signed.encode(), hashlib.sha1)).decode()
        heads = {"X-Twilio-Signature": signature} if step.get("signed", True) else {}
        request = urllib.request.Request(f"http://127.0.0.1:{self.port}/webhooks/twilio", urllib.parse.urlencode(form).encode(), heads)
        try:
            urllib.request.build_opener(urllib.request.ProxyHandler({})).open(request, timeout=10).close()
        except urllib.error.HTTPError as refused:
            refused.close()
        return True


if __name__ == "__main__":
    record(SmsTalk)
