"""A clock and new names that are the same in Python and in Rust, for a comparison that writes them into a store.

After `at(1700000000.5)`, `time.time()` and `datetime.now()` give this time, and `uuid.uuid4()` and
`secrets.token_hex()` count from the number of the call of `at`. The Rust side is in `crates/stdlib/tests/python/fixed.rs`.
"""
import datetime
import random
import secrets
import sqlite3  # noqa: F401 (it must see the real `datetime`)
import time
import uuid

REAL = {"datetime": datetime.datetime, "time": time.time, "time_ns": time.time_ns, "uuid4": uuid.uuid4, "token_hex": secrets.token_hex, "uniform": random.uniform}
now = None
step = made = 0


def at(moment):
    global now, step, made
    now, step, made = moment, step + 1, 0


def end():
    global now, step
    now, step = None, 0


def number():
    global made
    made += 1
    return made


class OfAny(type):
    def __instancecheck__(cls, value):
        return isinstance(value, REAL["datetime"]) if cls is Moment else super().__instancecheck__(value)

    def __subclasscheck__(cls, other):
        return issubclass(other, REAL["datetime"]) if cls is Moment else super().__subclasscheck__(other)


class Moment(datetime.datetime, metaclass=OfAny):
    """`datetime` with the fixed clock. What it makes is a real `datetime`."""

    def __new__(cls, *args, **named):
        kind = REAL["datetime"] if cls is Moment else cls
        return REAL["datetime"].__new__(kind, *args, **named)

    @classmethod
    def now(cls, tz=None):
        return cls.fromtimestamp(time.time(), tz)


Moment.__module__, Moment.__name__, Moment.__qualname__ = "datetime", "datetime", "datetime"


def install():
    time.time = lambda: REAL["time"]() if now is None else now
    time.time_ns = lambda: REAL["time_ns"]() if now is None else round(now * 1000) * 1_000_000
    uuid.uuid4 = lambda: REAL["uuid4"]() if now is None else uuid.UUID(hex=f"{step:08x}000040008000{number():012x}")
    secrets.token_hex = lambda size=32: REAL["token_hex"](size) if now is None else (f"{step:08x}{number():08x}" * size)[:2 * size]
    random.uniform = lambda a, b: REAL["uniform"](a, b) if now is None else a
    datetime.datetime = Moment
