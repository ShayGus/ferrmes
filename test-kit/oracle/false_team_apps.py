"""False servers for Mattermost and Buzz, and a false agent for A2A. In each one a person, Ann, writes to the bot alone."""
import contextlib
import hashlib
import http.client
import json
import re
import sys
import tempfile
import threading
import time
from pathlib import Path

from chat_server import PATIENCE
from false_small_apps import SmallApp, free_port

HERE = Path(__file__).resolve().parent


class Mattermost(SmallApp):
    def __init__(self):
        super().__init__()
        self.settings = {"enabled": True}
        self.env = {"MATTERMOST_URL": self.url, "MATTERMOST_TOKEN": "token-1", "MATTERMOST_ALLOWED_USERS": "ann"}

    def answer(self, method, path, given):
        do = path.removeprefix("api/v4/")
        assert self.headers["authorization"] == "Bearer token-1"
        if do == "users/me":
            return 200, {"id": "bot", "username": "hermes"}
        if do.endswith("/typing"):  # the time decides how often it comes
            return 200, {"status": "OK"}
        self.note(f"{method} {do}", **given)
        if method == "GET":
            return 200, {"id": do.rpartition("/")[2], "root_id": "", "type": "D", "display_name": "Ann"}
        return 201, {"id": f"bot{self.next()}", "channel_id": "home"}

    def talk(self, line):
        for message in line:
            with self.change:
                self.note("websocket", **message)
                self.line = line
                self.change.notify_all()

    def says(self, text):
        post = {"id": f"ann{self.next()}", "user_id": "ann", "channel_id": "home", "message": text, "root_id": "", "type": "",
                "create_at": int(time.time() * 1000), "props": {}}
        self.event({"event": "posted", "seq": self.last, "broadcast": {"channel_id": "home"},
                    "data": {"channel_type": "D", "sender_name": "@ann", "post": json.dumps(post)}})


class Buzz(SmallApp):
    """A Nostr relay. The bot listens to it with a WebSocket, and writes with the program `buzz`. A small program with this
    name takes its place, and gives its words to this server."""

    KEY = f"{1:064x}"  # its public key is the point that the curve starts from
    ANN, CHAT = hashlib.sha256(b"Ann").hexdigest(), "11111111-2222-3333-4444-555555555555"
    TIMES = r"\b[0-9a-f]{64}\b"
    PROGRAM = f"""#!{sys.executable}
import json, os, sys, urllib.request
given = {{"words": sys.argv[1:], "key": os.environ["BUZZ_PRIVATE_KEY"], "text": sys.stdin.read() if "-" in sys.argv else None}}
request = urllib.request.Request(os.environ["BUZZ_RELAY_URL"], json.dumps(given).encode(), {{"content-type": "application/json"}})
print(urllib.request.build_opener(urllib.request.ProxyHandler({{}})).open(request).read().decode())
"""

    def __init__(self):
        super().__init__()
        self.folder = tempfile.TemporaryDirectory(prefix="hko.")
        self.programs = self.folder.name
        program = Path(self.programs, "buzz")
        program.write_text(self.PROGRAM)
        program.chmod(0o755)
        sys.path.append(str(HERE.parent / "hermes/plugins/platforms/buzz"))
        import nostr_auth
        self.curve, self.bot, self.events = nostr_auth, nostr_auth.public_key_hex(self.KEY), []
        self.name(self.bot)
        self.name(self.ANN)
        self.settings = {"enabled": True}
        self.env = {"BUZZ_RELAY_URL": self.url, "BUZZ_PRIVATE_KEY": self.KEY, "BUZZ_ALLOWED_USERS": self.ANN}

    def answer(self, _, path, given):
        words = given["words"]
        assert given["key"] == self.KEY
        match words[:2]:
            case "users", "get":
                key = words[words.index("--pubkey") + 1] if "--pubkey" in words else self.bot
                return 200, [{"pubkey": key, "display_name": "Ann" if key == self.ANN else "Hermes"}]
            case "channels", "list":
                return 200, [{"channel_id": self.CHAT, "name": "DM", "description": ""}]
            case "dms", "list":
                return 200, [{"dm_id": self.CHAT}]
            case "messages", "get":
                return 200, self.events
        self.note(" ".join(words[:2]), words=words[2:], text=given["text"])
        if words[:2] == ["messages", "send"]:
            return 200, {"accepted": True, "event_id": self.publish(self.bot, given["text"])}
        return 200, {"accepted": True, "event_id": self.name(hashlib.sha256(f"event {self.next()}".encode()).hexdigest())}

    def publish(self, author, text):
        name = self.name(hashlib.sha256(f"event {self.next()}".encode()).hexdigest())
        self.events.append({"id": name, "pubkey": author, "created_at": int(time.time()), "kind": 9, "tags": [["h", self.CHAT]],
                            "content": text, "sig": ""})
        if self.line:
            with contextlib.suppress(OSError):
                self.line.send(["EVENT", self.subscription, self.events[-1]])
        return name

    def is_signed(self, event):
        """Whether the sum and the signature (BIP-340) of the event are right."""
        parts = [0, event["pubkey"], event["created_at"], event["kind"], event["tags"], event["content"]]
        total = hashlib.sha256(json.dumps(parts, separators=(",", ":"), ensure_ascii=False).encode()).digest()
        signature, curve, key = bytes.fromhex(event["sig"]), self.curve, bytes.fromhex(self.bot)
        proof = int.from_bytes(curve._tagged_hash("BIP0340/challenge", signature[:32] + key + total))
        point = curve._point_add(curve._point_multiply(int.from_bytes(signature[32:])),
                                 curve._point_multiply(-proof % curve.CURVE_ORDER, curve.GENERATOR))
        return event["id"] == total.hex() and event["pubkey"] == self.bot and point and point[1] % 2 == 0 \
            and point[0] == int.from_bytes(signature[:32])

    def talk(self, line):
        line.send(["AUTH", "challenge-1"])
        for do, *what in line:
            with self.change:
                if do == "AUTH":
                    event = what[0]
                    is_right = self.is_signed(event)
                    self.note(do, kind=event["kind"], tags=event["tags"], content=event["content"], signed=is_right)
                    line.send(["OK", event["id"], is_right, "" if is_right else "invalid: bad signature"])
                elif do == "REQ":
                    name, wanted = what
                    wanted |= {"since": "<time>"} if "since" in wanted else {}
                    self.note(do, name=name, **wanted)
                    line.send(["EOSE", name])
                    if self.CHAT in wanted.get("#h", []):
                        self.subscription, self.line = name, line
                self.change.notify_all()

    def says(self, text):
        with self.change:
            assert self.change.wait_for(lambda: self.line, PATIENCE), "the gateway did not connect"
            self.publish(self.ANN, text)

    def close(self):
        super().close()
        self.folder.cleanup()


class A2A(SmallApp):
    """In A2A the gateway is the server. Ann is another agent, who sends requests, and gets an event when a task ends."""

    TIMES = r"\b(task|ctx)-[0-9a-f]{16}\b|\b[0-9a-f]{32}\b|\bcfg-[0-9a-f]{12}\b|\b20\d\d-\d\d-\d\dT[0-9:.]+(Z|\+00:00)"

    def __init__(self):
        super().__init__()
        self.bot = free_port()
        self.settings = {"enabled": True}
        self.env = {"A2A_PORT": str(self.bot), "A2A_AGENT_NAME": "hermes"}

    def plain(self, value):
        if type(value) is str:
            for found in re.finditer(self.TIMES, value):
                kind = found[1] or ("time" if found[2] else "id")
                if kind in ("time", "id"):
                    self.names[found[0]] = kind
                elif found[0] not in self.names:
                    self.names[found[0]] = f"{kind} {self.next()}"
        return super().plain(value)

    def answer(self, method, path, given):
        self.note(f"{method} {path}", signed=self.headers.get("x-a2a-signature") is not None, **given)
        return 200, {}

    def asks(self, method, path, body=None, **headers):
        """The answer of the gateway, which can still be on its way up. A stream gives the list of its events."""
        end = time.monotonic() + PATIENCE
        while True:
            connection = http.client.HTTPConnection("127.0.0.1", self.bot, timeout=PATIENCE)
            try:
                connection.request(method, path, body, headers)
                answer = connection.getresponse()
                kind, text = answer.getheader("content-type"), answer.read().decode()
                if kind == "text/event-stream":
                    return [answer.status, [line for line in text.split("\n") if line and not line.startswith(":")]]
                return [answer.status, json.loads(text)]
            except ConnectionRefusedError:
                assert time.monotonic() < end, "the gateway did not open its port"
                time.sleep(0.1)
            finally:
                connection.close()

    def calls(self, method, params, **headers):
        body = json.dumps({"jsonrpc": "2.0", "id": method, "method": method, "params": params})
        return self.asks("POST", "/", body, **{"Content-Type": "application/json", **headers})

    def message(self, text, **more):
        return {"message": {"role": "ROLE_USER", "messageId": f"ann-{self.next()}", "contextId": "ann", "parts": [{"text": text}]}, **more}

    def keep(self, what, answer):
        with self.change:
            self.note(what, answer=answer)
            self.change.notify_all()

    def tasks(self):
        """The names of the tasks of the bot, in the order in which it made them."""
        return [name for name in self.names if name.startswith("task-")]

    def says(self, text, **headers):
        """Sends a message, and does not wait for the answer: it comes when the bot is ready."""
        params = self.message(text, configuration={"taskPushNotificationConfig": {"url": f"{self.url}/ready"}})

        def ask():
            status, answer = self.calls("SendMessage", params, **headers)
            with self.change:
                self.note("answer", status=status, to=text, answer=answer)
                self.change.notify_all()
        threading.Thread(target=ask, daemon=True).start()


class SafeA2A(A2A):
    """Each agent needs a token, and only Ann may write."""

    def __init__(self):
        super().__init__()
        self.env |= {"A2A_PEER_TOKENS": "ann:token-of-ann,ben:token-of-ben", "A2A_TRUSTED_PEERS": "ann"}

    def says(self, text):
        super().says(text, Authorization="Bearer token-of-ann")
