"""Compares the encryption of Matrix on a real server: Synapse. The bot runs two times, with the library mautrix for Python
and with Rust. A person with mautrix reads what the bot writes, and writes to it.

    python3 -m venv test-kit/synapse && test-kit/synapse/bin/pip install matrix-synapse==1.167.1
    python3 test-kit/libraries/matrix_encryption.py [NAME...]

It also needs what `libraries.py` needs. SYNAPSE names another place of the first folder."""
import contextlib
import difflib
import hashlib
import hmac
import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from libraries import HERE, RUST, steps

SYNAPSE = Path(os.environ.get("SYNAPSE", HERE.parent / "synapse")) / "bin/python3"
IMPORTS = """
from aiohttp import ClientSession
from builtins import setattr
from mautrix.api import HTTPAPI
from mautrix.client import Client, InternalEventType
from mautrix.client.dispatcher import MembershipEventDispatcher
from mautrix.client.state_store import MemoryStateStore, MemorySyncStore
from mautrix.crypto import OlmMachine
from mautrix.crypto.attachments import decrypt_attachment, encrypt_attachment
from mautrix.crypto.store.asyncpg import PgCryptoStore
from mautrix.types import EventType, RoomCreatePreset, RoomID, TrustState, UserID
from mautrix.util.async_db import Database
from script import Answers, rooms_of, wait_all
"""
CASES = {}
OWN = threading.local()


def case(function):
    CASES[function.__name__.replace("_", " ")] = function
    return function


class Server:
    """Synapse with its files in a folder of its own."""

    def __init__(self, folder):
        self.folder = Path(folder)
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            self.port = probe.getsockname()[1]
        self.url, self.people = f"http://127.0.0.1:{self.port}", 0
        fast = {"per_second": 10000, "burst_count": 10000}
        settings = {
            "server_name": "test", "pid_file": f"{folder}/pid", "report_stats": False, "enable_metrics": False, "trusted_key_servers": [],
            "listeners": [{"port": self.port, "bind_addresses": ["127.0.0.1"], "type": "http", "resources": [{"names": ["client"]}]}],
            "database": {"name": "sqlite3", "args": {"database": f"{folder}/server.db"}}, "media_store_path": f"{folder}/media",
            "registration_shared_secret": "secret", "macaroon_secret_key": "secret", "form_secret": "secret", "signing_key_path": f"{folder}/signing.key",
            "bcrypt_rounds": 4, "rc_message": fast, "rc_login": {"address": fast, "account": fast, "failed_attempts": fast}, "rc_joins": {"local": fast, "remote": fast},
            "rc_invites": {"per_room": fast, "per_user": fast, "per_issuer": fast}, "rc_registration": fast, "rc_key_requests": fast, "log_config": f"{folder}/log.yaml",
        }
        log = {"version": 1, "handlers": {"file": {"class": "logging.FileHandler", "filename": f"{folder}/server.log"}}, "root": {"level": "WARNING", "handlers": ["file"]}}
        for name, value in ("homeserver.yaml", settings), ("log.yaml", log):
            (self.folder / name).write_text(json.dumps(value))
        command = [SYNAPSE, "-m", "synapse.app.homeserver", "-c", f"{folder}/homeserver.yaml"]
        subprocess.run([*command, "--generate-keys"], check=True, cwd=folder, capture_output=True)
        self.program = subprocess.Popen(command, cwd=folder, stderr=(self.folder / "errors").open("w"))
        for _ in range(300):
            with contextlib.suppress(OSError):
                self.ask("/_matrix/client/versions")
                break
            time.sleep(0.1)
        else:
            self.close()
            raise RuntimeError((self.folder / "errors").read_text())

    def ask(self, path, body=None):
        request = urllib.request.Request(self.url + path, json.dumps(body).encode() if body else None, {"Content-Type": "application/json"})
        with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(request, timeout=20) as answer:
            return json.load(answer)

    def person(self, name):
        """A new account, which has the password `password`."""
        self.people += 1
        name = f"{name}{self.people}"
        nonce = self.ask("/_synapse/admin/v1/register")["nonce"]
        code = hmac.new(b"secret", "\0".join([nonce, name, "password", "notadmin"]).encode(), hashlib.sha1).hexdigest()
        self.ask("/_synapse/admin/v1/register", {"nonce": nonce, "username": name, "password": "password", "admin": False, "mac": code})
        return f"@{name}:test"

    def close(self):
        self.program.terminate()
        self.program.wait()


class Program:
    """A client that does one step after the other."""

    def __init__(self, side, server, person, folder, device=None):
        self.side, self.server, self.me, self.since = side, server, person, ""
        self.folder = Path(server.folder, folder)
        self.folder.mkdir(exist_ok=True)
        command = [RUST] if side == "rust" else [HERE.parent / "venv/bin/python3", "-W", "ignore", HERE / "python_side.py"]
        self.log = self.folder / f"log-{side}"
        env = {"PATH": "/usr/bin:/bin", "HOME": str(self.folder), "TZ": "UTC", "PYTHONUNBUFFERED": "1"}
        self.program = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log.open("a"), text=True, env=env)
        OWN.programs.append(self)
        self.do(f"session = ClientSession()\napi = HTTPAPI(base_url={server.url!r}, token='', client_session=session)\nrooms = MemoryStateStore()\nplace = MemorySyncStore()\n"
                f"client = Client(mxid=UserID({person!r}), device_id={device!r}, api=api, state_store=rooms, sync_store=place)\n"
                f"one = await client.login(identifier={person!r}, password='password', device_name='Hermes Agent', device_id={device!r})")
        self.device = self("client.device_id")

    def do(self, code):
        """Does all steps. An error of a step stops the case."""
        todo = steps(IMPORTS + code)
        values = [None] * len(todo)
        lines = [json.dumps(step) for step in todo] if self.side == "rust" else [json.dumps(IMPORTS + code)]
        self.program.stdin.write("".join(line + "\n" for line in lines))
        self.program.stdin.flush()
        for place in range(len(values)):
            line = self.program.stdout.readline()
            assert line, f"{self.side} stopped: {self.log.read_text()[-3000:]}"
            values[place] = json.loads(line)
        return values

    def __call__(self, code, fails=False):
        """The value of the last step."""
        values = self.do(code)
        for value in values:
            if not fails and type(value) is dict and value.keys() == {"error", "text"}:
                raise RuntimeError(f"{self.side}: {code}\n{value}\n{self.log.read_text()[-3000:]}")
        return values[-1]

    def opens_store(self):
        secret = f"{self.me}:{self.device}"
        self(f"db = Database.create('sqlite:///{self.folder}/crypto.db', upgrade_table=PgCryptoStore.upgrade_table)\nawait db.start()\n"
             f"store = PgCryptoStore(account_id={self.me!r}, pickle_key={secret!r}, db=db)\nawait store.open()")
        return self("await store.get_device_id()")

    def opens_keys(self):
        """What Hermes does with the keys at its start."""
        known = self.opens_store()
        self(f"await store.put_device_id({self.device!r})\nolm = OlmMachine(client, store, rooms_of(rooms, [], client))\n"
             "setattr(olm, 'share_keys_min_trust', TrustState.UNVERIFIED)\nsetattr(olm, 'send_keys_min_trust', TrustState.UNVERIFIED)\nawait olm.load()")
        return known

    def starts(self):
        """Makes the client ready for messages."""
        known = self.opens_keys()
        self("await olm.share_keys()\nsetattr(client, 'crypto', olm)\nmessages = Answers(1)\ninvites = Answers(1)\nreactions = Answers(1)\nclient.add_dispatcher(MembershipEventDispatcher)\n"
             "client.add_event_handler(EventType.ROOM_MESSAGE, messages, wait_sync=True)\nclient.add_event_handler(EventType.REACTION, reactions, wait_sync=True)\n"
             "client.add_event_handler(InternalEventType.INVITE, invites, wait_sync=True)")
        self.sync()
        return known

    def sync(self, times=1):
        for _ in range(times):
            self(f"data = await client.sync(since={self.since!r}, timeout=0)\ntasks = client.handle_sync(data)\nawait wait_all(tasks)")
            self.since = self("data['next_batch']")

    def reads(self, count, field="content.body"):
        """The texts of all messages so far. It asks the server until there are so many."""
        for _ in range(8):
            self.sync()
            found = len(self("messages.calls()"))
            if found >= count:
                break
        self("got = messages.calls()")
        return [self(f"got[{place}][0].{field}") for place in range(found)]

    def says(self, room, text, **more):
        return self(f"await client.send_message_event(RoomID({room!r}), EventType.ROOM_MESSAGE, {({'msgtype': 'm.text', 'body': text} | more)!r})")

    def identity(self):
        return self("olm.account.identity_keys")

    def stops(self):
        with contextlib.suppress(OSError):
            self.program.stdin.close()
        try:
            self.program.wait(1)
        except subprocess.TimeoutExpired:  # threads of a Python library can hold the program
            self.program.kill()
            self.program.wait()


def room_of(owner, *guests, **more):
    """An encrypted room, which the guests join."""
    room = owner(f"await client.create_room(name='R', preset=RoomCreatePreset.PRIVATE, invitees={[guest.me for guest in guests]!r}, "
                 f"initial_state=[{{'type': 'm.room.encryption', 'state_key': '', 'content': {({'algorithm': 'm.megolm.v1.aes-sha2'} | more)!r}}}])")
    for guest in guests:
        guest(f"await client.join_room(RoomID({room!r}))")
        guest.sync()
    owner.sync()
    return room


@case
def both_ways(server, side):
    ann, bot = Program("python", server, server.person("ann"), f"ann-{side}-1"), Program(side, server, server.person("bot"), f"bot-{side}-1")
    shown = [ann.starts(), bot.starts()]
    room = room_of(ann, bot)
    ann.says(room, "Hello bot")
    shown.append(bot.reads(1))
    first = bot.says(room, "Hello Ann", format="org.matrix.custom.html", formatted_body="<b>Hello</b> Ann")
    shown.append(ann.reads(2))
    bot.says(room, "* Hi", **{"m.new_content": {"msgtype": "m.text", "body": "Hi"}, "m.relates_to": {"rel_type": "m.replace", "event_id": first}})
    bot(f"await client.send_message_event(RoomID({room!r}), EventType.REACTION, {{'m.relates_to': {{'rel_type': 'm.annotation', 'event_id': {first!r}, 'key': '✅'}}}})")
    for number in range(3):
        ann.says(room, f"text {number}", **{"m.relates_to": {"m.in_reply_to": {"event_id": first}}})
    shown += [ann.reads(6), bot.reads(6), bot("got[5][0].content.relates_to.in_reply_to.event_id") == first]
    ann("got = reactions.calls()")
    return [*shown, ann("got[0][0].content.relates_to.key")]


def again(server, first, then):
    """The bot stops and starts again, with its keys. It reads what people wrote in between."""
    ann, name = Program("python", server, server.person("ann"), f"ann-{then}"), server.person("bot")
    bot = Program(first, server, name, f"bot-{then}", "BOT")
    ann.starts(), bot.starts()
    room, before = room_of(ann, bot), bot.identity()
    ann.says(room, "one")
    shown = [bot.reads(1)]
    bot.says(room, "two")
    bot.stops()
    ann.says(room, "three")
    bot = Program(then, server, name, f"bot-{then}", "BOT")
    shown += [bot.starts(), bot.identity() == before, bot("olm.account.shared"), sorted(bot.reads(3))]
    bot.says(room, "four")
    return [*shown, ann.reads(4)]


@case
def restart(server, side):
    return again(server, side, side)


@case
def keys_of_an_existing_hermes(server, side):
    return again(server, "python", side)


@case
def recovery_key(server, side):
    name = server.person("bot")
    ann, bot = Program("python", server, server.person("ann"), f"ann-r-{side}"), Program(side, server, name, f"bot-r-{side}")
    ann.starts(), bot.starts()
    has_keys = "await olm.get_own_cross_signing_public_keys()"
    shown = [bot(has_keys) is None]
    key = bot("await olm.generate_recovery_key()")
    shown += [[len(part) for part in key.split(" ")], bot(has_keys) is None]
    # A second device opens the keys. The person sees that both devices belong to the account.
    more = Program(side, server, name, f"bot-r2-{side}")
    more.starts()
    for wrong in "no key", key[:-4] + "aaaa", "EsTn JvG5 p1nZ EZk9 wB8E iy9J iddi Vwer jY3F RSxF mjkT PQrj":
        shown.append(more(f"await olm.verify_with_recovery_key({wrong!r})", fails=True))
    shown.append(more(f"await olm.verify_with_recovery_key({key!r})", fails=True))
    room = room_of(ann, bot, more)
    bot.says(room, "from one"), more.says(room, "from two")
    shown += [sorted(ann.reads(2)), [ann(f"got[{place}][0].serialize()")["mautrix"]["trust_state"] for place in range(2)]]
    # Without the first step, there is no recovery.
    bare = Program(side, server, server.person("bare"), f"bare-{side}")
    bare.opens_keys()
    return [*shown, bare(f"await olm.verify_with_recovery_key({key!r})", fails=True), bare("await olm.generate_recovery_key()", fails=True)]


@case
def new_device_with_the_old_store(server, side):
    """Hermes empties the store when its account has another device."""
    ann, name = Program("python", server, server.person("ann"), f"ann-n-{side}"), server.person("bot")
    bot = Program(side, server, name, f"bot-n-{side}", "ONE")
    ann.starts(), bot.starts()
    room, before = room_of(ann, bot), bot.identity()
    ann.says(room, "one")
    bot.reads(1), bot.stops()
    bot = Program(side, server, name, f"bot-n-{side}", "TWO")
    shown = [bot.opens_store(), bot("await store.delete()"), bot("await store.get_account()"), bot("await store.get_device_id()")]
    shown += [bot.starts(), bot.identity() == before]
    bot.sync(), ann.sync()
    ann.says(room, "two")
    shown.append(bot.reads(1))
    bot.says(room, "three")
    return [*shown, ann.reads(3)]


@case
def new_people(server, side):
    """A person and a device that come later read only what comes after."""
    ann, bot = Program("python", server, server.person("ann"), f"ann-p-{side}"), Program(side, server, server.person("bot"), f"bot-p-{side}")
    bea = Program("python", server, server.person("bea"), f"bea-{side}")
    ann.starts(), bot.starts(), bea.starts()
    room = room_of(ann, bot)
    bot.says(room, "one")
    ann(f"await client.invite_user(RoomID({room!r}), {bea.me!r})")
    bea(f"await client.join_room(RoomID({room!r}))")
    bot.sync(), bea.sync()
    bot.says(room, "two")
    shown = [ann.reads(2), bea.reads(1)]
    more = Program("python", server, ann.me, f"ann-p2-{side}")
    more.starts()
    bot.sync()
    bot.says(room, "three")
    # `matrix-sdk` gives a new device the key at once. The library of Python does it only with the next key of the room.
    assert more.reads(1) == ([] if side == "python" else ["three"])
    ann(f"await client.leave_room(RoomID({room!r}))")
    bot.sync()
    bot.says(room, "four")
    return [*shown, bea.reads(3)]


@case
def new_room_of_the_bot(server, side):
    """The bot opens a room and writes at once, before the next answer of the server."""
    ann, bot = Program("python", server, server.person("ann"), f"ann-o-{side}"), Program(side, server, server.person("bot"), f"bot-o-{side}")
    ann.starts(), bot.starts()
    room = room_of(bot)
    bot(f"await client.invite_user(RoomID({room!r}), {ann.me!r})")
    ann(f"await client.join_room(RoomID({room!r}))")
    bot.says(room, "one")
    shown = [ann.reads(1)]
    plain = ann(f"await client.create_room(name='P', preset=RoomCreatePreset.PRIVATE, invitees=[{bot.me!r}])")
    bot(f"await client.join_room(RoomID({plain!r}))")
    bot.says(plain, "plain")
    shown += [ann.reads(2), bot("await client.send_message_event(RoomID('!no:test'), EventType.ROOM_MESSAGE, {'msgtype': 'm.text', 'body': 'x'})", fails=True)]
    ann(f"await client.kick_user(RoomID({room!r}), {bot.me!r})", fails=True)
    bot(f"await client.leave_room(RoomID({room!r}))")
    return [*shown, bot(f"await client.send_message_event(RoomID({room!r}), EventType.ROOM_MESSAGE, {{'msgtype': 'm.text', 'body': 'x'}})", fails=True)]


def run(server, name, side):
    """The lines that a case shows. It has one minute."""
    programs = OWN.programs = []
    late = threading.Timer(60, lambda: [program.program.kill() for program in programs])
    late.start()
    try:
        shown = CASES[name](server, side)
    except (AssertionError, RuntimeError, OSError) as error:
        shown = ["stopped", str(error).splitlines()]
    late.cancel()
    for program in programs:
        program.stops()
    text = json.dumps(shown, indent=1, ensure_ascii=False)
    return re.sub(r"[!$][\w-]{43}", "ID", re.sub(r"@([a-z]+)\d+:", r"@\1:", text)).splitlines()


def main():
    names = [name for name in CASES if all(word in name for word in sys.argv[1:] if word != "-v")]
    with tempfile.TemporaryDirectory(prefix="matrix.") as folder:
        server = Server(folder)
        try:
            with ThreadPoolExecutor(4) as pool:
                both = [[pool.submit(run, server, name, side) for side in ("python", "rust")] for name in names]
                bad = 0
                for name, pair in zip(names, both):
                    old, new = (job.result() for job in pair)
                    is_same = old == new and '"stopped"' not in old[1:2]
                    bad += not is_same
                    print("same     " if is_same else "DIFFERENT", name, flush=True)
                    print("\n".join(old if is_same and "-v" in sys.argv else difflib.unified_diff(old, new, "python", "rust", n=4, lineterm="")))
        finally:
            server.close()
    print(f"{len(names) - bad} of {len(names)} are the same")
    return bool(bad)


if __name__ == "__main__":
    sys.modules["matrix_encryption"] = sys.modules["__main__"]
    sys.exit(main())
