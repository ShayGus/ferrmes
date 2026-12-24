import sqlite3, datetime, contextlib, pathlib, os

c = sqlite3.connect(":memory:")
r = c.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT, data BLOB, x REAL)")
[r.fetchone(), r.rowcount, r.lastrowid, r.description, c.in_transaction, c.total_changes, c.isolation_level, c.row_factory]

c = sqlite3.connect(T + "/a.db")
c.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT)")
r = [c.in_transaction]
k = c.execute("INSERT INTO t (name) VALUES (?)", ("a",))
r += [k.lastrowid, k.rowcount, c.in_transaction, c.total_changes, k.description]
k = c.executemany("INSERT INTO t (name) VALUES (?)", [("b",), ["c"]])
r += [k.rowcount, k.lastrowid]
c.commit()
r += [c.in_transaction]
k = c.execute("UPDATE t SET name = name || :s WHERE id > :n", {"s": "!", "n": 1})
r += [k.rowcount, k.lastrowid]
c.rollback()
k = c.execute("SELECT * FROM t ORDER BY id")
r += [k.description, k.rowcount, k.fetchone(), k.fetchmany(), k.fetchmany(5), k.fetchone(), k.fetchall()]
r += [list(c.execute("SELECT name AS n, 1 + 1, 2.5, NULL, x'00ff' FROM t")), next(c.execute("SELECT 5"))]
c.close()
d = sqlite3.connect(T + "/a.db")
r + [d.execute("SELECT count(*) FROM t").fetchone(), os.path.exists(T + "/a.db")]

c = sqlite3.connect(":memory:")
c.row_factory = sqlite3.Row
r = c.execute("SELECT 1 AS a, 'x' AS Bb").fetchone()
[r["a"], r["bb"], r[0], r[-1], r[0:1], r.keys(), len(r), tuple(r), dict(r), list(r), r == c.execute("SELECT 1 AS a, 'x' AS Bb").fetchone(), type(r).__name__, isinstance(r, sqlite3.Row), bool(r), "x" in r]

c = sqlite3.connect(":memory:")
c.row_factory = sqlite3.Row
c.execute("SELECT 1 AS a").fetchone()["b"]

c = sqlite3.connect(":memory:")
c.row_factory = sqlite3.Row
c.execute("SELECT 1 AS a").fetchone()[4]

c = sqlite3.connect(":memory:")
c.row_factory = lambda cursor, row: [cursor.description[0][0], row]
c.execute("SELECT 1 AS a").fetchall()

sqlite3.connect(":memory:").execute("SELECT * FROM nothing")

sqlite3.connect(":memory:").execute("SELEC 1")

sqlite3.connect(":memory:").execute("SELECT 1; SELECT 2")

sqlite3.connect(":memory:").execute("SELECT 1; -- end").fetchall()

sqlite3.connect(":memory:").execute("").fetchall()

sqlite3.connect(":memory:").execute("SELECT ?")

sqlite3.connect(":memory:").execute("SELECT ?", (1, 2))

sqlite3.connect(":memory:").execute("SELECT :a", {"b": 1})

sqlite3.connect(":memory:").execute("SELECT ?", ([],))

sqlite3.connect(":memory:").execute("SELECT :a", {"a": {}})

sqlite3.connect(":memory:").execute("SELECT ?", (2**70,))

sqlite3.connect(":memory:").execute("SELECT ?", 5)

sqlite3.connect(":memory:").execute(5)

sqlite3.connect(":memory:").executemany("SELECT ?", [(1,)])

[sqlite3.connect(":memory:").execute("SELECT ?, ?, ?, ?, typeof(?)", (True, None, 1.5, b"x", "é")).fetchone(), sqlite3.connect(":memory:").execute("SELECT $a, @b", {"a": 1, "b": 2}).fetchone()]

c = sqlite3.connect(":memory:")
c.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL)")
c.execute("INSERT INTO t VALUES (1, 'a')")
r = []
for sql in ("INSERT INTO t VALUES (1, 'b')", "INSERT INTO t VALUES (2, 'a')", "INSERT INTO t VALUES (2, NULL)"):
    try:
        c.execute(sql)
    except sqlite3.IntegrityError as e:
        r += [str(e), e.sqlite_errorcode, e.sqlite_errorname, e.args, isinstance(e, sqlite3.DatabaseError), isinstance(e, sqlite3.Error)]
r

c = sqlite3.connect(":memory:")
c.close()
c.execute("SELECT 1")

c = sqlite3.connect(":memory:")
k = c.execute("SELECT 1")
k.close()
k.fetchone()

sqlite3.connect("/nowhere/x.db")

try:
    sqlite3.connect("/nowhere/x.db")
except sqlite3.OperationalError as e:
    r = [str(e), e.sqlite_errorname, e.sqlite_errorcode == sqlite3.SQLITE_CANTOPEN]
r

sqlite3.connect(pathlib.Path(T, "none.db").as_uri() + "?mode=ro", uri=True)

open(T + "/bad.db", "wb").write(b"no database at all" * 100)
sqlite3.connect(T + "/bad.db").execute("SELECT * FROM t")

a = sqlite3.connect(T + "/lock.db", timeout=0.05)
b = sqlite3.connect(T + "/lock.db", timeout=0.05, isolation_level=None)
a.execute("CREATE TABLE t (x)")
b.execute("BEGIN IMMEDIATE")
try:
    a.execute("INSERT INTO t VALUES (1)")
except sqlite3.OperationalError as e:
    r = [str(e), e.sqlite_errorname, e.sqlite_errorcode, e.sqlite_errorcode & 0xFF == sqlite3.SQLITE_BUSY]
r + [b.in_transaction, b.isolation_level, a.in_transaction]

c = sqlite3.connect(":memory:")
k = c.executescript("CREATE TABLE t (x); INSERT INTO t VALUES (1); INSERT INTO t VALUES (2);")
[c.execute("SELECT x FROM t").fetchall(), k.fetchall(), c.in_transaction]

sqlite3.connect(":memory:").executescript("CREATE TABLE t (x); NOT SQL;")

c = sqlite3.connect(":memory:")
c.execute("CREATE TABLE t (x)")
with c:
    c.execute("INSERT INTO t VALUES (1)")
r = [c.in_transaction]
try:
    with c:
        c.execute("INSERT INTO t VALUES (2)")
        raise ValueError("x")
except ValueError:
    r += [c.in_transaction, c.execute("SELECT x FROM t").fetchall()]
r

c = sqlite3.connect(":memory:")
c.execute("CREATE TABLE t (id INTEGER PRIMARY KEY, x)")
k = c.execute("/* new */ -- line\n insert INTO t (x) VALUES (7) RETURNING id, x")
[k.fetchall(), k.rowcount, k.lastrowid, c.in_transaction]

c = sqlite3.connect(":memory:")
[c.execute("PRAGMA foreign_keys").fetchone(), c.execute("PRAGMA journal_mode").fetchone(), c.execute("PRAGMA user_version = 4").fetchall(), c.execute("PRAGMA user_version").fetchone()]

with contextlib.closing(sqlite3.connect(":memory:")) as c:
    r = c.cursor().execute("SELECT 1 UNION SELECT 2").fetchall()
r

c = sqlite3.connect(":memory:")
c.execute("CREATE VIRTUAL TABLE d USING fts5(body)")
c.execute("INSERT INTO d VALUES ('hello world')")
c.execute("SELECT body, snippet(d, 0, '[', ']', '', 3) FROM d WHERE d MATCH 'world'").fetchall()

sqlite3.connect(":memory:").execute("SELECT CAST(x'ff' AS TEXT)").fetchall()

[issubclass(e, sqlite3.DatabaseError) for e in (sqlite3.OperationalError, sqlite3.InterfaceError, sqlite3.ProgrammingError, sqlite3.IntegrityError, sqlite3.DataError, sqlite3.NotSupportedError, sqlite3.InternalError, sqlite3.Error)]
