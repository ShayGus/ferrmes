import datetime, json, os, sqlite3
from pathlib import Path
from persistence import ProfileScope
from persistence.sqlite import SQLiteBackend
from persistence.conversation.sessions import NewSession
from persistence.sqlite.conversation._store.local import POLICY_PREFIX
from persistence.sqlite.gateway import _hosted_work as hosted_work, _local_lineage as lineage, hosted_room_attachments as files, hosted_room_driver as driver, hosted_rooms as rooms
from persistence.sqlite.workers import _receipt as receipts, _runtime_workers as workers
from persistence.gateway.hosted_rooms import HostedMemberGuard, HostedTaskIdentity
os.makedirs(T + "/a", exist_ok=True)
at(1798117375.25)
scope = ProfileScope(T + "/a", "a")
back = SQLiteBackend({scope.hermes_home_key: Path(T + "/a/state.db")})
stores = back.open(scope)
stores.state_meta.set("start", "1")
def told(work):
    try:
        return work()
    except Exception as error:
        return [type(error).__name__, str(error)]
def opened():
    c = sqlite3.connect(T + "/a/state.db")
    c.row_factory = sqlite3.Row
    return c
def put(c, key, value):
    c.execute("INSERT OR REPLACE INTO state_meta(key, value) VALUES (?, ?)", (key, value if isinstance(value, str) else json.dumps(value)))
def table(c, text, *more):
    return [tuple(row) for row in c.execute(text, more).fetchall()]
def person(c, id, source, key, title=None, title_source=None, end=None):
    c.execute("INSERT INTO sessions(id, source, started_at, session_key, title, title_source, end_reason, chat_id, display_name) VALUES (?, ?, 1, ?, ?, ?, ?, ?, ?)", (id, source, key, title, title_source, end, "chat-" + id, "name " + id))

c = opened()
person(c, "head", "discord", "peer"); person(c, "other", "telegram", "peer2"); person(c, "7", "discord", "peer"); person(c, "same", "cli", "local"); person(c, "unrouted", "cli", None)
for owner, target in (("owner", "head"), ("numeric", 7), ("same", "same"), ("missing", "gone"), ("unrouted", "unrouted"), ("far", "other")):
    put(c, POLICY_PREFIX + owner, {"entry": {"session_id": target}, "route": "local"})
put(c, POLICY_PREFIX + "broken", "{bad json")
[sorted(lineage.moved_receipts(c, {"head", "7"}).items()), lineage.moved_receipts(c, {"gone", "same", "unrouted"}), lineage.moved_receipts(c, set()), lineage.moved_receipts(c, {7}), lineage.moved_receipts(c, []), sorted(lineage.moved_receipts(c).items())]

c = opened()
person(c, "one", "cli", "local", "My plan", "user", "compression"); person(c, "two", "cli", "local", None, None, "compression"); person(c, "three", "discord", "lane", "Made by it", "generated"); person(c, "free", "cli", "x")
put(c, POLICY_PREFIX + "one", {"entry": {"session_id": "three"}, "route": "local", "lineage": ["one", "two", "three"]})
moved = lineage.moved_receipts(c, {"three"})
done = lineage.hand_off_conversations(c, moved)
[moved, done, table(c, "SELECT id, source, session_key, chat_id, display_name, title, title_source, hidden FROM sessions ORDER BY id"), table(c, "SELECT key FROM state_meta WHERE key GLOB ? ORDER BY key", POLICY_PREFIX + "*")]

c = opened()
person(c, "one", "cli", "local", "My plan", "user", "reset"); person(c, "two", "cli", "local", None, None, "compression"); person(c, "three", "discord", "lane", "Kept", "user")
put(c, POLICY_PREFIX + "one", {"entry": {"session_id": "three"}, "route": "local", "lineage": ["one", "two", "three"]})
person(c, "bad", "discord", "lane")
put(c, POLICY_PREFIX + "bad", {"entry": {"session_id": "bad"}, "route": "local", "lineage": "no list"})
put(c, POLICY_PREFIX + "bad2", {"entry": {"session_id": "bad"}, "route": "local", "lineage": ["a", 5]})
done = lineage.hand_off_conversations(c, lineage.moved_receipts(c))
[sorted(done.items()), [lineage._segment_root(c, ["one", "two", "three"], target) for target in ("one", "two", "three", "four")], table(c, "SELECT id, source, session_key, title, title_source FROM sessions ORDER BY id"), table(c, "SELECT key FROM state_meta WHERE key GLOB ? ORDER BY key", POLICY_PREFIX + "*")]

c = opened()
person(c, "one", "cli", "local", "My plan", "user", "compression"); person(c, "two", "cli", "local")
put(c, POLICY_PREFIX + "one", {"entry": {"session_id": "two"}, "route": "local", "lineage": ["one", "two"]})
c.commit()
stores.routing.record_session_peer("two", session_key="agent:main:telegram:dm:5", source="telegram", user_id="5", chat_id="5", chat_type="dm", display_name="Ann", origin_json='{"platform": "telegram"}', include_compression_ancestors=True, messaging_lane=True)
[table(c, "SELECT id, source, session_key, user_id, chat_id, display_name, origin_json, title FROM sessions ORDER BY id"), table(c, "SELECT key FROM state_meta WHERE key GLOB ? ORDER BY key", POLICY_PREFIX + "*")]

calls = []
def encode(seq):
    calls.append(seq)
    return json.dumps({"seq": seq})
meta = stores.state_meta
[meta.set_at_admission_boundary("pause", encode), meta.get("pause"), meta.set_at_admission_boundary("pause", encode, expected="no"), meta.set_at_admission_boundary("pause", lambda seq: "next", expected='{"seq": 0}'), meta.get("pause"), calls, told(lambda: meta.set_at_admission_boundary("", encode))]

from gateway.session_policy_credentials import PREFIX
c = opened()
def policy(home, profile=None):
    return {"policy": {"config_secret_ref": PREFIX + json.dumps({"home": home, "profile": profile or home, "print": "é"})}, "route": "agent:old:cli:dm", "entry": {"session_key": "agent:old:cli:dm", "origin": {"profile": "old"}}}
put(c, POLICY_PREFIX + "a", policy("/old/home")); put(c, POLICY_PREFIX + "b", policy("/other")); put(c, POLICY_PREFIX + "c", policy("/old/home", "/other")); put(c, POLICY_PREFIX + "d", {"policy": {"config_secret_ref": "plain"}}); put(c, POLICY_PREFIX + "e", {"policy": 5}); put(c, POLICY_PREFIX + "f", "{bad")
c.commit()
first = stores.profile_identity.rehome_paths({}, {"/old/home": "/new/home"})
again = stores.profile_identity.rehome_paths({}, {"/old/home": "/new/home"})
[first, again, stores.profile_identity.rehome_paths({}), stores.profile_identity.rekey_profile("old", "new"), table(c, "SELECT key, value FROM state_meta WHERE key GLOB ? ORDER BY key", POLICY_PREFIX + "*")]

rows = [{"id": n, "text": "x" * 9000 + "é"} for n in range(1000)]
pages = receipts._split_pages(rows)
c = opened()
c.execute("PRAGMA foreign_keys = OFF")
names = [row[1] for row in c.execute("PRAGMA table_info(worker_receipts)")]
[names, [len(page) for page in pages], receipts._split_pages([]), receipts.wire_result({"annotations": rows, "ok": True}), receipts.wire_result({"annotations": rows[:1]}) == {"annotations": rows[:1]}, receipts.wire_result({"annotations": rows}, "receipt.annotations") == {"annotations": rows}, receipts.wire_result(5), receipts._page_key("e", 3, 1)]

rows = [{"id": n, "text": "y" * 9000 + "é"} for n in range(1000)]
c = opened()
c.execute("PRAGMA foreign_keys = OFF")
needed = [(row[1], row[2]) for row in c.execute("PRAGMA table_info(worker_receipts)") if row[3] and row[4] is None or row[5]]
values = {name: ("x" if "TEXT" in kind else 1) for name, kind in needed} | {"execution_id": "exec", "sequence": 2, "result_json": json.dumps({"annotations": rows})}
c.execute("INSERT INTO worker_receipts(" + ",".join(values) + ") VALUES (" + ",".join("?" * len(values)) + ")", list(values.values()))
def page(sequence, number, **more):
    found = receipts.annotation_page(c, "exec", {"sequence": sequence, "page": number}, **more)
    return [row["id"] for row in found["annotations"]]
def kept():
    return table(c, "SELECT key, length(value) FROM state_meta WHERE key LIKE 'worker-annotations:%' ORDER BY key")
[page(2, 0, cache=False), kept(), page(2, 1), kept(), page(2, 0), told(lambda: page(2, 99)), told(lambda: page(3, 0)), told(lambda: receipts.annotation_page(c, "exec", {"sequence": 2})), told(lambda: receipts.annotation_page(c, "exec", {"sequence": True, "page": 0})), receipts.drop_annotation_pages(c, "exec"), kept()]

c = opened()
c.execute("PRAGMA foreign_keys = OFF")
needed = [(row[1], row[2]) for row in c.execute("PRAGMA table_info(worker_executions)") if row[3] and row[4] is None or row[5]]
def worker(id, session, status):
    values = {name: ("x" if "TEXT" in kind else 1) for name, kind in needed} | {"execution_id": id, "session_id": session, "status": status, "kind": "cron"}
    c.execute("INSERT INTO worker_executions(" + ",".join(values) + ") VALUES (" + ",".join("?" * len(values)) + ")", list(values.values()))
person(c, "s", "cli", "k")
worker("one", "s", "unknown"); worker("two", "s", "running"); worker("admission-worker:1", "s", "unknown"); worker("three", "t", "unknown")
workers.discard_orphan_workers_on_reset(c, ["s"])
[needed, table(c, "SELECT execution_id, session_id, status FROM worker_executions ORDER BY execution_id")]

c = opened()
row = {"room_id": "r", "producer_gateway_id": "g", "producer_epoch": 1, "disposition": "current"}
c.execute("PRAGMA foreign_keys = OFF")
stores.hosted_rooms.create_room(room_id="r", name="Room", members=[], authority_gateway_id="g", authority_epoch=1) if False else None
names = [(row[1], row[2], row[3]) for row in c.execute("PRAGMA table_info(hosted_rooms)")]
[names, told(lambda: hosted_work.scope_disposition(c, row | {"disposition": "invalid"}))]

import functools
cast = driver._optional(int)
text = driver._optional(json.loads)
[cast("5"), cast(None), text('{"a": [1]}'), text(None), told(lambda: cast("x"))]

c = opened()
[table(c, "SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name"), [table(c, "PRAGMA " + name) for name in ("user_version", "journal_mode", "application_id", "page_size", "auto_vacuum", "encoding", "foreign_key_check", "integrity_check")]]

made = told(lambda: stores.hosted_rooms.create_room(placement="profile", room_id="r", name="Room", members=[{"member_id": "m1", "profile": "p1"}], authority_gateway_id="gw", now=100.0))
c = opened()
[str(made)[:300], table(c, "SELECT type, name, tbl_name, sql FROM sqlite_master WHERE name LIKE '%hosted%' ORDER BY type, name")]
