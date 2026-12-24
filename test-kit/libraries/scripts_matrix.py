"""Matrix: the library mautrix without encryption. `matrix_encryption.py` compares the encryption."""
import json
import re

from chat_server import ChatServer
from libraries import case

IMPORTS = """
from aiohttp import ClientSession
from mautrix.api import HTTPAPI
from mautrix.client import Client, InternalEventType
from mautrix.client.dispatcher import MembershipEventDispatcher
from mautrix.client.state_store import MemoryStateStore, MemorySyncStore
from mautrix.types import ContentURI, EventID, EventType, PresenceState, RoomCreatePreset, RoomEncryptionStateEventContent, RoomID, UserID
from script import Answers
"""
ROOM, ANN, BOT = "!room:test", "@ann:test", "@bot:test"
ERRORS = {
    "E400": (400, {"errcode": "M_BAD_JSON", "error": "bad"}), "E401": (401, {"errcode": "M_UNKNOWN_TOKEN", "error": "who?", "soft_logout": True}),
    "E403": (403, {"errcode": "M_FORBIDDEN", "error": "no"}), "E404": (404, {"errcode": "M_NOT_FOUND", "error": "nothing"}),
    "E405": (405, {"errcode": "M_UNRECOGNIZED", "error": "what?"}), "E409": (409, {"errcode": "M_NEW", "error": "new"}),
    "E413": (413, {"errcode": "M_TOO_LARGE", "error": "big"}), "E418": (418, {}), "E429": (429, {"errcode": "M_LIMIT_EXCEEDED", "error": "slow", "retry_after_ms": 1500}),
    "E500": (500, {"error": "down"}), "E502": (502, "<html>bad gateway"), "ELIST": (200, []), "ETEXT": (200, "hello"), "EMPTY": (200, {}),
    "EOUT": (403, {"errcode": "M_FORBIDDEN", "error": "@bot:test not in room"}), "EGUEST": (403, {"errcode": "M_GUEST_ACCESS_FORBIDDEN", "error": "no"}),
}


class Homeserver(ChatServer):
    """It remembers each request, and refuses the names in `ERRORS`."""

    env = {}

    def __init__(self):
        super().__init__()
        self.asked = []

    def answer(self, method, path, given):
        heads = {name: self.headers[name] for name in ("authorization", "content-type") if name in self.headers}
        parts = path.split("/")
        if any(kind in parts for kind in ("send", "redact")):
            parts[-1] = "ID"  # it has the time in it
        self.asked.append([method, "/".join(parts), given, heads])
        for name, (status, answer) in ERRORS.items():
            if name in path or name in json.dumps(given):
                return status, answer.encode() if type(answer) is str else answer
        do = path.partition("/v3/")[2]
        match do.split("/")[-1], do.split("/")[0]:
            case "whoami", _: return 200, {"user_id": BOT, "device_id": "D1", "is_guest": False}
            case "login", _: return 200, {"user_id": BOT, "device_id": "D2", "access_token": "new", "well_known": {"m.homeserver": {"base_url": "x"}}}
            case "joined_rooms", _: return 200, {"joined_rooms": [ROOM, "!b:test"]}
            case "createRoom", _: return 200, {"room_id": "!new:test"}
            case "joined_members", _: return 200, {"joined": {BOT: {}, ANN: {"display_name": "Ann"}}}
            case "query", _: return 200, {"device_keys": {BOT: {"D1": {"user_id": BOT, "device_id": "D1", "algorithms": ["m.olm.v1.curve25519-aes-sha2"], "keys": {"ed25519:D1": "KEY", "curve25519:D1": "KEY2"}, "signatures": {BOT: {"ed25519:D1": "S"}}}}}, "failures": {}}
            case "upload", _: return 200, {"content_uri": "mxc://test/file"}
            case _, "join": return 200, {"room_id": ROOM}
            case "m.direct", _: return 200, {ANN: [ROOM]}
            case "m.room.name", _: return 200, {"name": "The room"}
            case "m.room.encryption", _: return 404, {"errcode": "M_NOT_FOUND", "error": "nothing"}
        if path.endswith("versions"):
            return 200, {"versions": ["r0.6.1", "v1.1", "v1.11"], "unstable_features": {"x": True}}
        return 200, {"event_id": "$event"} if method == "PUT" else {}


def clean(result):
    """The texts of the library are not of the type `str`, and each side has its own text for a missing field."""
    for step in result["steps"]:
        match step[1]:
            case {"error": "builtins:AttributeError" | "script:Error", "text": error}: step[1] = "no field " + "".join(*re.findall(r"attribute '(\w+)'|no field (\w+)", error))
    return json.loads(json.dumps(result).replace("_asyncio:", "asyncio:"))


def client(server, person=BOT, token="token"):
    return (IMPORTS + f"session = ClientSession()\napi = HTTPAPI(base_url='http://127.0.0.1:{server.port}', token={token!r}, client_session=session)\n"
            f"rooms = MemoryStateStore()\nplace = MemorySyncStore()\nclient = Client(mxid=UserID({person!r}), device_id='D1', api=api, state_store=rooms, sync_store=place)\n")


def shows(calls, *fields):
    """Awaits each call. Then it shows the answer, or these fields of it."""
    lines = []
    for place, call in enumerate(calls):
        lines += [f"r{place} = await client.{call}", *(f"r{place}.{field}" for field in fields)] if fields else [f"await client.{call}"]
    return "\n".join(lines) + "\n"


@case("matrix", Homeserver, clean=clean)
def account(server):
    return (client(server) + "client.mxid\nclient.device_id\napi.token\n" + shows(["whoami()"], "user_id", "device_id")
            + "keys = await client.query_keys({client.mxid: [client.device_id]})\nkeys.device_keys[UserID('@bot:test')]['D1'].keys\n"
            + "keys.device_keys['@bot:test']['D1'].signatures\nkeys.device_keys['@bot:test']['D1'].user_id\n"
            + "one = await client.login(identifier='@bot:test', password='p', device_name='Hermes', device_id='D1')\none.user_id\none.device_id\none.access_token\n"
            + "client.mxid\nclient.device_id\napi.token\nawait client.whoami()\n"
            + "await client.login(identifier='bot', password='p', device_name='Hermes', device_id=None)\n"
            + "await client.login(identifier='E403', password='p', device_name='Hermes', device_id=None)\n"
            + shows(["query_keys({'E404': []})", "query_keys({'EMPTY': []})", "query_keys({'E502': []})"]))


@case("matrix", Homeserver, clean=clean)
def rooms(server):
    return client(server) + shows([
        "get_joined_rooms()", "create_room(name='A', topic='B', invitees=[UserID('@ann:test')], is_direct=True, preset=RoomCreatePreset.TRUSTED_PRIVATE)",
        "create_room()", "create_room(name='E403')", "create_room(name='EMPTY')", "create_room(preset=RoomCreatePreset.PUBLIC, invitees=[])",
        "join_room(RoomID('!room:test'))", "join_room('#a:test')", "leave_room(RoomID('!room:test'))", "leave_room(RoomID('!room:test'), reason='bye')",
        "leave_room('EOUT')", "leave_room('E403')", "leave_room('EGUEST')", "invite_user(RoomID('!room:test'), UserID('@ann:test'))", "invite_user('E403', 'x')",
        "get_state_event(RoomID('!room:test'), 'm.room.encryption')", "get_state_event(RoomID('E403'), 'm.room.name')",
        "set_presence(presence=PresenceState.ONLINE, status='here')", "set_presence(presence=PresenceState.OFFLINE)", "set_presence(presence=PresenceState.UNAVAILABLE, status=None)",
        "get_account_data('m.direct')", "get_account_data('E404')", "set_account_data('m.direct', {'@ann:test': ['!room:test']})", "set_account_data('E403', {})",
        "set_typing(RoomID('!room:test'), timeout=30000)", "set_typing(RoomID('!room:test'), timeout=0)", "set_typing('E429', timeout=1)",
        "send_receipt(RoomID('!room:test'), EventID('$a'))", "set_fully_read_marker(RoomID('!room:test'), EventID('$a'), EventID('$b'))", "set_fully_read_marker('!room:test', '$a')",
        "send_receipt('E500', '$a')", "set_fully_read_marker('E404', '$a')"]) + (
        "name = await client.get_state_event(RoomID('!room:test'), 'm.room.name')\nname.name\nname.serialize()\n"
        "await rooms.is_encrypted(ROOM)\nawait rooms.get_members(ROOM)\nawait rooms.has_full_member_list(ROOM)\nawait rooms.is_encrypted('!new:test')\n"
        "await rooms.get_members('!new:test')\n").replace("ROOM", repr(ROOM))


@case("matrix", Homeserver, clean=clean)
def messages(server):
    body = {"msgtype": "m.text", "body": "Hé", "format": "org.matrix.custom.html", "formatted_body": "<b>Hé</b>", "m.mentions": {"user_ids": [ANN]}}
    sends = [f"send_message_event(RoomID({room!r}), EventType.ROOM_MESSAGE, {body!r})" for room in [ROOM, "", "!a/b?c=#d:test", *ERRORS]]
    return client(server) + shows([*sends, f"send_message_event(RoomID({ROOM!r}), EventType.REACTION, {{'m.relates_to': {{'rel_type': 'm.annotation', 'event_id': '$a', 'key': '✅'}}}})",
                                   f"redact(RoomID({ROOM!r}), EventID('$a:b'), reason='old')", f"redact(RoomID({ROOM!r}), EventID('$a'), reason=None)", "redact('E403', '$a')", "redact('EMPTY', '$a')"])


@case("matrix", Homeserver, clean=clean)
def files(server):
    ups = ["upload_media(b'abc', mime_type='image/png', filename='a b.png')", "upload_media(b'abc', mime_type='application/octet-stream', filename='é&.bin')", "upload_media(b'', mime_type='text/plain')",
           "upload_media(b'abc')", "upload_media(b'abc', filename='E413')", "upload_media(b'abc', filename='EMPTY')", "upload_media(b'abc', filename='E502')"]
    return client(server) + shows(ups) + ("api.get_download_url(ContentURI('mxc://test/file'))\napi.get_download_url('mxc://test/file', authenticated=True)\n"
                                          "api.get_download_url('http://test/file')\napi.get_download_url('mxc://test')\n")


@case("matrix", Homeserver, clean=clean)
def plain_requests(server):
    calls = ["request('DELETE', '/_matrix/client/v3/devices/D9', {'auth': {'type': 'x'}})", "request('POST', '/_matrix/client/v3/E401', {'a': None})",
             "request('PUT', '/_matrix/client/v3/x', content={'a': 'é'})", *(f"request('POST', '/_matrix/client/v3/{name}', {{}})" for name in ERRORS)]
    return client(server) + "".join(f"await api.{call}\n" for call in calls) + "one = await client.versions()\none.supports('v1.11')\none.supports('v1.2')\n"


@case("matrix", Homeserver, clean=clean)
def no_server(server):
    return (IMPORTS + "session = ClientSession()\napi = HTTPAPI(base_url='http://127.0.0.1:1', token='', client_session=session)\nclient = Client(mxid=UserID(''), device_id=None, api=api, state_store=MemoryStateStore(), sync_store=MemorySyncStore())\n"
            "client.mxid\nclient.device_id\nawait client.whoami()\nawait client.sync()\nclient.crypto\n")


def event(kind, content, number=1, sender=ANN, **more):
    return {"type": kind, "sender": sender, "event_id": f"$e{number}", "origin_server_ts": 1700000000000 + number, "content": content, **more}


def text(body, **more):
    return {"msgtype": "m.text", "body": body, **more}


CONTENTS = [
    text("hello"), text("> <@bot:test> old\n> more\n\nnew", **{"m.relates_to": {"m.in_reply_to": {"event_id": "$old"}}}),
    text("> <@bot:test> old\n\nnew", format="org.matrix.custom.html", formatted_body="<mx-reply>old</mx-reply>new", **{"m.relates_to": {"m.in_reply_to": {"event_id": "$old"}}}),
    text("* new", **{"m.new_content": text("new"), "m.relates_to": {"rel_type": "m.replace", "event_id": "$old"}}),
    text("in thread", **{"m.relates_to": {"rel_type": "m.thread", "event_id": "$root", "is_falling_back": True, "m.in_reply_to": {"event_id": "$last"}}}),
    text("odd", **{"m.relates_to": {}}), text("odd 2", **{"m.relates_to": {"m.in_reply_to": {}}}), text("odd 3", **{"m.relates_to": 7}), text("mention", **{"m.mentions": {"user_ids": [BOT], "room": True}, "x.y": [1, None, {"a": "b"}]}),
    {"msgtype": "m.image", "body": "a.png", "url": "mxc://test/a", "info": {"mimetype": "image/png", "w": 3, "h": 4, "size": 5, "thumbnail_info": {"w": 1}}},
    {"msgtype": "m.file", "body": "text", "filename": "a.pdf", "file": {"url": "mxc://test/b", "key": {"k": "KEY", "alg": "A256CTR", "kty": "oct", "key_ops": ["decrypt"], "ext": True}, "iv": "IV", "hashes": {"sha256": "H"}, "v": "v2"}},
    {"msgtype": "m.audio", "body": "a.ogg", "url": "mxc://test/c", "info": {"duration": 3}, "org.matrix.msc3245.voice": {}}, {"msgtype": "m.video", "body": "v", "url": "mxc://test/v"},
    {"msgtype": "m.location", "body": "here", "geo_uri": "geo:1,2"}, {"msgtype": "m.emote", "body": "waves"}, {"msgtype": "m.notice", "body": "note"}, {"msgtype": "x.new", "body": "??"},
    {"body": "no type"}, {"msgtype": "m.text"}, {}, {"msgtype": "m.text", "body": 7}, {"msgtype": "m.image", "body": "no url"},
]


@case("matrix", Homeserver, clean=clean)
def message_events(server):
    events = [event("m.room.message", content, number, **({"unsigned": {"age": 5, "transaction_id": "t"}} if number % 2 else {})) for number, content in enumerate(CONTENTS)]
    code = client(server) + "one = Answers(1)\nclient.add_event_handler(EventType.ROOM_MESSAGE, one, wait_sync=True)\n"
    for number, message in enumerate(events):
        data = {"next_batch": f"s{number}", "rooms": {"join": {ROOM: {"timeline": {"events": [message], "limited": False}, "state": {"events": []}}}}}
        code += f"tasks = client.handle_sync({data!r})\ntasks\nawait tasks[0]\ngot = one.calls()\nevent = got[{number}][0]\n"
        code += "".join(f"event.{name}\n" for name in ("type", "sender", "room_id", "event_id", "timestamp", "content", "unsigned.age", "content.msgtype", "content.body", "content.serialize()", "content.relates_to",
                                                         "content.relates_to.event_id", "content.formatted_body", "content.url", "content.info", "content.info.mimetype", "content.filename", "content.file"))
    return code


@case("matrix", Homeserver, clean=clean)
def other_events(server):
    member = {"membership": "invite", "displayname": "Bot", "is_direct": True}
    invites = [event("m.room.member", member, 1, state_key=BOT), event("m.room.name", {"name": "New"}, 2, state_key=""), event("m.room.member", {"membership": "join", "displayname": "Ann"}, 3, state_key=ANN)]
    relation = {"m.relates_to": {"rel_type": "m.annotation", "event_id": "$old", "key": "👍"}}
    timeline = [event("m.reaction", relation, 4), event("m.reaction", {}, 5), event("m.reaction", {"m.relates_to": {"key": "x"}}, 6), event("m.room.redaction", {"reason": "r"}, 7, redacts="$old"),
                event("m.room.member", {"membership": "leave"}, 8, state_key=ANN, unsigned={"prev_content": {"membership": "join"}}), event("m.room.encryption", {"algorithm": "m.megolm.v1.aes-sha2", "rotation_period_ms": 5}, 9, state_key=""),
                event("x.unknown", {"a": 1}, 10), event("m.room.encrypted", {"algorithm": "m.megolm.v1.aes-sha2", "ciphertext": "C", "session_id": "S", "device_id": "D", "sender_key": "K"}, 11), {"type": "m.room.message"}]
    data = {"next_batch": "s1", "account_data": {"events": [{"type": "m.direct", "content": {ANN: [ROOM]}}]}, "presence": {"events": [event("m.presence", {"presence": "online"})]},
            "to_device": {"events": [{"type": "x.y", "sender": ANN, "content": {}}]}, "device_one_time_keys_count": {"signed_curve25519": 5}, "device_lists": {"changed": [ANN], "left": []},
            "rooms": {"invite": {"!in:test": {"invite_state": {"events": invites}}}, "join": {ROOM: {"state": {"events": [event("m.room.name", {"name": "Old"}, 12, state_key="")]}, "timeline": {"events": timeline, "limited": True, "prev_batch": "p"},
                                                                                         "ephemeral": {"events": [{"type": "m.typing", "content": {"user_ids": [ANN]}}]}, "account_data": {"events": [{"type": "m.fully_read", "content": {"event_id": "$x"}}]}}},
                      "leave": {"!out:test": {"timeline": {"events": [event("m.room.member", {"membership": "ban", "reason": "bad"}, 13, state_key=BOT)]}}}}}
    code = client(server) + ("client.add_dispatcher(MembershipEventDispatcher)\nones = Answers(1)\ntwos = Answers(1)\nrest = Answers(1)\nbad = Answers()\n"
                             "client.add_event_handler(EventType.REACTION, ones, wait_sync=True)\nclient.add_event_handler(EventType.REACTION, bad, wait_sync=True)\nclient.add_event_handler(InternalEventType.INVITE, twos, wait_sync=True)\n"
                             "client.add_event_handler(EventType.ROOM_ENCRYPTED, rest, wait_sync=True)\n"
                             f"tasks = client.handle_sync({data!r})\ntasks\n" + "".join(f"await tasks[{place}]\n" for place in range(8)))
    for place in range(3):
        code += f"got = ones.calls()\nevent = got[{place}][0]\n" + "".join(f"event.{name}\n" for name in ("event_id", "content.relates_to", "content.relates_to.key", "content.relates_to.event_id", "content.relates_to.rel_type", "content.serialize()"))
    code += "got = twos.calls()\nevent = got[0][0]\n" + "".join(f"event.{name}\n" for name in ("room_id", "sender", "state_key", "content.membership", "content.is_direct", "content.displayname", "content.serialize()", "unsigned.invite_room_state", "prev_content"))
    code += "got = rest.calls()\nevent = got[0][0]\n" + "".join(f"event.{name}\n" for name in ("event_id", "room_id", "sender", "content.ciphertext"))
    code += "".join(f"await rooms.{name}\n" for name in (f"get_member('{ROOM}', '{ANN}')", f"is_encrypted('{ROOM}')", f"get_encryption_info('{ROOM}')", "is_encrypted('!in:test')", "has_full_member_list('!in:test')"))
    return code + (f"one = await rooms.get_member('!in:test', '{ANN}')\none.displayname\none.membership\ninfo = await rooms.get_encryption_info('{ROOM}')\ninfo.serialize()\ninfo.rotation_period_ms\ninfo.rotation_period_msgs\n"
                   "await place.get_next_batch()\nawait place.put_next_batch('s7')\nawait place.get_next_batch()\n"
                   "enc = RoomEncryptionStateEventContent.deserialize({'algorithm': 'm.megolm.v1.aes-sha2'})\nenc.serialize()\nawait rooms.set_encryption_info('!z:test', enc)\nawait rooms.is_encrypted('!z:test')\n")


@case("matrix", Homeserver, clean=clean)
def syncs(server):
    return client(server) + shows(["sync(timeout=10000, full_state=True)", "sync(since='s1', timeout=30000)", "sync(since='E429', timeout=1)", "sync(since='E401')", "sync(since='E502')", "sync(since='ELIST')", "sync(since='EMPTY', filter_id='f')"])
