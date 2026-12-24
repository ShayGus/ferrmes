import json, os, sqlite3
from pathlib import Path
from persistence import ProfileScope
from persistence.sqlite import SQLiteBackend
from persistence.conversation.sessions import NewSession
from persistence.conversation.messages import NewMessage, TranscriptRead, TranscriptView
def told(work):
    try:
        return work()
    except Exception as error:
        return [type(error).__name__, str(error)]
def opened(name="one"):
    home = T + "/" + name
    os.makedirs(home, exist_ok=True)
    scope = ProfileScope(home, name)
    backend = SQLiteBackend({scope.hermes_home_key: Path(home + "/state.db")})
    return backend, backend.open(scope)

backend, store = opened()
[store.read_only, store.scope.name, os.path.exists(T + "/one/state.db"), str(store.store_path)]

backend, store = opened()
store.state_meta.set("k", "a")
[store.state_meta.get("k"), store.state_meta.get("x"), os.path.exists(T + "/one/state.db")]

backend, store = opened()
store.state_meta.set("k", "a")
c = sqlite3.connect(T + "/one/state.db")
[c.execute("SELECT type, name, sql FROM sqlite_master ORDER BY name").fetchall(), c.execute("PRAGMA user_version").fetchone(), c.execute("PRAGMA application_id").fetchone(), c.execute("PRAGMA journal_mode").fetchone()]

backend, store = opened()
store.sessions.create(NewSession(session_id="s1", source="cli"))
[store.sessions.get("s1") is not None, store.sessions.get("s2")]

backend, store = opened()
store.sessions.create(NewSession(session_id="s1", source="cli"))
ids = [store.messages.append("s1", NewMessage(role=r, content=c, timestamp=t)) for r, c, t in (("user", "hello", 1700000000.5), ("assistant", "hi é", 1700000001.0), ("user", "again", 1700000002.25))]
rows = store.messages.read_transcript("s1", TranscriptRead(view=TranscriptView.ACTIVE))
[ids, [(r.role, r.content, r.timestamp) for r in rows]]
