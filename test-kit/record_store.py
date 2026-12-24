#!/usr/bin/env python3
"""Takes the calls of the storage out of the tests of Hermes and writes them as pieces for `stdlib.py`.

usage: record_store.py OUT [FILE_OR_FOLDER OF tests/...]...

Each test of Hermes that uses a store gives one piece: it opens the same stores and calls the same verbs with the same
arguments, one after the other, at the same time of the clock. The last line has all answers and all rows of the files. The
piece ends before a call with an argument that has no text in Python, such as a function.

Then `stdlib.py OUT` asks Python for the answers, and `STDLIB_FOLDER=OUT cargo test -p ferrmes-stdlib --test python` asks Rust.
"""
import dataclasses
import datetime
import enum
import functools
import inspect
import json
import os
import re
import subprocess
import sys
import threading
from collections.abc import Mapping, Set
from pathlib import Path, PurePath

KIT = Path(__file__).resolve().parent
START = '''import datetime, json, os, sqlite3
from pathlib import Path
from persistence import ProfileScope
from persistence.sqlite import SQLiteBackend
def told(answers, work):
    try:
        answers.append(work())
    except Exception as error:
        answers.append([type(error).__name__, str(error)])
def scope(name):
    os.makedirs(T + "/" + name, exist_ok=True)
    return ProfileScope(T + "/" + name, name)
def backend(*names, **more):
    return SQLiteBackend({scope(name).hermes_home_key: Path(T + "/" + name + "/state.db") for name in names}, **more)
def rows(*names):
    all = []
    for name in names:
        if os.path.exists(T + "/" + name + "/state.db"):
            c = sqlite3.connect(T + "/" + name + "/state.db")
            for (table,) in c.execute("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '%fts%' ORDER BY name").fetchall():
                found = c.execute("SELECT * FROM " + table).fetchall()
                if table == "state_meta":
                    # Hermes writes some of its lines in the order of a set.
                    found.sort()
                if found:
                    all.append([name, table, found])
            c.close()
    return all
'''


class NoText(Exception):
    pass


class Piece:
    """The lines of one test."""

    def __init__(self):
        self.lines, self.modules, self.homes = [], {}, {}
        self.count = 0
        self.is_over = False

    def module(self, name):
        return self.modules.setdefault(name, "m_" + re.sub(r"\W", "_", name))

    def home(self, path):
        """The short name of a profile."""
        name = Path(path).name
        name = name if re.fullmatch(r"[\w-]+", name) else "home"
        return self.homes.setdefault(str(path), name if name not in self.homes.values() else f"{name}{len(self.homes)}")

    def text(self, value):
        if value is None or value is True or value is False or type(value) in (int, str, bytes):
            return repr(value)
        if type(value) is float:
            return repr(value) if value == value and abs(value) != float("inf") else f'float("{value}")'
        if isinstance(value, enum.Enum):
            return f"{self.name(type(value))}.{value.name}"
        if type(value) in (list, tuple):
            inside = ", ".join(map(self.text, value))
            return f"[{inside}]" if type(value) is list else f"({inside},)" if value else "()"
        if isinstance(value, tuple) and hasattr(value, "_fields"):
            return f"{self.name(type(value))}({', '.join(map(self.text, value))})"
        if dataclasses.is_dataclass(value) and not isinstance(value, type):
            fields = (field for field in dataclasses.fields(value) if field.init)
            return f"{self.name(type(value))}({', '.join(f'{field.name}={self.text(getattr(value, field.name))}' for field in fields)})"
        if isinstance(value, datetime.datetime):
            if value.tzinfo not in (None, datetime.UTC):
                raise NoText(repr(value))
            zone = ", tzinfo=datetime.timezone.utc" if value.tzinfo else ""
            parts = (value.year, value.month, value.day, value.hour, value.minute, value.second, value.microsecond)
            return f"datetime.datetime({', '.join(map(str, parts))}{zone})"
        if type(value) is datetime.timedelta:
            return f"datetime.timedelta(seconds={value.total_seconds()!r})"
        if isinstance(value, PurePath):
            return f"Path({str(value)!r})"
        if isinstance(value, Mapping):
            return "{" + ", ".join(f"{self.text(key)}: {self.text(item)}" for key, item in value.items()) + "}"
        if isinstance(value, Set):
            inside = "{" + ", ".join(sorted(map(self.text, value))) + "}" if value else "set()"
            return inside if type(value) is set else f"frozenset({inside if value else ''})"
        if isinstance(value, str):
            return repr(str(value))
        raise NoText(type(value).__name__)

    def name(self, kind):
        if "<locals>" in kind.__qualname__ or kind.__module__.startswith("tests"):
            raise NoText(kind.__qualname__)
        return f"{self.module(kind.__module__)}.{kind.__qualname__}"

    def add(self, line):
        if not self.is_over:
            self.lines.append(line)

    def written(self):
        imports = [f"import {name} as {word}" for name, word in self.modules.items()]
        homes = ", ".join(map(repr, dict.fromkeys(self.homes.values())))
        return "\n".join([*imports, "answers = []", *self.lines, f"[answers, rows({homes})]"])


def plugin():
    """The part that runs in pytest."""
    import fixed
    import pytest
    from persistence.sqlite import SQLiteBackend, SQLiteStore, _backend

    fixed.install()
    out = Path(os.environ["RECORD_STORE"])
    state = threading.local()
    main = threading.main_thread()
    known = set()

    class Now:
        piece = None

    def call(line, work):
        """Does the outermost call of a test at a fixed time and writes it down."""
        piece = Now.piece
        if piece is None or piece.is_over or getattr(state, "depth", 0):
            return work()
        if threading.current_thread() is not main:
            piece.is_over = True
            return work()
        moment = round(fixed.REAL["time"](), 3)
        try:
            text = line(piece)
            piece.add(f"at({moment!r})")
            piece.add(text)
            fixed.at(moment)
        except NoText as error:
            piece.is_over = True
            piece.lines.append(f"# the test goes on with {error}")
        state.depth = 1
        try:
            return work()
        finally:
            state.depth = 0
            fixed.now = None

    def around(kind, name, line):
        real = getattr(kind, name)

        @functools.wraps(real)
        def new(self, *args, **kwargs):
            return call(lambda piece: line(self, piece, args, kwargs), lambda: real(self, *args, **kwargs))
        setattr(kind, name, new)

    def given(piece, args, kwargs):
        return [*map(piece.text, args), *(f"{name}={piece.text(value)}" for name, value in kwargs.items())]

    def new_backend(self, piece, args, kwargs):
        if len(args) != 1 or any(Path(path).name != "state.db" for path in args[0].values()):
            raise NoText("a store with another name")
        piece.count += 1
        self._word = f"b{piece.count}"
        names = [repr(piece.home(key)) for key in args[0]]
        return f"{self._word} = backend({', '.join([*names, *given(piece, (), kwargs)])})"

    def word(thing, piece):
        if getattr(thing, "_word", None) is None or getattr(thing, "_piece", piece) is not piece:
            raise NoText("a store from outside")
        return thing._word

    def new_store(self, piece, args, kwargs):
        backend, scope = args[:2]
        own = word(backend, piece)
        piece.count += 1
        self._word, self._piece = f"s{piece.count}", piece
        return f"{self._word} = {own}.open(scope({piece.home(scope.hermes_home_key)!r}))"

    around(SQLiteBackend, "__init__", new_backend)
    for name in ("close", "reopen"):
        around(SQLiteBackend, name, lambda self, piece, args, kwargs, name=name: f"{word(self, piece)}.{name}()")
    real_init = SQLiteStore.__init__

    def init(self, *args, **kwargs):
        # A store that `open` makes is an outermost call too.
        depth, state.depth = getattr(state, "depth", 0), 0
        try:
            call(lambda piece: new_store(self, piece, args, kwargs), lambda: real_init(self, *args, **kwargs))
        finally:
            state.depth = depth
        for attribute in _backend.CAPABILITY_ATTRIBUTES:
            repository = getattr(self, attribute, None)
            for name, verb in inspect.getmembers(type(repository), callable) if repository is not None else ():
                if not name.startswith("_") and not isinstance(inspect.getattr_static(type(repository), name), (staticmethod, classmethod, type)):
                    wrap(self, repository, attribute, name)

    def wrap(store, repository, attribute, name):
        real = getattr(repository, name)

        @functools.wraps(real)
        def new(*args, **kwargs):
            # Without the flush, the thread that writes the usage takes another time of the clock in each run.
            line = lambda piece: (f"told(answers, lambda: {(own := word(store, piece))}.{attribute}.{name}"
                                  f"({', '.join(given(piece, args, kwargs))}))"
                                  + f"\n{own}.usage.flush_usage()" * (name == "queue_usage"))
            return call(line, lambda: real(*args, **kwargs))
        try:
            setattr(repository, name, new)
        except AttributeError:
            known.add(f"{type(repository).__name__} has slots")

    SQLiteStore.__init__ = init

    class Plugin:
        @pytest.hookimpl(hookwrapper=True)
        def pytest_runtest_protocol(self, item):
            Now.piece = piece = Piece()
            fixed.end()
            yield
            Now.piece = None
            if any(line.startswith("told") for line in piece.lines):
                name = re.sub(r"\W+", "_", item.nodeid.removeprefix("tests/").replace(".py", ""))
                file = out / "cases" / (re.sub(r"\W+", "_", str(item.path.relative_to(Path.cwd() / "tests"))[:-3]) + ".jsonl")
                with file.open("a") as target:
                    target.write(json.dumps([name, piece.written()]) + "\n")

        def pytest_sessionfinish(self):
            for text in known:
                print(text, file=sys.stderr)

    return Plugin()


def pytest_configure(config):
    config.pluginmanager.register(plugin())


def main():
    out, tests = Path(sys.argv[1]).resolve(), sys.argv[2:] or ["tests/contracts", "tests/persistence_sqlite"]
    (out / "cases").mkdir(parents=True, exist_ok=True)
    for old in (out / "cases").glob("*"):
        old.unlink()
    environment = os.environ | {"RECORD_STORE": str(out), "PYTHONPATH": str(KIT)}
    command = [KIT / "venv/bin/python", "-m", "pytest", "-q", "-p", "record_store", "-p", "no:cacheprovider", "--no-header", "--tb=line"]
    subprocess.run([*command, *tests], cwd=KIT / "hermes", env=environment)
    for file in (out / "cases").glob("*.jsonl"):
        pieces = dict(map(json.loads, file.read_text().splitlines()))
        file.unlink()
        text = "\n\n".join(f"# {name}\n{piece}" for name, piece in pieces.items())
        file.with_suffix(".py").write_text(f"{START}\n{text}\n")


if __name__ == "__main__":
    main()
