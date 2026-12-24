"""How Python values of Hermes look in JSON. The gateway, the test kit and a store in another program use it.

The first part is about the store: how the contract tests talk to a store in another program. One JSON object per line.

request   {"handle": 3, "repo": "sessions", "verb": "create", "args": [...], "kwargs": {...}}
answer    {"ok": <value>}   or   {"error": {"$": "NotFound", "args": [...], "attrs": {...}}}

Other requests: begin {"home"} -> backend number (a new empty home, for each test), end, open {"store", "scope"} -> handle number,
same_store {"handle", "other"}, begin_epoch {"store", "scope", "instance_id"}, close_store_under {"home"}, reopen,
capabilities, close. All of these have the "backend" number. After `open`, a call names its "handle". A call on an open thing names its "ref" (see "$ref" below).

A request can also have: "now" (the test's own clock in seconds: use it as the time), "tz" (time zone,
if not UTC), and "limits" (a limit that the test made smaller). A record that the test wants filled in comes back in "out": {"hold_result": {...}}.
"log": [["WARNING", "hermes_state", "text"]] in an answer goes to the log of the test (a few tests read it).
A function of the test comes as {"$fn": 5}. To call it, the store sends {"call": 5, "args": [...]} on the same
connection and reads one line {"ok": ...} or {"error": ...}. It does this before it sends the answer.

Values are plain JSON. What JSON cannot hold has a "$" tag:
  {"$": "NewSession", "f": {...}}   a record (Python dataclass or named tuple) with its fields
  {"$enum": "RowVisibility", "v": "active"}   {"$tuple": [...]}   {"$set": [...]}   {"$bytes": "<base64>"}   {"$path": "/x"}
  {"$time": "2026-01-01T00:00:00+00:00"}   {"$float": "nan"}   {"$map": [[key, value], ...]}
  {"$int": "18446744073709551616"}   a whole number with more than 64 bits, which many readers of JSON refuse or round
  {"$codes": [55357, 56832]}   text with half characters (surrogates). A Rust String cannot hold them.   {"$ref": 7, "kind": "iterator"}
"""
import base64
import collections.abc
import contextlib
import dataclasses
import datetime
import enum
import inspect
import math
import pkgutil
import sys
import types
from importlib import import_module  # by its name, because a test of Hermes can replace it in its module
from pathlib import Path, PurePath


def module(name):
    """The module with this name. As in `from package import module`, the package can still have a module that a test
    of Hermes took out of `sys.modules`."""
    package, _, last = name.rpartition(".")
    if name not in sys.modules and isinstance(found := getattr(sys.modules.get(package), last, None), types.ModuleType):
        return found
    return import_module(name)


def is_error(cls):
    return issubclass(cls, BaseException)


def is_enum(cls):
    return issubclass(cls, enum.Enum)


def is_named_tuple(cls):
    return issubclass(cls, tuple) and hasattr(cls, "_fields")


PARTS = {
    "$codes": lambda codec, x, v: "".join(map(chr, x)),
    "$tuple": lambda codec, x, v: tuple(codec.dec(part) for part in x),
    "$set": lambda codec, x, v: (frozenset if v.get("frozen") else set)(codec.dec(part) for part in x),
    "$map": lambda codec, x, v: {codec.dec(key): codec.dec(part) for key, part in x},
}
TEXTS = {
    "$bytes": base64.b64decode, "$path": Path, "$time": datetime.datetime.fromisoformat, "$float": float, "$int": int,
}


class Codec:
    def __init__(self, make_ref=None, get_ref=None):
        self.make_ref, self.get_ref, self.get_fn, self.functions = make_ref, get_ref, None, None
        self.by_name, self.names = {}, {}

    def twin(self):
        """The same codec for one call: its functions are its own."""
        c = Codec(self.make_ref, self.get_ref)
        self.name(int)
        c.by_name, c.names = self.by_name, self.names
        return c

    def _load(self):
        import persistence
        mods = [persistence]
        for m in pkgutil.walk_packages(persistence.__path__, "persistence."):
            if ".sqlite" not in m.name:
                mods.append(import_module(m.name))
        mods += [sys.modules[n] for n in ("builtins",)]
        for mod in mods:
            for v in vars(mod).values():
                if inspect.isclass(v):
                    self._name(v)

    def _name(self, cls):
        if cls in self.names:
            return self.names[cls]
        n = cls.__name__
        if self.by_name.get(n, cls) is not cls:
            n = f"{cls.__module__}.{cls.__qualname__}"
        self.by_name[n], self.names[cls] = cls, n
        return n

    def name(self, cls):
        if not self.by_name:
            self._load()
        if cls in self.names:
            return self.names[cls]
        return f"{cls.__module__}:{cls.__qualname__}"

    def cls(self, name):
        if not self.by_name:
            self._load()
        if name in self.by_name:
            return self.by_name[name]
        mod, _, qual = name.partition(":")
        obj = module(mod)
        for part in qual.split("."):
            obj = getattr(obj, part)
        return obj

    def enc(self, v):
        if v is None or v is True or v is False:
            return v
        t = type(v)
        if isinstance(v, enum.Enum):
            return {"$enum": self.name(t), "v": self.enc(v.value)}
        if isinstance(v, str):
            if any("\ud800" <= ch <= "\udfff" for ch in v):
                return {"$codes": [ord(ch) for ch in v]}
            return str(v) if t is not str else v
        if isinstance(v, int):
            return int(v) if -(1 << 63) <= v < 1 << 64 else {"$int": str(int(v))}
        if isinstance(v, float):
            return float(v) if math.isfinite(v) else {"$float": repr(float(v))}
        if isinstance(v, (bytes, bytearray, memoryview)):
            return {"$bytes": base64.b64encode(bytes(v)).decode()}
        if isinstance(v, PurePath):
            return {"$path": str(v)}
        if isinstance(v, datetime.datetime):
            return {"$time": v.isoformat()}
        if dataclasses.is_dataclass(v) and not isinstance(v, type):
            return {"$": self.name(t), "f": {f.name: self.enc(getattr(v, f.name)) for f in dataclasses.fields(v)}}
        if isinstance(v, tuple):
            if hasattr(v, "_fields"):
                return {"$": self.name(t), "f": {n: self.enc(getattr(v, n)) for n in v._fields}}
            return {"$tuple": [self.enc(x) for x in v]}
        if isinstance(v, list):
            return [self.enc(x) for x in v]
        if isinstance(v, (set, frozenset)):
            return {"$set": [self.enc(x) for x in v], "frozen": isinstance(v, frozenset)}
        if isinstance(v, collections.abc.Mapping):
            if all(type(k) is str for k in v) and not any(k.startswith("$") for k in v):
                return {k: self.enc(x) for k, x in v.items()}
            return {"$map": [[self.enc(k), self.enc(x)] for k, x in v.items()]}
        if isinstance(v, BaseException):
            return self.enc_error(v)
        if isinstance(v, type):
            return {"$class": self.name(v)}
        if callable(v) and self.functions is not None:
            self.functions.append(v)
            return {"$fn": len(self.functions) - 1}
        if self.make_ref:
            return self.make_ref(v)
        raise TypeError(f"the storage wire cannot carry {t.__module__}.{t.__qualname__}")

    def known(self, name, *kinds):
        """The class with this name, if it is of one of these kinds. JSON from outside can also look like a value of the
        wire, so this loads no new package."""
        if type(name) is str and (":" not in name or name.partition(":")[0].partition(".")[0] in sys.modules):
            with contextlib.suppress(AttributeError, ImportError, ValueError):
                cls = self.cls(name)
                return cls if isinstance(cls, type) and any(kind(cls) for kind in kinds) else None

    def dec(self, v):
        """The value of Python. A dictionary with a name such as `$ref` that is no value of the wire stays a dictionary."""
        if isinstance(v, list):
            return [self.dec(x) for x in v]
        if not isinstance(v, dict):
            return v
        tag, x = next(iter(v.items()), ("", None))
        if tag.startswith("$"):
            if tag == "$" and "args" in v and self.known(x, is_error):
                return self.dec_error(v)
            if tag == "$" and "f" in v and (cls := self.known(x, dataclasses.is_dataclass, is_named_tuple)):
                f = {k: self.dec(x) for k, x in v["f"].items()}
                if is_named_tuple(cls):
                    return cls(**f)
                o = object.__new__(cls)  # the sender's own validated record; no second validation
                for k, x in f.items():
                    object.__setattr__(o, k, x)
                return o
            if tag == "$enum" and "v" in v and (cls := self.known(x, is_enum)):
                return cls(self.dec(v["v"]))
            if tag in PARTS and type(x) is list:
                return PARTS[tag](self, x, v)
            if tag in TEXTS and type(x) is str:
                return TEXTS[tag](x)
            if tag == "$class" and (cls := self.known(x, lambda cls: True)):
                return cls
            if tag == "$fn":
                return self.get_fn(x)
            if tag == "$ref" and type(x) is int:
                return self.get_ref(v)
        return {k: self.dec(x) for k, x in v.items()}

    def enc_error(self, e):
        out = {"$": self.name(type(e)), "args": [self.enc(a) for a in e.args],
               "attrs": {k: self.enc(x) for k, x in vars(e).items() if not k.startswith("__")}}
        if isinstance(e, OSError):  # Python keeps these three in another place
            out["attrs"] |= {k: self.enc(getattr(e, k)) for k in ("errno", "strerror", "filename") if getattr(e, k) is not None}
        if isinstance(e, ImportError):
            out["attrs"]["name"] = e.name
        if isinstance(e, SystemExit):
            out["attrs"]["code"] = self.enc(e.code)
        if e.__cause__ is not None:
            out["cause"] = {"$": self.name(type(e.__cause__)), "args": [str(a) for a in e.__cause__.args], "attrs": {}}
        return out

    def dec_error(self, v):
        cls = self.cls(v["$"])
        e = cls.__new__(cls)
        e.args = tuple(self.dec(a) for a in v["args"])
        if isinstance(e, SystemExit):  # its `__init__` does this
            e.code = e.args[0] if len(e.args) == 1 else e.args or None
        for k, x in v.get("attrs", {}).items():
            setattr(e, k, self.dec(x))
        if v.get("cause"):
            e.__cause__ = self.dec_error(v["cause"])
        return e
