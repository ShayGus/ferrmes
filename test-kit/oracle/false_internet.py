"""False servers for apps that Hermes finds only at their real address, such as `chat.googleapis.com`. The gateway gets
this server as its proxy, and a certificate that it trusts. So neither the code of Hermes nor of ferrmes changes."""
import atexit
import base64
import json
import select
import shutil
import socket
import ssl
import subprocess
import tempfile
import time
import urllib.parse
from functools import cache
from pathlib import Path

from false_small_apps import SmallApp, free_port

HOSTS = ("chat.googleapis.com", "oauth2.googleapis.com", "www.googleapis.com", "accounts.google.com",
         "login.microsoftonline.com", "login.botframework.com", "smba.trafficmanager.net", "graph.facebook.com",
         "pubsub.googleapis.com", "localhost")


@cache
def folder():
    """The files of the false internet: `ca.pem` signs `host.pem`, and `person.pem` is a key to sign other things."""
    place = Path(tempfile.mkdtemp(prefix="hko.")).resolve()
    atexit.register(shutil.rmtree, place, ignore_errors=True)

    def openssl(*words):
        subprocess.run(["openssl", *words], cwd=place, check=True, capture_output=True)

    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "ca.key", "-out", "ca.pem", "-days", "30",
            "-subj", "/CN=false internet", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign")
    (place / "names").write_text(f"subjectAltName={','.join(f'DNS:{host}' for host in HOSTS)}\nauthorityKeyIdentifier=keyid\n")
    openssl("req", "-newkey", "rsa:2048", "-nodes", "-keyout", "host.key", "-out", "host.csr", "-subj", "/CN=hosts")
    openssl("x509", "-req", "-in", "host.csr", "-CA", "ca.pem", "-CAkey", "ca.key", "-CAcreateserial", "-out", "host.pem",
            "-days", "30", "-extfile", "names")
    openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "person.key", "-out", "person.pem", "-days", "30",
            "-subj", "/CN=person")
    return place


def words(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def signed(claims, key="key-1", **head):
    """A signed token (JWT) with these claims."""
    start = ".".join(words(json.dumps(part).encode()) for part in ({"alg": "RS256", "typ": "JWT", "kid": key, **head}, claims))
    made = subprocess.run(["openssl", "dgst", "-sha256", "-sign", folder() / "person.key"], input=start.encode(),
                          check=True, capture_output=True)
    return f"{start}.{words(made.stdout)}"


def part_of(token, place):
    part = token.split(".")[place]
    return json.loads(base64.urlsafe_b64decode(part + "=" * (-len(part) % 4)))


def head_of(token):
    return part_of(token, 0)


def claims_of(token):
    return part_of(token, 1)


def public_key():
    """The public key of `person.key` as a web key (JWK)."""
    text = subprocess.run(["openssl", "rsa", "-in", folder() / "person.key", "-noout", "-modulus"], check=True,
                          capture_output=True, text=True).stdout
    number = bytes.fromhex(text.strip().removeprefix("Modulus="))
    return {"kty": "RSA", "use": "sig", "alg": "RS256", "kid": "key-1", "n": words(number), "e": "AQAB"}


class FalseInternet(SmallApp):
    """`asked` gets each request for one of the `HOSTS`, with the host at the start of the path."""

    def __init__(self):
        super().__init__()
        place, server, plain = folder(), self, self.http.RequestHandlerClass
        safe = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        safe.load_cert_chain(place / "host.pem", place / "host.key")

        class Handler(plain):
            host = None

            def do_CONNECT(self):
                self.host = self.path.partition(":")[0]
                self.send_response(200)
                self.end_headers()
                self.wfile.flush()
                if self.host == "pubsub.googleapis.com":
                    return server.lead(self.connection, place)
                self.connection = safe.wrap_socket(self.connection, server_side=True)
                self.rfile, self.wfile = self.connection.makefile("rb"), self.connection.makefile("wb", 0)
                self.close_connection = False

            def do_any(self):
                if self.host:
                    self.path = f"/{self.host}{self.path}"
                super().do_any()

            def given(self):
                kind = self.headers.get("content-type", "")
                if not kind.startswith("multipart/related"):
                    return super().given()
                size = self.headers.get("content-length")
                body = self.rfile.read(int(size)) if size else b""
                return server.parts(kind, body)

            do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = do_any

        self.http.RequestHandlerClass = Handler
        ca = str(place / "ca.pem")
        self.env = {"HTTPS_PROXY": self.url, "https_proxy": self.url, "NO_PROXY": "127.0.0.1,localhost", "no_proxy": "127.0.0.1,localhost",
                    **dict.fromkeys(("SSL_CERT_FILE", "REQUESTS_CA_BUNDLE", "HTTPLIB2_CA_CERTS"), ca)}

    def lead(self, near, place):
        """Connects a program that asks for Pub/Sub, which speaks gRPC, with `false_pubsub.py`."""
        safe = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        safe.load_cert_chain(place / "host.pem", place / "host.key")
        safe.set_alpn_protocols(["h2"])
        near.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        with safe.wrap_socket(near, server_side=True) as near, socket.create_connection(("127.0.0.1", self.pubsub_port)) as far:
            while True:
                for side in [near] if near.pending() else select.select([near, far], [], [])[0]:
                    data = side.recv(65536)
                    if not data:
                        return
                    (far if side is near else near).sendall(data)

    @staticmethod
    def parts(kind, body):
        """The parts of a file upload: the kind of each part, and its content."""
        line = b"--" + kind.partition("boundary=")[2].partition(";")[0].strip('"').encode()
        found = []
        for part in body.split(line)[1:-1]:
            head, _, content = part.strip(b"\r\n").partition(b"\n\n" if b"\r\n\r\n" not in part else b"\r\n\r\n")
            kinds = [row.partition(b":")[2].strip().decode() for row in head.splitlines() if row.lower().startswith(b"content-type")]
            found.append([kinds[0] if kinds else None, content.decode()])
        return {"parts": found}


GOOGLE_PROJECT = "project-1"


class GoogleChat(FalseInternet):
    """Google Chat. The bot gets its messages from Pub/Sub, which `false_pubsub.py` answers with the packages of `venv`."""

    SPACE, ANN = "spaces/AAA", {"name": "users/7", "displayName": "Ann", "email": "ann@example.com", "type": "HUMAN"}
    MESSAGES = "v1/"

    def __init__(self):
        super().__init__()
        kit = Path(__file__).resolve().parent
        assert [*kit.parent.glob("venv/lib/*/site-packages/socks.py")], "Without PySocks, Hermes asks the real Google"
        self.pubsub = subprocess.Popen([kit.parent / "venv/bin/python3", kit / "false_pubsub.py"], stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
                                       env={"PATH": "/usr/bin:/bin"})
        port = self.pubsub_port = json.loads(self.pubsub.stdout.readline())["port"]
        self.account = folder() / f"account-{self.port}.json"
        self.account.write_text(json.dumps({
            "type": "service_account", "project_id": GOOGLE_PROJECT, "private_key_id": "key-1",
            "private_key": (folder() / "person.key").read_text(), "client_email": f"bot@{GOOGLE_PROJECT}.iam.gserviceaccount.com",
            "client_id": "1", "token_uri": "https://oauth2.googleapis.com/token"}))
        self.settings = {"enabled": True}
        self.env |= {"GOOGLE_CHAT_PROJECT_ID": GOOGLE_PROJECT, "PUBSUB_EMULATOR_HOST": f"127.0.0.1:{port}",
                     "GOOGLE_CHAT_SUBSCRIPTION_NAME": f"projects/{GOOGLE_PROJECT}/subscriptions/chat",
                     "GOOGLE_CHAT_SERVICE_ACCOUNT_JSON": str(self.account), "GOOGLE_CHAT_HOME_CHANNEL": self.SPACE}
        self.texts = {}
        self.signs, self.names = {}, {}

    def answer(self, method, path, given):
        host, _, path = path.partition("/")
        if host == "oauth2.googleapis.com":
            return self.token(given)
        assert self.headers["authorization"] in ("Bearer token-of-bot", "Bearer token-of-ann"), self.headers["authorization"]
        path = urllib.parse.unquote(path)
        if path.endswith("/members"):
            return 200, {"memberships": [{"member": {"name": "users/99", "type": "BOT"}}]}
        given.pop("alt", None)
        if method == "GET":
            return 200, {"name": self.SPACE, "displayName": "Ann", "spaceType": "DIRECT_MESSAGE"}
        # The time decides if the bot shows that it thinks. Its next text takes the place of this sign, so that text counts
        # as a new message here.
        if method == "POST" and given.get("text") == "Hermes is thinking…":
            name = f"{self.SPACE}/messages/sign-{len(self.signs) + len(self.names)}"
            self.signs[name] = (path, given)
            return 200, {"name": name, "thread": {"name": f"{self.SPACE}/threads/t1"}, "text": given["text"]}
        name = path.removeprefix("v1/")
        if name in self.signs:
            sign = self.signs.pop(name)
            self.names[name] = name
            if method == "PATCH" and given.get("text") != "(no reply)":
                self.names[name] = f"{self.SPACE}/messages/bot-{self.next()}"
                self.note(f"POST {sign[0]}", **{**sign[1], "text": given.get("text")})
            return 200, {} if method == "DELETE" else {"name": name, "thread": {"name": f"{self.SPACE}/threads/t1"}, "text": given.get("text")}
        self.note(f"{method} v1/{self.names.get(name, name)}", **given)
        if path.endswith("attachments:upload"):
            return 200, {"attachmentDataRef": {"attachmentUploadToken": "upload-1"}}
        if method == "DELETE":
            return 200, {}
        if method != "PATCH":
            name = f"{self.SPACE}/messages/bot-{self.next()}"
        return 200, {"name": name, "thread": {"name": f"{self.SPACE}/threads/t1"}, "text": given.get("text")}

    def token(self, given):
        if given.get("grant_type") == "refresh_token":
            assert given["refresh_token"] == "refresh-of-ann", given
            return 200, {"access_token": "token-of-ann", "expires_in": 3599, "token_type": "Bearer", "scope": "chat"}
        claims = claims_of(given["assertion"])
        assert claims["aud"] == "https://oauth2.googleapis.com/token" and "chat.bot" in claims["scope"], claims
        return 200, {"access_token": "token-of-bot", "expires_in": 3599, "token_type": "Bearer"}

    def says(self, text):
        number = self.next()
        message = {"name": f"{self.SPACE}/messages/ann-{number}", "sender": self.ANN, "text": text, "argumentText": text,
                   "thread": {"name": f"{self.SPACE}/threads/t1"}, "createTime": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
        self.publishes({"type": "MESSAGE", "message": message, "space": {"name": self.SPACE, "type": "DM", "spaceType": "DIRECT_MESSAGE"}},
                       "google.workspace.chat.message.v1.created")

    def publishes(self, event, kind):
        self.pubsub.stdin.write(json.dumps({"data": event, "attributes": {"ce-type": kind}}) + "\n")
        self.pubsub.stdin.flush()

    def close(self):
        super().close()
        self.pubsub.kill()
        self.pubsub.wait()


class Teams(FalseInternet):
    """Microsoft Teams, with the login of Microsoft. A message for the bot comes to its own door, as in the real one."""

    BOT, TENANT = "11111111-2222-3333-4444-555555555555", "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"
    SERVICE, CHAT = "https://smba.trafficmanager.net/teams/", "19:chat@thread.v2"
    ANN = {"id": "29:ann", "name": "Ann", "aadObjectId": "ann-1"}
    MESSAGES = "smba"

    def __init__(self):
        super().__init__()
        self.settings = {"enabled": True}
        self.door = free_port()
        self.env |= {"TEAMS_CLIENT_ID": self.BOT, "TEAMS_CLIENT_SECRET": "secret", "TEAMS_TENANT_ID": self.TENANT,
                     "TEAMS_PORT": str(self.door), "TEAMS_HOME_CHANNEL": self.CHAT}
        self.texts = {}

    def answer(self, method, path, given):
        host, _, path = path.partition("/")
        if host == "login.botframework.com":
            return 200, {"keys": [public_key()]}
        if host == "login.microsoftonline.com":
            return self.login(path, given)
        assert claims_of(self.headers["authorization"].removeprefix("Bearer "))["aud"] == "https://api.botframework.com"
        if given.get("type") == "typing":  # the time decides how often it comes
            return 200, {}
        self.note(f"{method} {urllib.parse.unquote(path)}", **given)
        return 200, {"id": f"bot-{self.next()}"}

    def login(self, path, given):
        tenant = f"https://login.microsoftonline.com/{self.TENANT}"
        if path.endswith("openid-configuration"):
            return 200, {"token_endpoint": f"{tenant}/oauth2/v2.0/token", "authorization_endpoint": f"{tenant}/authorize",
                         "issuer": f"{tenant}/v2.0"}
        if path.endswith("/keys"):
            return 200, {"keys": [public_key()]}
        if given["client_secret"] != "secret":
            return 401, {"error": "invalid_client", "error_description": "AADSTS7000215: Invalid client secret provided."}
        return 200, {"access_token": signed({"aud": "https://api.botframework.com", "iss": tenant}), "expires_in": 3599,
                     "token_type": "Bearer"}

    def token(self, **more):
        """What Microsoft puts on each request, so that the bot knows it."""
        now = int(time.time())
        claims = {"iss": "https://api.botframework.com", "aud": self.BOT, "serviceurl": self.SERVICE, "iat": now, "nbf": now,
                  "exp": now + 3600, **more}
        return signed({name: value for name, value in claims.items() if value is not None})

    def activity(self, **more):
        return {"type": "message", "id": f"ann-{self.next()}", "timestamp": "2026-01-01T00:00:00.000Z",
                "serviceUrl": self.SERVICE, "channelId": "msteams", "from": self.ANN,
                "conversation": {"id": self.CHAT, "conversationType": "personal", "tenantId": self.TENANT},
                "recipient": {"id": f"28:{self.BOT}", "name": "Bot"}, "channelData": {"tenant": {"id": self.TENANT}}, **more}

    def says(self, text):
        body = self.activity(text=text, textFormat="plain", attachments=[{"contentType": "text/html", "content": f"<p>{text}</p>"}])
        self.delivers(f"http://127.0.0.1:{self.door}/api/messages", json.dumps(body), authorization=f"Bearer {self.token()}")
