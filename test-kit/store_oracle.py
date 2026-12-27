"""Asks the storage of Hermes v1.0.8 what is right for the Rust package `ferrmes-storage`.

    store_oracle.py HERMES schema              prints the statements that make the tables of a new state.db
    store_oracle.py HERMES scripts FOLDER      writes the scripts that Hermes runs at each open, one file for each
    store_oracle.py HERMES answers STEPS       does the steps of a JSON file, and prints what is stored and read
    store_oracle.py HERMES serve               does each scenario or file case that comes in, one in a line, and prints the
                                               answers. The random tests use it.
    store_oracle.py HERMES read HOME ID        prints a chat from HOME/state.db
    store_oracle.py HERMES journal CASES       lets Hermes choose the journal on disks that fail, and prints the choices
    store_oracle.py HERMES notices CASES       prints what a person reads when state.db does not work
    store_oracle.py HERMES files CASES         does the cases of a JSON file, each in its own process, and prints the
                                               results, the log and the files. Some cases wait for a time limit.
    store_oracle.py HERMES holders CASES       looks for the programs that have a database open, and prints whom Hermes finds
                                               on this system. Also the own locks and the parents of a program

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder.

The steps and the answers are JSON that each program can read. Three kinds of values have a form of their own there:
{"$json": TEXT} is a value that only Python can read from JSON, {"$bytes": HEX} is bytes, and {"error": NAME} stands in
place of a read that Hermes refuses.
"""

import fcntl
import json
import logging
import math
import multiprocessing
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict, fields
from pathlib import Path
from types import SimpleNamespace

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)

from persistence.sqlite import _schema_ddl as ddl
from persistence.conversation.messages import NewMessage, batch_progress
from persistence.conversation.sessions import NewSession, SessionLineageKind
from persistence.sqlite._holder import StoreHolder
from persistence_assembly import open_persistence, profile_scope

HEADER = """\
-- The tables of a new `state.db`, version 35, as Hermes v1.0.8 makes them. Do not change this file by hand:
-- test-kit/store_oracle.py asks Hermes for it. The text is from Hermes (MIT, see test-kit/HERMES-LICENSE).
"""

# What a read gives in Rust too. The rest of a chat belongs to other parts of the port.
SESSION_FIELDS = (
    "source created_source user_id session_key chat_id chat_type thread_id display_name origin model model_config "
    "model_config_corrupt system_prompt cwd git_repo_root profile_name transport_profile started_at ended_at end_reason "
    "message_count tool_call_count"
).split()
MESSAGE_FIELDS = (
    "id role content timestamp tool_call_id tool_calls tool_name effect_disposition token_count finish_reason reasoning "
    "reasoning_content reasoning_details codex_reasoning_items codex_message_items platform_message_id observed "
    "compressed_summary api_content display_kind display_metadata message_uid absorbed_message_uids tool_call_uids "
    "tool_call_uid"
).split()
TABLES = {"system_prompts": "hash", "sessions": "id", "messages": "id"}
RANDOM_NAME = re.compile(r"\b[0-9a-f]{32}\b")
SAVED = Path(__file__).resolve().parents[1] / "crates/storage/tests/hermes"


def schema(folder):
    path = Path(folder) / "state.db"
    StoreHolder(path).close()
    base = sqlite3.connect(path)
    rows = base.execute("SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY rowid").fetchall()
    # SQLite makes its own tables, and those that a search index keeps its data in.
    indexes = [name for _, name, sql in rows if sql.startswith("CREATE VIRTUAL TABLE")]
    own = [f"{name}_{end}" for name in indexes for end in ("data", "idx", "content", "docsize", "config")]
    print(HEADER)
    for _, name, sql in rows:
        if name not in own and not name.startswith("sqlite_"):
            print(f"{sql};")


def scripts(folder):
    """The names are those of files in crates/storage/src. The text is exact: Hermes keeps the check sum of a script, and the other texts are in old chats."""
    for name, script in {
        "declared": ddl.SCHEMA_SQL,
        "meta_indexes": ";\n".join([ddl.LOCAL_LINEAGE_INDEX_SQL, ddl.LOCAL_POLICY_TARGET_INDEX_SQL, ddl.LOCAL_RECEIPT_TARGET_INDEX_SQL, ""]),
        "later_objects": ddl.DEFERRED_INDEX_SQL,
        "list_revision": ddl.SESSIONS_LIST_REVISION_SQL,
        "word_index": ddl.FTS_SQL,
        "substring_index": ddl.FTS_TRIGRAM_SQL,
        "old_word_index": ddl.LEGACY_FTS_SQL,
        "old_substring_index": ddl.LEGACY_FTS_TRIGRAM_SQL,
    }.items():
        Path(folder, f"{name}.sql").write_text(script)
    from session_rules import turns
    texts = {
        "summary_starts": [turns.SUMMARY_PREFIX, turns.LEGACY_SUMMARY_PREFIX, *turns._HISTORICAL_SUMMARY_PREFIXES],
        "requests": [
            turns.COMPRESSION_CONTINUATION_USER_CONTENT, turns._LEGACY_COMPRESSION_CONTINUATION_USER_CONTENT,
            turns.MAX_ITERATIONS_SUMMARY_REQUEST, turns._CODEX_INCOMPLETE_NUDGE, turns._CODEX_ACK_CONTINUATION_NUDGE,
            turns._DEGENERATE_FINAL_NUDGE, turns._DROPPED_TOOLCALL_NUDGE_CONTENT, turns._EMPTY_TOOL_RESPONSE_NUDGE,
            turns._LENGTH_CONTINUATION_NETWORK_STUB, turns._LEGACY_LENGTH_CONTINUATION_NETWORK_STUB, turns._LENGTH_CONTINUATION_OUTPUT_LIMIT,
        ],
        "request_starts": [
            turns._BACKGROUND_PROCESS_NOTIFICATION_PREFIX, turns.HOOK_WAKE_PREFIX, turns.TODO_INJECTION_HEADER + "\n",
            turns._LENGTH_CONTINUATION_DROPPED_TOOLS_PREFIX,
        ],
    }
    Path(folder, "internal_texts.json").write_text(json.dumps(texts, indent=2, ensure_ascii=False) + "\n")


class Log(logging.Handler):
    """Keeps each line that Hermes writes to its log."""

    def __init__(self):
        super().__init__()
        self.lines = []

    def emit(self, record):
        # ferrmes writes the text of the error in place of the traceback of Python.
        reason = f"\n{record.exc_info[1]}" if record.exc_info else ""
        self.lines.append(f"{record.levelname} {record.name}: {record.getMessage()}{reason}")


def filled(record, names):
    """The values of a record. A chat without settings always has {}, so that is left out too."""
    values = {name: getattr(record, name) for name in names}
    return {name: shown(value) for name, value in values.items() if value is not None and (name, value) != ("model_config", {})}


def shown(value):
    if isinstance(value, bytes):
        return {"$bytes": value.hex()}
    return value if is_plain(value) else {"$json": json.dumps(value)}


def is_plain(value, level=1):
    """Other programs read the same value from the JSON of this one."""
    if isinstance(value, str):
        return not any("\ud800" <= ch <= "\udfff" for ch in value)
    if isinstance(value, float):
        return math.isfinite(value)
    if isinstance(value, int):
        return -(2**63) <= value < 2**64
    if isinstance(value, dict):
        value = [*value, *value.values()]
    return not isinstance(value, (list, tuple)) or (level < 100 and all(is_plain(item, level + 1) for item in value))


def given(value):
    """The opposite of shown()."""
    if isinstance(value, dict) and "$json" in value:
        return json.loads(value["$json"])
    if isinstance(value, dict) and "$bytes" in value:
        return bytes.fromhex(value["$bytes"])
    return value


def new(kind, values):
    lists = {field.name for field in fields(kind) if str(field.type).startswith("tuple")}
    values = {name: given(value) for name, value in values.items()}
    return kind(**{name: tuple(value) if name in lists else value for name, value in values.items()})


def do(store, path, step, batches):
    (verb, values), = step.items()
    if verb == "sql":
        with sqlite3.connect(path) as base:
            base.execute(values)
        base.close()
    elif verb == "create":
        if "lineage_kind" in values:
            values = {**values, "lineage_kind": SessionLineageKind(values["lineage_kind"])}
        store.sessions.create(new(NewSession, values))
    elif verb == "append":
        store.messages.append(values["chat"], new(NewMessage, values["message"]))
    elif verb == "append_legacy_batch":
        from persistence.sqlite.conversation._store.messages import append_messages_batch
        append_messages_batch(store.messages._store.holder(), values["chat"], values["messages"])
    elif verb == "append_batch":
        messages = []
        for message in values["messages"]:
            if "snapshot_from" in message:
                previous, index = message["snapshot_from"]
                message = {**message, "db_row_snapshot": batches[previous]["rows"][index]["snapshot"]}
                del message["snapshot_from"]
            messages.append(new(NewMessage, message))
        try:
            result = store.messages.append_batch(values["chat"], messages, chunk_rows=values.get("chunk_rows"))
        except Exception as error:
            if values.get("record") and (progress := batch_progress(error)) is not None:
                batches.append({"rows": [batch_row(row) for row in progress.outcomes], "uids": [asdict(uids) for uids in progress.uids]})
            raise
        if values.get("record"):
            batches.append({"rows": [batch_row(row) for row in result.outcomes]})
    else:
        raise ValueError(f"unknown step {verb}")


def batch_row(row):
    return {"id": int(row.id), "timestamp": row.timestamp, "disposition": row.disposition.value,
            "snapshot": row.db_row_snapshot, "canonical": row.canonical_row, "message_uid": row.message_uid,
            "tool_call_uids": row.tool_call_uids, "tool_call_uid": row.tool_call_uid}


def answer(scenario):
    log = Log()
    logging.basicConfig(handlers=[log], level=logging.NOTSET, force=True)
    with tempfile.TemporaryDirectory() as home:
        def open_store():
            return open_persistence(profile_scope(home=home), eager=True)

        store = open_store()
        path = Path(home) / "state.db"
        start = time.time()
        errors = []
        batches = []
        tips = []
        for step in scenario["steps"]:
            try:
                if "reopen" in step:
                    store.close()
                    store = open_store()
                else:
                    do(store, path, step, batches)
                errors.append(None)
            except Exception as error:
                errors.append(type(error).__name__)
                if scenario.get("record_tips") and hasattr(error, "tip"):
                    tips.append(str(error.tip))
        answer = {"name": scenario["name"], "errors": errors, "stored": stored(path), "read": read(store, scenario["read"])}
        store.close()
        if scenario.get("record_tips"):
            answer["tips"] = tips
        if batches:
            answer["batches"] = batches
        if log.lines:
            answer["log"] = log.lines
        return settled(answer, start, time.time())


def profile_stamps():
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder) / "hermes"
        os.environ["HERMES_HOME"] = str(root)
        for relative, profile in (
            ("hermes", None),
            ("hermes/profiles/workprof", None),
            ("hermes/profiles/workprof/nested", None),
            ("hermes/profiles/Not.A.Name", None),
            ("elsewhere", None),
            ("hermes/profiles/workprof", "other"),
            ("hermes/profiles/workprof", " \t"),
        ):
            home = Path(folder) / relative
            home.mkdir(parents=True, exist_ok=True)
            store = open_persistence(profile_scope(home=home), eager=True)
            chat = f"profile-{len(str(profile))}-{bool(profile)}"
            store.sessions.create(NewSession(session_id=chat, source="cli", profile_name=profile))
            yield {"home": relative, "requested": profile, "stored": store.sessions.get(chat).profile_name}
            store.close()


def stored(path):
    """The rows as they are in the file. A value that is NULL is left out."""
    base = sqlite3.connect(path)
    base.row_factory = sqlite3.Row
    base.text_factory = lambda text: text.decode(errors="replace")
    try:
        return {
            table: [
                {name: value.hex() if isinstance(value, bytes) else shown(value) for name, value in dict(row).items() if value is not None}
                for row in base.execute(f"SELECT * FROM {table} ORDER BY {order}")
            ]
            for table, order in TABLES.items()
        }
    finally:
        base.close()


def read(store, chats):
    def chat(name):
        chat = store.sessions.get(name)
        return chat and filled(chat, SESSION_FIELDS)

    def messages(name):
        return [filled(message, MESSAGE_FIELDS) for message in store.messages.read_transcript(name)]

    def or_error(read, name):
        try:
            return read(name)
        except Exception as error:
            return {"error": type(error).__name__}

    return [{"chat": or_error(chat, name), "messages": or_error(messages, name)} for name in chats]


def settled(answer, start, end):
    """Replaces what is different in each run: the time of the run, and random names in the order of their use."""
    names = {}

    def settle(value):
        if isinstance(value, dict):
            value = {name: item if name == "snapshot" else settle(item) for name, item in value.items()}
            if value.get("timestamp") == "now" and "display_identity" in value:
                value["display_identity"] = "from now"
            return value
        if isinstance(value, list):
            return [settle(item) for item in value]
        if isinstance(value, float) and start <= value <= end + 1:
            return "now"
        if isinstance(value, str):
            return RANDOM_NAME.sub(lambda name: names.setdefault(name[0], f"random-{len(names) + 1}"), value)
        return value

    return settle(answer)


class PreparedConnection:
    """Gives the answers of the case to the statements, and an empty answer when none is left."""

    def __init__(self, file, answers):
        self.file, self.answers, self.statements = file, answers, []

    def execute(self, statement):
        if statement == "PRAGMA database_list":
            return iter_rows([0, "main", self.file])
        self.statements.append(statement)
        answers = self.answers.get(statement, [])
        answer = answers.pop(0) if answers else None
        if isinstance(answer, dict):
            text, code = answer["error"]
            error = (sqlite3.DatabaseError if code in (sqlite3.SQLITE_CORRUPT, sqlite3.SQLITE_NOTADB) else sqlite3.OperationalError)(text)
            error.sqlite_errorcode = code
            raise error
        return iter_rows(None if answer is None else [answer])


def iter_rows(row):
    class Rows:
        def fetchone(self):
            return row
    return Rows()


def journal_case(case):
    import sqlite_support as support
    log = Log()
    logging.basicConfig(handlers=[log], level=logging.NOTSET, force=True)
    support.path_on_cross_vm_fs = lambda _path: case["disk"] == "shared"
    support._path_on_network_fs = lambda _path: case["disk"] == "network"
    support._journal_mode_explicitly_configured = lambda: case["configured"] is not None
    support.resolve_journal_mode = lambda: case["configured"] or "wal"
    # The name is new in each case, because Hermes writes some lines one time for each database.
    conn = PreparedConnection(f"/disk/{case['name']}/state.db", case["answers"])
    try:
        result = support.apply_wal_with_fallback(conn, db_label=case["name"])
    except sqlite3.Error as error:
        result = {"error": type(error).__name__, "text": str(error)}
    return {"name": case["name"], "result": result, "statements": conn.statements, "log": log.lines}


def notice_case(case):
    import storage_user_copy as copy
    error, start, file = case["error"], case["start"], case["file"]
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder).resolve() / ".hermes"
        home = root if case["profile"] == "default" else root / "profiles" / case["profile"]
        home.mkdir(parents=True)
        if case["active_profile"]:
            (root / "active_profile").write_text(case["active_profile"])
        os.environ.update(HOME=folder, HERMES_HOME=str(home))
        copy.set_last_init_error(error)
        failure = copy.describe_storage_failure(error)
        return {
            "failure": [failure.cause, failure.code, failure.gloss, failure.action],
            "unavailable": copy.format_session_db_unavailable(**({"prefix": start} if start else {})),
            "with_details": copy.format_session_db_unavailable(details=True),
            "disk_full": copy.disk_full_notice("Nothing was saved.", path=file),
            "unsaved_reply": copy.unsaved_reply_notice(failure.cause),
            "unsaved_at_exit": copy.unsaved_exit_notice(failure.cause),
            "out_of_space": copy.out_of_space(error),
        }


class FileCase:
    """One case about the file itself. The Rust side is crates/storage/src/store/file_cases.rs."""

    def __init__(self, home):
        self.home, self.stores, self.others, self.pids, self.last_backup = home, {}, {}, {}, None
        self.clock = 1.7e9

    def path(self, name):
        """A name in the home, or `outside/...` for a folder beside it."""
        return self.home / name if not name.startswith("outside") else self.home.parent / name

    def do(self, verb, value):
        return getattr(self, verb)(value)

    def open(self, value):
        name, file = value if isinstance(value, list) else (value, "state.db")
        self.stores[name] = StoreHolder(self.path(file))

    def close(self, name):
        self.stores[name].close()
        del self.stores[name]

    def create(self, value):
        from persistence.sqlite.conversation._store.sessions import create_session
        store, chat = value
        create_session(self.stores[store], chat, "cli")

    def open_read(self, name):
        """Only for reads, as the commands of Hermes do it that show something."""
        self.stores[name] = StoreHolder(self.path("state.db"), read_only=True)

    def chat(self, value):
        """Rows from another connection, so that a case can have each value in each column. The time of a message is one
        second after the one before it. A content can be a list of texts, each with the number of its repeats."""
        name, columns, messages = value
        base = sqlite3.connect(self.path("state.db"), isolation_level=None)

        def insert(table, row):
            names, places = ", ".join(row), ", ".join("?" * len(row))
            base.execute(f"INSERT OR IGNORE INTO {table} ({names}) VALUES ({places})", [given(cell) for cell in row.values()])

        try:
            insert("sessions", {"id": name, "source": "cli", "started_at": 1.7e9, **columns})
            for message in messages:
                self.clock += 1
                if isinstance(content := message.get("content"), list):
                    message = {**message, "content": "".join(text * count for text, count in content)}
                insert("messages", {"session_id": name, "role": "user", "timestamp": self.clock, **message})
        finally:
            base.close()

    def search(self, value):
        """The number and the snippet of each message that a query finds, or everything about it if the case says `full`."""
        from hermes_constants import reset_hermes_home_override, set_hermes_home_override
        from persistence.sqlite.conversation._store.search import search_messages
        store, queries, *options = value
        options = dict(*options)
        is_full = options.pop("full", False)
        fields = None if is_full else ["id", "snippet"]

        def found(query):
            try:
                rows = search_messages(self.stores[store], query, fields=fields, **options)
            except Exception as error:
                return {"error": type(error).__name__, "text": str(error)}
            return [{name: shown(cell) for name, cell in row.items()} if is_full else [shown(cell) for cell in row.values()] for row in rows]

        # With this, a profile of a gateway reads the time for a slow search from its own config.yaml.
        token = set_hermes_home_override(self.home)
        try:
            return [found(query) for query in queries]
        finally:
            reset_hermes_home_override(token)

    def append(self, value):
        from persistence.sqlite.conversation._store.messages import append_message
        store, chat, text, *count = value
        for _ in range(*count or [1]):
            append_message(self.stores[store], chat, "user", text)

    def read(self, value):
        store, chat = value
        rows = self.stores[store]._read_all("SELECT content FROM messages WHERE session_id = ? ORDER BY id", (chat,))
        return [row[0] for row in rows]

    def pragmas(self, value):
        store, *names = value
        return [self.stores[store]._conn.execute(f"PRAGMA {name}").fetchone()[0] for name in names]

    def merge(self, store):
        """Joins parts of the search indexes, and says how many rows that changed. Each statement counts too."""
        from persistence.sqlite._schema import _try_incremental_merge_fts
        holder = self.stores[store]
        before = holder._conn.total_changes
        _try_incremental_merge_fts(holder)
        return holder._conn.total_changes - before

    def mark(self, file):
        """What tells a damaged file from another one, in the note about the tries."""
        from persistence.sqlite._state import repair
        return repair._db_fingerprint(self.path(file))

    def is_journal_chosen(self, _):
        """Whether the owner chose the journal. Without a choice, a new file on a network disk gets no log."""
        from sqlite_support import _journal_mode_explicitly_configured
        return _journal_mode_explicitly_configured()

    def retry_index(self, store):
        from persistence.sqlite._schema import retry_deferred_fts_recovery
        return retry_deferred_fts_recovery(self.stores[store])

    def repair(self, _):
        from persistence.sqlite._state.repair import repair_state_db_schema
        return repair_state_db_schema(self.home / "state.db")["repaired"]

    def repair_for(self, seconds):
        """A repair that waits for a shorter time for another program that repairs the file."""
        from persistence.sqlite._state import repair
        repair._REPAIR_LOCK_TIMEOUT_SECONDS = seconds
        return self.repair(None)

    def backup(self, _):
        """Returns if this is the backup of the last time, or why there is none."""
        from persistence.sqlite._state.repair import _backup_db_file
        path, reason = _backup_db_file(self.home / "state.db")
        is_same, self.last_backup = path and path == self.last_backup, path
        return [is_same, reason]

    def space(self, value):
        """Why a disk of this size with so much free space is too small for a backup and for a repair."""
        from persistence.sqlite._state import repair
        total, free = value
        usage, shutil.disk_usage = shutil.disk_usage, lambda _: SimpleNamespace(total=total, free=free)
        try:
            return [repair._backup_free_space_error(self.home / "state.db"), repair._repair_scratch_space_error(self.home / "state.db")]
        finally:
            shutil.disk_usage = usage

    def lock_index(self, seconds):
        """Whether this program may make the search index again."""
        from persistence.sqlite._state.common import fts_rebuild_admission
        with fts_rebuild_admission(self.home / "state.db", timeout_seconds=seconds) as is_admitted:
            return is_admitted

    def programs(self, value):
        """Several other programs that do the same at the same time."""
        verb, count = value
        code = {
            "open": "from persistence.sqlite._holder import StoreHolder; StoreHolder(path).close(); print(True)",
            "repair": "from persistence.sqlite._state.repair import repair_state_db_schema; print(repair_state_db_schema(path)['repaired'])",
            "write": "import sqlite3; sqlite3.connect(path, timeout=0).executescript('BEGIN EXCLUSIVE; COMMIT'); print(True)",
        }[verb]
        command = [sys.executable, "-c", f"import sys; from pathlib import Path; sys.path.insert(0, {HERMES!r}); path = Path(sys.argv[1]); {code}", self.home / "state.db"]
        programs = [subprocess.Popen(command, stdout=subprocess.PIPE, text=True) for _ in range(count)]
        return [program.communicate()[0].splitlines()[-1] == "True" for program in programs]

    def synchronous_on_macos(self, value):
        from sqlite_support import _apply_synchronous_pragma
        conn = sqlite3.connect(":memory:")
        platform, sys.platform = sys.platform, "darwin"
        try:
            _apply_synchronous_pragma(conn, value, db_label="state.db")
        finally:
            sys.platform = platform
        return conn.execute("PRAGMA synchronous").fetchone()[0]

    def restore_journal(self, _):
        """The last step of a repair, with a new connection."""
        from persistence.sqlite._state.repair import _restore_journal_mode_after_repair
        conn = sqlite3.connect(self.home / "state.db", timeout=0, isolation_level=None)
        _restore_journal_mode_after_repair(self.home / "state.db", None, conn=conn)
        conn.close()

    def saved_messages(self, _):
        """The messages in the folder where a store put its lost log."""
        folder, = self.home.glob("state.db.retired-wal-*")
        conn = sqlite3.connect(folder / "state.db")
        rows = conn.execute("SELECT content FROM messages ORDER BY id").fetchall()
        conn.close()
        return [row[0] for row in rows]

    def saved_path(self, _):
        """The line with the path of the database in the note beside a saved log."""
        note, = self.home.glob("state.db.retired-wal-*/manifest.json")
        line, = (line for line in note.read_text().splitlines() if line.startswith('  "database"'))
        return line

    def in_transaction(self, value):
        """Copies the log, or closes the store, while its connection has a transaction. Then the copy fails."""
        name, verb = value
        conn = self.stores[name]._conn
        conn.execute("BEGIN IMMEDIATE")
        if verb == "close":
            self.close(name)
        else:
            self.stores[name]._try_wal_checkpoint()
            conn.execute("ROLLBACK")

    def kinds(self, errors):
        """What an error of SQLite is about: another program, a search index, the list of tables, the file. The next answer is about the file too, for a read, and the last one is the error that a caller gets."""
        from persistence.sqlite import _holder
        from persistence.sqlite._backend import _store_error
        from persistence.sqlite._schema import _is_fts_write_corruption_error
        from persistence.sqlite._state.health import is_structural_corruption_error
        operational = {getattr(sqlite3, f"SQLITE_{name}") for name in "ERROR PERM ABORT BUSY LOCKED READONLY INTERRUPT IOERR FULL CANTOPEN PROTOCOL SCHEMA".split()}

        def stops_writes(error):
            """The end of _execute_write. It looks for damage only in the other errors."""
            return not isinstance(error, sqlite3.OperationalError) and StoreHolder._is_structural_corruption_error(error)

        answers = []
        for code, text in errors:
            kind = sqlite3.OperationalError if code & 0xFF in operational else sqlite3.IntegrityError if code & 0xFF == sqlite3.SQLITE_CONSTRAINT else sqlite3.DatabaseError
            error = kind(text)
            error.sqlite_errorcode = code
            tests = [_holder.is_sqlite_lock_error, _is_fts_write_corruption_error, _holder.is_malformed_schema_error, stops_writes, is_structural_corruption_error]
            answers.append([*(test(error) for test in tests), type(_store_error(error)).__name__])
        return answers

    def read_errors(self, value):
        """A read whose first tries fail. Returns how often it ran."""
        (store, count), runs = value, []

        def work(_conn):
            runs.append(1)
            if len(runs) <= count:
                error = sqlite3.OperationalError("disk I/O error")
                error.sqlite_errorcode = sqlite3.SQLITE_IOERR
                raise error

        try:
            self.stores[store]._read_retrying_ioerr(work)
        except sqlite3.OperationalError as error:
            return [len(runs), str(error)]
        return [len(runs), None]

    def umask(self, mask):
        os.umask(int(mask, 8))

    def config(self, text):
        (self.home / "config.yaml").write_text(text)

    def sql(self, value):
        """Another connection of this program."""
        file, script = value
        for name, other in self.others.items():
            if isinstance(other, subprocess.Popen):
                script = script.replace(f"PID_OF_{name}", str(other.pid))
        base = sqlite3.connect(self.path(file), isolation_level=None)
        try:
            base.executescript(script)
        finally:
            base.close()

    def old(self, value):
        """Gives the file an older form, with scripts from the folder old_files."""
        for name in value if isinstance(value, list) else [value]:
            self.sql(["state.db", (SAVED / "old_files" / f"{name}.sql").read_text()])

    def dump(self, _):
        """Everything in the file: what is different from a new file, the rows of all tables, and the search indexes."""
        return dump(self.home / "state.db")

    def optimize_available(self, store):
        """Whether the user can give the search indexes the present form."""
        from persistence.sqlite.admin._maintenance import _FtsStorageOptimizer
        return _FtsStorageOptimizer(self.stores[store]).fts_optimize_available()

    def optimize(self, value):
        """Gives the search indexes the present form, and makes the file smaller if the case says so."""
        from persistence.sqlite.admin._maintenance import _FtsStorageOptimizer
        store, vacuum = value
        return _FtsStorageOptimizer(self.stores[store]).optimize_fts_storage(vacuum=vacuum)

    def backfill_cwds(self, store):
        from persistence.sqlite.conversation._store.sessions import backfill_acp_session_cwd
        return backfill_acp_session_cwd(self.stores[store])

    def retag(self, value):
        """Marks the chats of the task board in this folder."""
        from persistence.sqlite.conversation._store.core import retag_kanban_worker_sessions
        store, folder = value
        return retag_kanban_worker_sessions(self.stores[store], folder)

    def health(self, _):
        """Whether the file works, or whether nobody can know it."""
        from persistence.core.admin import HealthCheckUnavailable
        from persistence.sqlite._state.repair import _db_opens_cleanly
        reason = _db_opens_cleanly(self.home / "state.db")
        return "works" if reason is None else "unknown" if isinstance(reason, HealthCheckUnavailable) else "damaged"

    def query(self, value):
        file, statement = value
        base = sqlite3.connect(self.path(file))
        try:
            return [list(row) for row in base.execute(statement)]
        finally:
            base.close()

    def hold(self, value):
        """Another connection that stays open, with a transaction. A number of seconds ends it later."""
        name, script, *seconds = value
        base = sqlite3.connect(self.home / "state.db", isolation_level=None, check_same_thread=False)
        try:
            base.execute("SELECT COUNT(*) FROM sqlite_master").fetchone()
            base.execute(script)
        except sqlite3.Error:
            base.close()
            raise
        if seconds:
            threading.Timer(seconds[0], base.close).start()
        else:
            self.others[name] = base

    def program(self, value):
        """Another program that has the file open, and that can hold a lock."""
        name, statement = value if isinstance(value, list) else (value, "SELECT 1")
        code = "import sqlite3, sys; c = sqlite3.connect(sys.argv[1], isolation_level=None); c.execute('SELECT * FROM sessions').fetchall(); c.execute(sys.argv[2]); print(flush=True); input()"
        program = subprocess.Popen([sys.executable, "-c", code, self.home / "state.db", statement], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        if not program.stdout.readline():
            program.communicate()
            return "refused"
        self.others[name] = program
        self.pids[str(program.pid)] = name

    def end(self, name):
        other = self.others.pop(name, None)
        if other is None:
            return
        if isinstance(other, subprocess.Popen):
            other.communicate(b"\n")
        else:
            other.close()

    def can_fail(self, step):
        """A change of the file by somebody else, which the state of the file can make impossible. Returns if it worked."""
        (verb, value), = step.items()
        try:
            self.do(verb, value)
        except (OSError, sqlite3.Error):
            return False
        return True

    def write(self, value):
        file, text = value
        self.path(file).write_text(text)

    def link(self, value):
        """The first name becomes a link to the second one."""
        name, target = map(self.path, value)
        name.symlink_to(target)

    def hard_link(self, value):
        """The first name becomes another name of the second file."""
        name, target = map(self.path, value)
        name.hardlink_to(target)

    def pipe(self, name):
        os.mkfifo(self.path(name))

    def open_here(self, name):
        """An open with only the name of the file."""
        os.chdir(self.home)
        self.stores[name] = StoreHolder(Path("state.db"))

    def open_for(self, value):
        """An open that waits for a shorter time."""
        name, seconds = value
        StoreHolder._WRITE_PATIENCE_S = seconds
        try:
            self.open(name)
        finally:
            StoreHolder._WRITE_PATIENCE_S = 20.0

    def write_for(self, value):
        """A write that waits for a shorter time."""
        name, seconds = value
        self.stores[name]._execute_write(lambda conn: conn.execute("UPDATE sessions SET title = NULL"), patience_s=seconds)

    def waits(self, _):
        """How long an open, and the write of a chat or a message wait."""
        return [StoreHolder._WRITE_PATIENCE_S, StoreHolder._TRANSCRIPT_WRITE_PATIENCE_S]

    def lock_file(self, value):
        """Holds the lock file of another program, with a text about its owner."""
        name, file, owner = value
        self.others[name] = open(self.path(file), "a+")
        self.others[name].truncate(0)
        self.others[name].write(owner)
        self.others[name].flush()
        fcntl.flock(self.others[name], fcntl.LOCK_EX)

    def manifest(self, _):
        """The text about a saved log, with the type in place of each value that is different in each run."""
        def shape(value):
            if isinstance(value, dict):
                return {name: name if name in ("sha256", "python", "sqlite", "captured_at") else shape(item) for name, item in value.items()}
            if isinstance(value, list):
                return [shape(item) for item in value]
            return "number" if type(value) is int else value

        path, = self.home.glob("state.db.retired-wal-*/manifest.json")
        manifest = json.loads(path.read_text())
        return [list(manifest), shape(manifest)]

    def is_suspect(self, value):
        """Whether a program with this command line can be a Hermes that has the file open."""
        from persistence.sqlite._state.holders import _argv_scoped_to_other_home, _looks_like_hermes
        file, *lines = value
        lines = [[word.replace("FOLDER", str(self.home.parent)) for word in line.split(" ")] for line in lines]
        return [_looks_like_hermes(line) and not _argv_scoped_to_other_home(line, self.path(file)) for line in lines]

    def write_at(self, value):
        """Changes some bytes. A negative place counts from the end."""
        file, place, digits = value
        with open(self.path(file), "r+b") as file:
            file.seek(place, os.SEEK_SET if place >= 0 else os.SEEK_END)
            file.write(bytes.fromhex(digits))

    def flip_at(self, value):
        """Changes some bits of one byte. A byte after the end counts as 0."""
        file, place, bits = value
        byte = self.path(file).read_bytes()[place:place + 1] or b"\0"
        self.write_at([file, place, f"{byte[0] ^ int(bits, 16):02x}"])

    def damage(self, value):
        """Destroys the first or the last page of a table, as a bad disk does."""
        table, place = value
        base = sqlite3.connect(self.home / "state.db")
        try:
            base.execute("PRAGMA wal_checkpoint(TRUNCATE)")
            row, (size,) = base.execute("SELECT rootpage FROM sqlite_master WHERE name = ?", (table,)).fetchone(), base.execute("PRAGMA page_size").fetchone()
        finally:
            base.close()
        if row is None:
            raise sqlite3.OperationalError(f"no such table: {table}")
        page, = row
        if place == "last":
            # The first page of a large table has the numbers of the others. Its first byte is 5. A small table has only one page.
            start = (page - 1) * size
            content = self.path("state.db").read_bytes()
            if content[start] == 5:
                page = int.from_bytes(content[start + 8:start + 12], "big")
        self.write_at(["state.db", (page - 1) * size + 3, "ffffffff"])

    def text(self, file):
        return self.path(file).read_text()

    def make_folder(self, file):
        self.path(file).mkdir(parents=True, exist_ok=True)

    def rename(self, value):
        os.replace(*map(self.path, value))

    def copy(self, value):
        """Writes into the old file, so it stays the same file for the system."""
        shutil.copyfile(*map(self.path, value))

    def remove(self, file):
        self.path(file).unlink()

    def rights(self, value):
        file, mode = value
        self.path(file).chmod(int(mode, 8))

    def files(self, folder):
        """Other parts of Hermes make files in the home too, so there only the files of the store count."""
        folder = self.path(folder)
        names = [str(path.relative_to(folder)) for path in sorted(folder.rglob("*"))]
        names = [name for name in names if folder != self.home or name.startswith(("state.db", "cache"))]
        return [[name, oct((folder / name).lstat().st_mode & 0o777)] for name in names]


def dump(path):
    """The rows that a migration changes are in many tables, so this shows all of them. A value that is NULL is left out."""
    inner = re.compile(r"(messages_fts|messages_fts_trigram|messages_fts_cjk)_(data|idx|content|docsize|config)|sqlite_.*")
    waiting = "fts_v22_trash_"
    names = "SELECT name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY name"
    new, base = sqlite3.connect(":memory:"), sqlite3.connect(path)
    base.text_factory = lambda text: text.decode(errors="replace")
    try:
        new.executescript((SAVED / "tables.sql").read_text())
        expected, stored = dict(new.execute(names)), dict(base.execute(names))
        objects = {name: stored.get(name) for name in sorted(expected.keys() | stored.keys()) if stored.get(name) != expected.get(name)}
        tables = [name for name, sql in stored.items() if sql.startswith("CREATE TABLE") and not inner.fullmatch(name) and not name.startswith(waiting)]
        rows = {}
        for table in tables:
            cursor = base.execute(f'SELECT * FROM "{table}" ORDER BY rowid')
            columns = [column[0] for column in cursor.description]
            rows[table] = [{name: value.hex() if isinstance(value, bytes) else "now" if isinstance(value, float) and value > 1.79e9 else value for name, value in zip(columns, row) if value is not None} for row in cursor]
        for row in rows.get("messages", []):
            if row["timestamp"] == "now" and "display_identity" in row:
                row["display_identity"] = "from now"
        # Another program can still have the tokenizer of the index for Chinese text, so nobody can read that one.
        indexes = [name for name, sql in stored.items() if sql.startswith("CREATE VIRTUAL TABLE") and name != "messages_fts_cjk"]
        return {
            "objects": {name: sql for name, sql in objects.items() if not inner.fullmatch(name)},
            "rows": {table: found for table, found in rows.items() if found},
            "indexes": {name: words_of(base, name) for name in indexes},
        }
    finally:
        base.close()


def words_of(base, index):
    """How many words an index has, from how many messages, and if they are the words of the messages."""
    base.execute(f"CREATE VIRTUAL TABLE temp.words USING fts5vocab(main, {index}, instance)")
    count = list(base.execute("SELECT COUNT(*), COUNT(DISTINCT doc) FROM temp.words").fetchone())
    base.execute("DROP TABLE temp.words")
    try:
        base.execute(f"INSERT INTO {index}({index}, rank) VALUES('integrity-check', 1)")
        base.rollback()
        return [*count, "right"]
    except sqlite3.DatabaseError as error:
        return [*count, str(error)]


def file_case(case):
    """Runs in a process of its own, because Hermes writes some lines and tries some repairs one time for each process."""
    os.umask(0o022)
    log = Log()
    home = Path(os.environ["HERMES_HOME"])
    logging.basicConfig(handlers=[log], level=logging.NOTSET, force=True)
    run, results = FileCase(home), []
    for step in case["steps"]:
        (verb, value), = step.items()
        try:
            results.append(run.do(verb, value))
        except Exception as error:
            results.append({"error": type(error).__name__, "text": str(error)})
    # Other parts of Hermes write to the log too, for example about config.yaml.
    lines = [line for line in log.lines if line.split()[1].startswith("hermes_state")]
    for pid, name in run.pids.items():
        lines = [re.sub(rf"\b{pid}\b", f"PID_OF_{name}", line) for line in lines]
    for name in list(run.others):
        run.end(name)
    return {"name": case["name"], "results": results, "log": lines}


# What is different in each run, and what stands in its place.
CHANGES = [
    (r"\d{8}[-_]\d{6}(-\d+)?Z?([-_]\d+)?", "TIME"),
    (r"\d{4}-\d\d-\d\dT[\d:.]+(\+00:00|Z)?", "TIME"),
    (r"\b1[789]\d{8}\.\d+", "SECONDS"),
    (r"\d+/\d+ pages", "N/N pages"),
    (r"\((\d+), '", "(PID, '"),
    (r"\bpid \d+(: [^)]*| \([^)]*\))?", "pid PID"),
    (r"\bpid (PID_OF_\w+): [^)]*", r"pid \1: COMMAND"),
    (r"\bPID (\w+) \([^)]*\)", r"PID \1 (COMMAND)"),
    (r"\bPID \d+", "PID N"),
    (r"acquired \d+s ago", "acquired Ns ago"),
    (r"\d{5,} min\b", "N min"),
    (r'"holder_pids":( ?)\[\d+\]', r'"holder_pids":\1[PID]'),
    (r'"\d+:[0-9a-f]{32}"', '"SIZE:HASH"'),
    (r"\bin \d+\.\ds\.", "in N s."),
    (r"\b[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}\b", "RANDOM"),
    (r"^[0-9a-f]{32}$", "RANDOM"),
    (r"hermes-cjk-probe-\w+", "hermes-cjk-probe-RANDOM"),
    (r"\b(elapsed|admission_wait)=\d+ms", r"\1=Nms"),
]


def home_of(case, folder):
    """The home of a case. In its name, `\\xff` stands for a byte that is no UTF-8."""
    return Path(folder).resolve() / os.fsdecode(case.get("home", "home").encode().replace(rb"\xff", b"\xff"))


def same_in_each_run(value, folder):
    if isinstance(value, dict):
        return {name: same_in_each_run(item, folder) for name, item in value.items()}
    if isinstance(value, list):
        return [same_in_each_run(item, folder) for item in value]
    if isinstance(value, str):
        # An unknown byte looks like this when Hermes writes the text to stderr.
        value = value.replace(folder, "FOLDER").encode("utf-8", "backslashreplace").decode()
        for pattern, name in CHANGES:
            value = re.sub(pattern, name, value)
    return value


def file_case_in_copy(case):
    """Runs in a copy of this process. The copy has the modules of Hermes already, so it starts at once."""
    def run(home):
        os.environ["HERMES_HOME"] = str(home)
        sender.send(file_case(case))

    context = multiprocessing.get_context("fork")
    with tempfile.TemporaryDirectory() as folder:
        home = home_of(case, folder)
        home.mkdir()
        receiver, sender = context.Pipe(duplex=False)
        copy = context.Process(target=run, args=(home,))
        copy.start()
        sender.close()
        result = receiver.recv()
        copy.join()
        return same_in_each_run(result, str(home.parent))


def file_cases(path):
    def run(case):
        with tempfile.TemporaryDirectory() as folder:
            home = home_of(case, folder)
            home.mkdir()
            (home.parent / "outside-tmp").mkdir()
            command = [sys.executable, __file__, HERMES, "file", json.dumps(case)]
            done = subprocess.run(command, env={**os.environ, "HERMES_HOME": str(home), "HERMES_JOURNAL_MODE": "delete", "TMPDIR": str(home.parent / "outside-tmp")}, capture_output=True, text=True)
            if done.returncode:
                raise RuntimeError(done.stderr)
            return json.dumps(same_in_each_run(json.loads(done.stdout), str(home.parent)))

    with ThreadPoolExecutor(8) as pool:
        print("[", ",\n".join(pool.map(run, json.loads(Path(path).read_text()))), "]", sep="\n")


def held_file(root, case):
    """A program with one file open. `then` says what happens to the name of the file after that."""
    path = root / case["holds"]
    holder = subprocess.Popen(["/bin/sh", "-c", 'exec 3< "$1"; echo open; read line', "sh", path], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    assert holder.stdout.readline() == b"open\n", case
    then = case.get("then")
    if then == "rename":
        path.rename(path.with_name("moved"))
    elif then:
        path.unlink()
    if then == "replace":
        path.write_text("new")
    return holder


def lock_case(steps):
    """Two stores hold the locks of one open database. A step `program` says if the log stays when another program opens and closes the file."""
    from persistence.sqlite._state import lockguard

    answers = []
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder).resolve() / "state.db"
        conn = sqlite3.connect(path)
        conn.executescript("PRAGMA journal_mode=WAL; CREATE TABLE sessions (id)")
        stores = {}
        for verb, *store in steps:
            if verb == "hold":
                stores[store[0]] = lockguard.hold(path, stores.get(store[0]))
            elif verb == "release":
                lockguard.release(stores[store[0]])
            elif verb == "drop":
                # What another part of the program can do by mistake: the system drops the locks of SQLite then.
                for suffix in ("", "-shm"):
                    path.with_name(path.name + suffix).open("rb").close()
            else:
                code = "import sqlite3, sys; base = sqlite3.connect(sys.argv[1]); base.execute('SELECT * FROM sessions').fetchall(); base.close()"
                subprocess.run([sys.executable, "-c", code, path], check=True)
                answers.append(path.with_name("state.db-shm").exists())
        conn.close()
    return answers


def parent_case(name):
    """Whether Hermes knows a test run by its parents. The parent of the parent has this name, and nothing is in the environment."""
    code = f"import sys; sys.path.insert(0, {HERMES!r}); from persistence.sqlite._state.guard import _has_pytest_ancestor; print(_has_pytest_ancestor())"
    with tempfile.TemporaryDirectory() as folder:
        runner = Path(folder) / "run_tests_parallel.py"
        runner.write_text("sh -c '\"$@\"; exit $?' sh \"$@\"; exit $?")
        done = subprocess.run([name, runner, sys.executable, "-c", code], executable="/bin/sh", capture_output=True, text=True, check=True)
        return done.stdout == "True\n"


def holder_case(case):
    """The database has two folders, a link to the inner one, and a link to the file."""
    from persistence.sqlite._state.dbfile import iter_deleted_sqlite_sidecar_holders
    from persistence.sqlite._state.holders import _argv_scoped_to_other_home, foreign_state_db_holders

    if "locks" in case:
        return lock_case(case["locks"])
    if "parent" in case:
        return parent_case(case["parent"])
    if "arguments" in case:
        return _argv_scoped_to_other_home(case["arguments"], Path(case["asks"]))
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder).resolve()
        inner = root / "outer" / "inner"
        inner.mkdir(parents=True)
        (root / "link").symlink_to(inner)
        for home in (root, root / "outer", inner):
            for name in ("state.db", "state.db-wal", "state.db-shm", "other"):
                (home / name).write_text(name)
        if case["holds"].endswith("alias"):
            # macOS can show either name of a file with two names, so only one case has such a file, and only on Linux.
            os.link(inner / "state.db", inner / "alias")
        (inner / "link.db").symlink_to("state.db")
        holder = held_file(root, case)
        try:
            asked = Path(f"{root}/{case['asks']}")
            found = {
                "foreign": foreign_state_db_holders(asked),
                "deleted": iter_deleted_sqlite_sidecar_holders(asked),
            }
        finally:
            holder.communicate()
        # A program that this test did not start says something about this computer only.
        return {name: [target.replace(str(root), "ROOT") for pid, target in holders if pid == holder.pid] for name, holders in found.items()}


if not os.environ.get("HERMES_HOME"):
    sys.exit("Set HERMES_HOME to an empty folder.")
if WORK == "schema":
    with tempfile.TemporaryDirectory() as folder:
        schema(folder)
elif WORK == "scripts":
    scripts(ARGUMENTS[0])
elif WORK == "answers":
    scenarios = json.loads(Path(ARGUMENTS[0]).read_text())
    print("[", ",\n".join(json.dumps(answer(scenario)) for scenario in scenarios), "]", sep="\n")
elif WORK == "profile-stamps":
    print(json.dumps(list(profile_stamps()), indent=2))
elif WORK == "serve":
    for line in sys.stdin:
        case = json.loads(line)
        print(json.dumps(answer(case) if "read" in case else file_case_in_copy(case)), flush=True)
elif WORK == "read":
    home, chat = Path(ARGUMENTS[0]), ARGUMENTS[1]
    store = open_persistence(profile_scope(home=home), eager=True)
    print(json.dumps({"stored": stored(home / "state.db"), "read": read(store, [chat])}, indent=1))
    store.close()
elif WORK == "journal":
    cases = json.loads(Path(ARGUMENTS[0]).read_text())
    print("[", ",\n".join(json.dumps(journal_case(case)) for case in cases), "]", sep="\n")
elif WORK == "holders":
    cases = json.loads(Path(ARGUMENTS[0]).read_text())
    answers = [json.dumps(holder_case(case)) if case.get("only", sys.platform) == sys.platform else "null" for case in cases]
    print("[", ",\n".join(answers), "]", sep="\n")
elif WORK == "notices":
    cases = json.loads(Path(ARGUMENTS[0]).read_text())
    print("[", ",\n".join(json.dumps(notice_case(case)) for case in cases), "]", sep="\n")
elif WORK == "files":
    file_cases(ARGUMENTS[0])
elif WORK == "file":
    print(json.dumps(file_case(json.loads(ARGUMENTS[0]))))
else:
    sys.exit(__doc__)
