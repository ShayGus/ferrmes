"""The line between the gateway in Rust and the agent in Python.

Both programs can ask each other. A message is one line of JSON.

    {"id": 7, "thread": 1, "cx": 3, "on": value, "do": "send", "args": [...], "named": {...}, "as": "ref"}
        calls `on.send(...)`. An empty `do` calls `on` itself, and a message without `args` reads the field. `as` says
        in which form the result comes back. Without it, the answer has the value, and an `async` function has done its
        work. `ref` is the same, but the result stays where it is, also a list. With `later`, the answer has the work of
        an `async` function before somebody waits for it.
    {"id": 7, "thread": 1, "cx": 3, "wait": value}   waits for the work of an `async` function, or for a task
        `in` is the question of the other side that the thread does at this time, and `async` says that a task waits
        for the answer, so that other work goes on
    {"cancel": 7}                      ends the work of this question, as `task.cancel()` does
    {"re": 7, "ok": value}             the answer, or `"error": {...}`. `told` is there when the work saw a cancel
    {"end": 5}                         a thread of Rust is gone

Any message can also have:
    "drop": [[number, count], ...]     the other side does not have these objects any more
    "leave", "drop_snap", "ended"      the same for the contexts and the snapshots of Rust and the threads of Python
    "env": {name: value or null}       changes of the environment of the process. The first message of Python has all of
                                       it as "environ", and the folder of Hermes as "root"
    "globals": {"module:name": value}  variables of modules that Rust changed
    "classes": {name: {...}}           what the other side must know about a class, before its first object
    "vars": {name: value}              context variables that have another value now
    "out": {place: value}              a list or a dictionary among the arguments that the call changed

Values have the format of `wire.py`, and these forms in addition:
    {"$py": n, "class": "module:Name"}  an object that lives in Python. `value` can have the plain value of it
    {"$rs": n, "class": "module:Name"}  an object that lives in Rust
    {"$name": "module:path"}  {"$module": "module"}  {"$loop": true}
    {"$make": "datetime:timedelta", "args": [1, 0, 0]}  a plain value of a library that both programs have
    {"$time": text, "zone": zone, "fold": 0}  a time with a zone that has more than one offset
A dictionary with a name that begins with `$` always travels as `$map`, so JSON from outside never looks like one of
these.

`thread` says where a call runs. 1 is the event loop: Rust and Python have one each, and they count as the same one.
Each other thread of Rust has a thread of Python, so `threading.local` and locks work. A thread that waits for an answer
does the calls that come for it, as if the other program were a function that it called. A thread of Python can have an
event loop of its own, such as the one of the MCP servers. Then `async` functions run on that loop.

`cx` is the context of `contextvars`. Each context of Rust has one in Python. A context that Rust copied begins with
`from`, the number of a snapshot of the other one, and `snap` in an answer is the number of a new snapshot.
"""
import asyncio
import collections
import contextlib
import contextvars
import dataclasses
import datetime
import enum
import functools
import gc
import inspect
import itertools
import json
import logging
import os
import sys
import threading
import types
import weakref
from queue import SimpleQueue
from threading import get_ident

from ferrmes_wire import Codec, is_named_tuple, module as module_of

NOTHING = object()
CONTEXT = contextvars.ContextVar("ferrmes_context")  # the context of Rust that this one is, or that it comes from
PROBE = contextvars.ContextVar("ferrmes_probe")
SPECIAL = {}  # the methods with two underscores that a stand-in can have


def follow(content, path):
    """The object at the end of `path`. The first name is a key of `content`, and the others are fields."""
    first, *rest = path.split(".")
    return functools.reduce(getattr, rest, content[first])


def named(name):
    """The object with this name, such as `agent.i18n:t`."""
    module, _, path = name.partition(":")
    module = module_of(module)
    if not path:
        return module
    names, first = vars(module), path.partition(".")[0]
    if first == "__dict__":  # Rust reads and changes the dictionary itself, and not a copy of it
        content = collections.UserDict()
        content.data = names
        names = {first: content}
    elif first not in names and "__getattr__" in names:  # a module that imports its parts at their first use
        names = {first: names["__getattr__"](first)}
    if first not in names:
        raise AttributeError(f"module {module.__name__!r} has no attribute {first!r}")
    return follow(names, path)


def name_of(thing):
    return f"{thing.__module__}:{thing.__qualname__}"


def is_whole(text):
    """Whether it has no half of a surrogate pair. Rust cannot hold such a text."""
    try:
        return text.isascii() or bool(text.encode())
    except UnicodeEncodeError:
        return False


class Thing:
    """An object of Python in a message from Rust. The thread that receives finds it at once, because Rust can drop it
    before another thread reads the message."""
    __slots__ = ("it",)

    def __init__(self, it):
        self.it = it


# The objects of Rust.


class StandIn:
    """An object of Rust. `_ferrmes` has the line, the number and the name of its class."""
    __slots__ = ("_ferrmes", "__weakref__")

    def __getattr__(self, name):
        line, _, known = object.__getattribute__(self, "_ferrmes")
        if name.startswith("__") and name != "__dict__":  # `__dict__` is a copy
            real = known.real()
            if name == "__dataclass_fields__" and real is not None:
                return getattr(real, name)
            raise AttributeError(f"'{known.name}' object has no attribute '{name}'")
        return line.ask(on=self, do=name)

    def __setattr__(self, name, value):
        self._ferrmes[0].ask(on=self, do="__setattr__", args=(name, value))

    def __delattr__(self, name):
        self._ferrmes[0].ask(on=self, do="__delattr__", args=(name,))

    @property
    def __class__(self):
        return self._ferrmes[2].real() or type(self)

    def __repr__(self):
        return self._ferrmes[0].ask(on=self, do="__repr__", args=())

    def __str__(self):
        return self._ferrmes[0].ask(on=self, do="__str__", args=())

    def __copy__(self):
        return self._ferrmes[0].call("copy:copy", (self,), {})

    def __deepcopy__(self, _):
        return self._ferrmes[0].call("copy:deepcopy", (self,), {})


def special(name):
    """A method such as `__len__`. Python looks for it only in the class."""
    def method(self, *args, **more):
        return self._ferrmes[0].ask(on=self, do=name, args=args, named=more)

    async def later(self, *args, **more):
        return await self._ferrmes[0].ask_async(on=self, do=name, args=args, named=more)

    return later if name in ("__aenter__", "__aexit__", "__anext__") else method


SPECIAL.update({name: special(name) for name in (
    "__call__", "__len__", "__bool__", "__contains__", "__getitem__", "__setitem__", "__delitem__", "__iter__", "__next__",
    "__enter__", "__exit__", "__aenter__", "__aexit__", "__aiter__", "__anext__", "__eq__", "__hash__", "__lt__", "__le__",
    "__gt__", "__ge__", "__int__", "__float__", "__fspath__")})
SPECIAL["__await__"] = lambda self: self._ferrmes[0].ask_async(wait=self).__await__()


class ClassOfRust:
    """What Python knows about a class of Rust."""

    def __init__(self, name, bases=(), special=()):
        self.name, self.bases = name, bases
        body = {method: SPECIAL[method] for method in special if method in SPECIAL}
        if "__eq__" in body:
            body.setdefault("__hash__", SPECIAL["__hash__"])
        self.stand_in = type(name.rpartition(":")[2].rpartition(".")[2], (StandIn,), {"__slots__": (), **body})

    def real(self):
        """The class of Python, for `isinstance`. When nobody loaded its module, nobody can ask for it either, and then a
        class that it comes from is enough. `asyncio` would use the inner parts of a task or a future, so these two only
        look like something that a function can wait for."""
        for name in (self.name, *self.bases) if self.name not in ("asyncio:Task", "asyncio:Future") else ():
            module, _, path = name.partition(":")
            if module in sys.modules:
                with contextlib.suppress(AttributeError, KeyError):
                    return follow(vars(sys.modules[module]), path)
        return None


class FromRust:
    """The objects of Rust that Python has now."""

    def __init__(self, line):
        self.line, self.lock = line, threading.RLock()
        self.known, self.counts, self.numbers = {}, collections.Counter(), {}
        self.dead = collections.deque()
        self.classes = {}

    def get(self, value):
        number = value["$rs"]
        with self.lock:
            self.counts[number] += 1
            thing = self.known[number][0]() if number in self.known else None
            if thing is None:
                thing = self.make(number, value)
                self.known[number] = weakref.ref(thing, lambda _: self.dead.append(number)), id(thing)
                self.numbers[id(thing)] = number
        return thing

    def make(self, number, value):
        name = value.get("class", "builtins:object")
        if make := value.get("make"):  # the real object of a library, for the plugin of a person
            values = Values(self.line)
            return named(make[0])(*map(values.dec, make[1]), **{key: values.dec(item) for key, item in make[2].items()})
        if name in ("builtins:builtin_function_or_method", "builtins:function", "builtins:method"):
            return function_of_rust(self.line, number, value)
        if name == "builtins:coroutine":
            return coroutine_of_rust(self.line, number)
        known = self.classes.get(name) or self.classes.setdefault(name, ClassOfRust(name))
        thing = object.__new__(known.stand_in)
        object.__setattr__(thing, "_ferrmes", (self.line, number, known))
        return thing

    def learn(self, classes):
        for name, parts in classes.items():
            self.classes[name] = ClassOfRust(name, **parts)

    def number(self, thing):
        """The number of an object that came from Rust, or None."""
        number = self.numbers.get(id(thing))
        return number if number in self.known and self.known[number][0]() is thing else None

    def dropped(self):
        """The objects that nobody in Python has any more, each with the number of times that it came."""
        gone = []
        while self.dead:
            number = self.dead.popleft()
            with self.lock:
                if number in self.known and self.known[number][0]() is None:
                    _, place = self.known.pop(number)
                    if self.numbers.get(place) == number:  # else a newer object has the same place
                        del self.numbers[place]
                    gone.append([number, self.counts.pop(number)])
        return gone


def function_of_rust(line, number, value):
    """A function of Rust as a function of Python, because Hermes looks at its name, its arguments and its kind."""
    on = {"$rs": number}
    if value.get("async"):
        async def function(*args, **more):
            return await line.ask_async(on=on, do="", args=args, named=more)
    else:
        def function(*args, **more):
            return line.ask(on=on, do="", args=args, named=more)
    if name := value.get("name"):
        function.__module__, _, function.__qualname__ = name.rpartition(":")
        function.__name__ = name.rpartition(".")[2].rpartition(":")[2]
    if (parameters := value.get("parameters")) is not None:
        function.__signature__ = signature(parameters)
    return function


def signature(names):
    """A signature from names such as `event`, `*args`, `**named`. Names after `*args` or a single `*` need their name."""
    usual, parameters = inspect.Parameter.POSITIONAL_OR_KEYWORD, []
    for name in names:
        stars = len(name) - len(name.lstrip("*"))
        kind = (usual, inspect.Parameter.VAR_POSITIONAL, inspect.Parameter.VAR_KEYWORD)[stars]
        if stars == 1:
            usual = inspect.Parameter.KEYWORD_ONLY
        if name != "*":
            parameters.append(inspect.Parameter(name[stars:], kind))
    return inspect.Signature(parameters)


async def coroutine_of_rust(line, number):
    return await line.ask_async(wait={"$rs": number})


class ToRust:
    """The objects of Python that Rust has now."""

    def __init__(self):
        self.lock, self.things, self.numbers, self.next = threading.RLock(), {}, {}, itertools.count(1)

    def number(self, thing):
        with self.lock:
            number = self.numbers.get(id(thing))
            if number is None:
                number = self.numbers[id(thing)] = next(self.next)
                self.things[number] = [thing, 0]
            self.things[number][1] += 1
        return number

    def drop(self, gone):
        kept = []  # their end can run code of Hermes, and that must not happen with the lock
        with self.lock:
            for number, count in gone:
                entry = self.things[number]
                entry[1] -= count
                if not entry[1]:
                    del self.things[number], self.numbers[id(entry[0])]
                    kept.append(entry)
        return kept


# The values.

PLAIN = (type(None), bool, float, bytes)
FUNCTIONS = (types.FunctionType, types.MethodType, functools.partial)
MAPPINGS = (collections.OrderedDict, collections.defaultdict, types.MappingProxyType)


# Values of libraries that never change, and what makes them again.
PARTS = {
    ("datetime", "date"): lambda value: (value.year, value.month, value.day),
    ("datetime", "time"): lambda value: (value.hour, value.minute, value.second, value.microsecond, value.tzinfo),
    ("datetime", "timedelta"): lambda value: (value.days, value.seconds, value.microseconds),
    ("datetime", "timezone"): datetime.timezone.__getinitargs__,
    ("decimal", "Decimal"): lambda value: (str(value),),
    ("zoneinfo", "ZoneInfo"): lambda value: (value.key,) if value.key else (),
}


class Values(Codec):
    """The values of one message."""

    def __init__(self, line):
        super().__init__()
        self.line, self.classes, self.inside = line, {}, set()

    def _load(self):
        self._name(object)  # the name of a class has its module here, so there is nothing to look up

    def known(self, name, *kinds):
        """All names come from Rust itself."""
        cls = named(name)
        return cls if any(kind(cls) for kind in kinds) else None

    def name(self, cls):
        """The name of a class. Rust also gets what it must know about it."""
        name = name_of(cls)
        if name not in self.line.told and name not in self.classes:
            self.classes[name] = about(cls)
        return name

    def enc(self, value):
        kind = type(value)
        if kind is str:
            return value if is_whole(value) else self.keep(value)
        if kind in PLAIN or kind is int:
            return super().enc(value)
        if kind is list:
            return [self.enc(item) for item in value]
        if kind is dict or kind in MAPPINGS:
            if all(type(key) is str and key[:1] != "$" and is_whole(key) for key in value):
                return {key: self.enc(item) for key, item in value.items()}
            return {"$map": [[self.enc(key), self.enc(item)] for key, item in value.items()]}
        if kind in (tuple, set, frozenset):
            return super().enc(value)
        if (number := self.line.from_rust.number(value)) is not None:
            return {"$rs": number}
        if value is self.line.loop:
            return {"$loop": True}
        if parts := PARTS.get((kind.__module__, kind.__name__)):
            return {"$make": f"{kind.__module__}:{kind.__name__}", "args": [self.enc(part) for part in parts(value)]}
        if kind is datetime.datetime and type(zone := value.tzinfo) not in (type(None), datetime.timezone):
            # The text has only the offset at this time, and the zone has the one of each time.
            return {"$time": value.isoformat(), "zone": self.enc(zone), "fold": value.fold}
        if isinstance(value, type):
            return {"$class": self.name(value)} if can_find(value) else self.keep(value)
        if kind is types.ModuleType and value.__name__.startswith(("gateway.", "tui_gateway.", "plugins.platforms.")):
            return {"$module": value.__name__}
        if kind is object and (name := self.line.names.get(id(value))):
            return {"$name": name}
        if isinstance(value, BaseException):
            return self.enc_error(value)
        if isinstance(value, enum.Enum):
            return {**super().enc(value), "n": value.name} if can_find(kind) else self.keep(value)
        if kind is getattr(sys.modules.get("hermes_scope"), "_Node", None):
            token = value.change.token
            if type(token) is NodeOfRust:
                return self.enc(token.node)
            return {"$py": self.line.to_rust.number(value), "class": self.name(kind), "state": self.enc(value.state)}
        if is_named_tuple(kind):
            return {**super().enc(value), "tuple": True} if can_find(kind) else self.keep(value)
        if dataclasses.is_dataclass(kind):
            return super().enc(value) if kind.__dataclass_params__.frozen and can_find(kind) else self.keep(value)
        if kind.__module__ in ("pathlib", "pathlib._local", "datetime") and hasattr(value, "__fspath__") | hasattr(value, "hour"):
            return super().enc(value)
        return self.keep(value)

    def keep(self, value):
        """An object that stays in Python. Rust also gets the plain value of an object that has one, for a function that
        only reads it."""
        parts = {"$py": self.line.to_rust.number(value), "class": self.name(type(value))}
        if type(value) in FUNCTIONS and inspect.iscoroutinefunction(value):
            parts["async"] = True
        if id(value) in self.inside or len(self.inside) > 3:
            return parts
        self.inside.add(id(value))
        kind = type(value)
        if dataclasses.is_dataclass(kind):
            fields = (field.name for field in dataclasses.fields(kind) if hasattr(value, field.name))
            parts["value"] = {"$": name_of(kind), "f": {name: self.enc(getattr(value, name)) for name in fields}}
        elif isinstance(value, str) and is_whole(value):
            parts["value"] = str.__str__(value)
        elif isinstance(value, int):
            parts["value"] = int(value)
        elif isinstance(value, dict):
            parts["value"] = self.enc(dict(value))
        elif isinstance(value, (list, tuple)):
            parts["value"] = [self.enc(item) for item in value]
        elif isinstance(value, (set, frozenset)):
            parts["value"] = {"$set": [self.enc(item) for item in value], "frozen": isinstance(value, frozenset)}
        self.inside.discard(id(value))
        return parts

    def enc_error(self, error):
        if id(error) in self.inside:  # the answer of a server can hold the error that holds this answer
            return {"$py": self.line.to_rust.number(error), "class": self.name(type(error))}
        self.inside.add(id(error))
        parts = super().enc_error(error)
        self.inside.discard(id(error))
        if type(error).__str__ is not BaseException.__str__:
            with contextlib.suppress(Exception):
                parts["text"] = str(error).encode(errors="replace").decode()
        return {**parts, "object": {"$py": self.line.to_rust.number(error)}}

    def dec(self, value):
        kind = type(value)
        if kind is Thing:
            return value.it
        if kind is list:
            return [self.dec(item) for item in value]
        if kind is not dict:
            return value
        if "$rs" in value:
            thing = self.line.from_rust.get(value)
            return node_of(thing, self.dec(value["state"])) if "state" in value else thing
        if "$name" in value:
            return named(value["$name"])
        if "$make" in value:
            return named(value["$make"])(*self.dec(value["args"]))
        if "$time" in value and "zone" in value:
            return datetime.datetime.fromisoformat(value["$time"]).replace(tzinfo=self.dec(value["zone"]), fold=value["fold"])
        if "$text" in value:  # an object of a class that comes from `str`
            made = str.__new__(named(value["class"]), value["$text"])
            for name, field in self.dec(value["f"]).items():
                setattr(made, name, field)
            return made
        if "$loop" in value:
            return self.line.loop
        if "$module" in value:
            return module_of(value["$module"])
        if "$" in value and type(value.get("object")) is Thing:
            return value["object"].it
        return super().dec(value)

    def dec_error(self, value):
        """The error object. Rust can raise the same one again, not only an equal one."""
        if type(value.get("object")) is Thing:
            error = value["object"].it
        else:
            error = super().dec_error({**value, "cause": None})
            if isinstance(error, (StopIteration, StopAsyncIteration)) and error.args:
                with contextlib.suppress(AttributeError):
                    error.value = error.args[0]
        if value.get("cause") and error.__cause__ is None:
            error.__cause__ = self.dec_error(value["cause"])
        return error


class NodeOfRust:
    """A node of `hermes_scope` that is in Rust. Its change has this one as its token, so nothing here removes it."""
    __slots__ = ("node",)

    def __init__(self, node):
        self.node = node

    def __call__(self):
        return self


def node_of(thing, state):
    """The node with this state for Python. Each program has its own chain of changes, see `scope.rs`."""
    import hermes_scope
    change = hermes_scope._Change({field.name: getattr(state, field.name) for field in dataclasses.fields(state)}, None)
    change.token = NodeOfRust(thing)
    return hermes_scope._Node(state, change, None)


def can_find(cls):
    """Whether the name of the class leads to it. A class in a function has no such name."""
    with contextlib.suppress(AttributeError, KeyError):
        return follow(vars(sys.modules[cls.__module__]), cls.__qualname__) is cls
    return False


def about(cls):
    """The classes that a class comes from, and the names of its methods. Those of `object` do not count."""
    methods = {}
    for base in cls.__mro__[:-1]:
        for name, value in vars(base).items():
            methods.setdefault(name, callable(value) or isinstance(value, (staticmethod, classmethod)))
    return {"bases": [name_of(base) for base in cls.__mro__[1:-1]],
            "methods": sorted(name for name, is_method in methods.items() if is_method)}


def same(raw, value, values):
    """Whether a value from Rust is still as it came. `raw` is its JSON."""
    kind = type(raw)
    if kind is Thing:
        return raw.it is value
    if kind is list:
        return type(value) is list and len(raw) == len(value) and all(map(same, raw, value, itertools.repeat(values)))
    if kind is not dict:
        return type(raw) is type(value) and raw == value
    if "$rs" in raw:
        return values.line.from_rust.number(value) == raw["$rs"]
    if "$map" in raw:
        return type(value) is dict and len(raw["$map"]) == len(value) and all(
            same(old, new, values) for (_, old), new in zip(raw["$map"], value.values()))
    if "$set" in raw:
        return len(raw["$set"]) == len(value)
    if next(iter(raw), "").startswith("$"):
        return True  # nobody can change it
    return type(value) is dict and raw.keys() == value.keys() and all(same(raw[key], value[key], values) for key in raw)


def change(old, new):
    """Gives a list, a dictionary or a set the content of another one. A part that both have stays the same object."""
    if isinstance(old, list):
        old[:] = [change(*pair) if is_same_kind(*pair) else pair[1] for pair in zip(old, new)] + new[len(old):]
    elif isinstance(old, dict):
        parts = {key: change(old[key], item) if key in old and is_same_kind(old[key], item) else item for key, item in new.items()}
        old.clear()
        old.update(parts)
    else:
        old.clear()
        old.update(new)
    return old


def is_same_kind(old, new):
    return type(old) is type(new) and type(old) in (list, dict, set)


# The threads and the contexts.


class Thread:
    """What a thread of Python knows about its place in the line."""

    def __init__(self, number):
        self.number, self.box, self.answers, self.inside = number, SimpleQueue(), {}, None  # `inside` a question of Rust
        self.loop = None  # the event loop that it runs, or that it had before

    def has_loop(self):
        return self.loop is not None and self.loop.is_running()

    def answer(self, line, number):
        """Waits for the answer to a question. Until then, it does what Rust asks from this thread."""
        while number not in self.answers:
            message = self.box.get()
            if message is None:
                self.box.put(None)
                raise SystemExit("ferrmes ended")
            if "re" in message:
                self.answers[message["re"]] = message
            else:
                line.do(message, self)
        return self.answers.pop(number)


class ContextOfRust:
    """A context of Rust, and the one of Python that belongs to it."""

    def __init__(self, line, number, own):
        self.number, self.own, self.synced, self.dead = number, own, {}, line.dead_contexts
        self.thread, self.tasks = None, 0  # `tasks` counts the ones that are in it now, all on `loop`
        self.loop = None
        self.last = None

    def __del__(self):
        self.dead.append(self.number)

    def is_current(self):
        """Whether the code that runs now is in the context itself, and not in a copy of it."""
        mark = object()
        PROBE.set(mark)
        return self.own is not None and self.own.get(PROBE) is mark


class Line:
    """This side of the line. `connection` is a socket. `variables` has the module and the name of each context variable
    that both sides have, and `marks` has the names of the objects that Hermes compares with `is`. A thread calls
    `clean` before it works for another thread of Rust."""

    def __init__(self, connection, variables, marks, clean):
        self.connection, self.lock = connection, threading.RLock()
        self.loop, self.on_loop = None, Thread(1)
        self.numbers, self.pending = itertools.count(1), {}
        self.own_threads, self.local = itertools.count(-1, -1), threading.local()
        self.workers, self.idle = {}, []  # the threads that belong to threads of Rust
        self.threads = {1: self.on_loop}
        self.tasks, self.cancelled = {}, set()
        self.from_rust, self.to_rust, self.told = FromRust(self), ToRust(), set()
        self.contexts, self.snapshots, self.next_snapshot = {}, {}, itertools.count(1)
        self.dead_contexts, self.dead_threads = collections.deque(), collections.deque()
        self.variables, self.found = variables, {}  # the found ones are the objects, when their module is loaded
        self.marks, self.names = marks, {}  # `_UNSET` is one of the marks
        self.environ = None  # as Rust knows it
        self.globals, self.globals_lock = {}, threading.Lock()  # what the next question has to set
        self.dropped, self.clean = SimpleQueue(), clean

    # Sending and receiving.

    def send(self, message):
        if gone := self.from_rust.dropped():
            message["drop"] = gone
        if self.dead_contexts:
            message["drop_cx"] = [self.dead_contexts.popleft() for _ in range(len(self.dead_contexts))]
        if self.dead_threads:
            message["ended"] = [self.dead_threads.popleft() for _ in range(len(self.dead_threads))]
        with self.lock:
            if self.environ is None:
                self.environ = os.environ._data.copy()
                message["environ"] = {name: value for name, value in os.environ.items() if is_whole(name + value)}
                message["root"] = os.path.dirname(sys.modules["hermes_bootstrap"].__file__)
            elif os.environ._data != self.environ:
                old, self.environ = self.environ, os.environ._data.copy()
                changed = [name for name in {**old, **self.environ} if old.get(name) != self.environ.get(name)]
                changed = {os.fsdecode(name): os.environ.get(os.fsdecode(name)) for name in changed}
                message["env"] = {name: value for name, value in changed.items() if is_whole(name + (value or ""))}
            self.connection.sendall((json.dumps(message) + "\n").encode())
            self.told.update(message.get("classes", ()))

    def receive_all(self):
        """Takes all messages until Rust ends. One thread does this, so it must never wait for Rust.

        Python collects garbage in the thread that makes the next object, and the end of an object of Hermes can then
        call Rust or wait for a lock. So garbage has to wait while this thread makes objects."""
        receive, is_on, off, on, parts = self.connection.recv, gc.isenabled, gc.disable, gc.enable, []
        with contextlib.suppress(ConnectionError):
            while data := receive(1 << 16):  # this line makes no object that the garbage collection counts
                was_on, dropped = is_on(), []
                off()
                try:
                    end, line_end, rest = data.rpartition(b"\n")
                    if line_end:
                        for line in b"".join([*parts, end]).split(b"\n"):
                            hook = self._thing if b'"$py"' in line else None
                            dropped += self.receive(json.loads(line, object_hook=hook))
                        parts.clear()
                    parts.append(rest)
                finally:
                    if was_on:
                        on()
                if dropped:
                    self.dropped.put(dropped)  # the end of an object can run code of Hermes, so another thread does it
        for thread in self.threads.copy().values():
            thread.box.put(None)

    def _thing(self, value):
        return Thing(self.to_rust.things[value["$py"]][0]) if "$py" in value else value

    def receive(self, message):
        """Gives a message to the thread that it is for. Returns the objects that Rust dropped."""
        if env := message.get("env"):  # nothing comes before the first message from here
            with self.lock:
                for name, value in env.items():
                    if value is None:
                        os.environ.pop(name, None)
                        self.environ.pop(os.fsencode(name), None)
                    else:
                        os.environ[name] = value
                        self.environ[os.fsencode(name)] = os.fsencode(value)
        self.globals.update(message.get("globals", ()))
        if classes := message.get("classes"):
            self.from_rust.learn(classes)
        if "re" in message:
            if put := self.pending.pop(message["re"], None):
                put(message)
        elif "id" in message:
            self.give(message)
        elif "cancel" in message:
            self.cancelled.add(message["cancel"])
            self.cancel(message["cancel"])
        elif "end" in message and (worker := self.workers.pop(message["end"], None)):
            self.threads.pop(message["end"], None)
            worker.box.put({"end": True})
        for number in message.get("leave", ()):
            if context := self.contexts.pop(number, None):
                context.own = None  # it holds this object, so the garbage collection would have to find both
        for number in message.get("drop_snap", ()):
            self.snapshots.pop(number, None)
        return self.to_rust.drop(message.get("drop", ()))

    def give(self, message):
        number = message["thread"]
        thread = self.threads.get(number)
        if thread is None:
            thread = self.idle.pop() if self.idle else self._new_worker()
            self.threads[number] = self.workers[number] = thread
        thread.box.put(message)
        self._on_loop(thread, self.step, thread)

    @staticmethod
    def _on_loop(thread, work, *args):
        """Lets the event loop of a thread do something. Before the start of the usual one, the messages wait for it."""
        if thread.loop is not None:
            with contextlib.suppress(RuntimeError):  # the loop is closed
                thread.loop.call_soon_threadsafe(work, *args)

    def begin(self, loop):
        """The event loop runs now."""
        self.loop = loop
        self.local.thread = self.on_loop
        self.on_loop.loop = loop
        for _ in range(self.on_loop.box.qsize()):
            loop.call_soon(self.step, self.on_loop)

    def step(self, thread):
        """One message for an event loop. Another call that waited there can have done it already."""
        if thread.box.empty():
            return
        message = thread.box.get()
        if message is None:
            thread.box.put(None)
        elif "re" in message:
            thread.answers[message["re"]] = message
        else:
            self.do(message, thread)

    def _new_worker(self):
        worker = Thread(None)
        threading.Thread(target=self._work, args=(worker,), name="ferrmes-worker", daemon=True).start()
        return worker

    def _work(self, worker):
        self.local.thread = worker
        while (message := worker.box.get()) is not None:
            if "end" in message:
                try:
                    self.clean()
                except Exception:
                    logging.getLogger(__name__).warning("a thread is not clean, so it ends", exc_info=True)
                    return
                self.idle.append(worker)
                continue
            worker.number = message["thread"]
            self.do(message, worker)
            message = None  # it can hold large values until the next one comes

    def let_go(self):
        """Lets the objects go that Rust dropped."""
        while (dropped := self.dropped.get()) is not None:
            dropped.clear()

    # The questions of Rust.

    def do(self, message, thread):
        """Does what Rust asks, in this thread. An `async` function goes on in a task."""
        outer, thread.inside = thread.inside, message["id"]
        try:
            self._do(message, thread)
        finally:
            thread.inside = outer

    def take_globals(self):
        """Sets the variables of modules. This can load a module, so the thread that reads the messages does not do it."""
        with self.globals_lock:
            while self.globals:
                place = next(iter(self.globals))
                module, _, name = place.partition(":")
                setattr(module_of(module), name, self.globals.pop(place))

    def _do(self, message, thread):
        if self.globals:
            self.take_globals()
        values = Values(self)
        context, place, is_own = self.enter(message, thread)

        def work():
            if context:
                self.take(context, message, values)
            try:
                answer = self.result(message, values, thread, context, place, is_own)
                if answer is None:
                    return
            except BaseException as error:  # also a `SystemExit`, because it ends only the function of Rust
                answer = {"error": values.enc_error(error)}
            self.answer(message, answer, values, context, is_own)

        if place is None:
            work()
            return
        before, context.thread = context.thread, get_ident()
        try:
            place.run(work)
        finally:
            context.thread = before

    def enter(self, message, thread):
        """The context of a question, the one of Python to run it in, and whether that is its own one. No context to run it
        in means the current one."""
        number = message.get("cx")
        if number is None:
            return None, None, False
        context = self.contexts.get(number)
        if context is None:
            base = self.snapshots.get(message.get("from"))
            own = contextvars.Context() if base is None else base.copy()
            context = self.contexts[number] = ContextOfRust(self, number, own)
            own.run(self._begin, context)
        if CONTEXT.get(None) is context and context.is_current():
            return context, None, True
        # Python refuses to be in a context two times.
        is_free = context.thread is None and (not context.tasks or context.loop is thread.loop)
        return context, context.own if is_free else context.own.copy(), is_free

    def _begin(self, context):
        CONTEXT.set(context)
        for variable in contextvars.copy_context():
            if variable in self.found.values():  # Rust sends all of them
                variable.set(default_of(variable))
        context.last = self._own_variables()

    def take(self, context, message, values):
        """Sets the context variables that Rust changed."""
        for name, value in message.get("vars", {}).items():
            variable = self.variable(name)
            if variable is not None:
                value = default_of(variable) if value == {"$unset": True} else values.dec(value)
                context.synced[name] = value
                if value is not NOTHING:
                    variable.set(value)

    def variable(self, name):
        if name not in self.found:
            path = self.variables.get(name)
            if path is None:
                return None
            self.found[name] = named(path)
        return self.found[name]

    def result(self, message, values, thread, context, place, is_own):
        """The answer. `None` means that a task gives it later."""
        if "wait" in message:
            return self.start(values.dec(message["wait"]), message, values, thread, context, place, is_own)
        on = values.dec(message["on"])
        value = functools.reduce(getattr, filter(None, message["do"].split(".")), on)
        if "args" not in message:
            return {"ok": self.shaped(value, message, values)}
        args = [values.dec(item) for item in message["args"]]
        more = {name: values.dec(item) for name, item in message["named"].items()}
        value = value(*args, **more)
        if message.get("as") != "later" and thread.has_loop() and inspect.isawaitable(value):
            return self.start(value, message, values, thread, context, place, is_own, args, more)
        return {"ok": self.shaped(value, message, values), **self.changed(message, args, more, values)}

    @classmethod
    def shaped(cls, value, message, values):
        """The result in the form that Rust wants."""
        if message.get("as") != "ref":
            return values.enc(value)
        if type(value) is tuple:
            return {"$tuple": [cls.shaped(item, message, values) for item in value]}
        return values.keep(value) if type(value) in (list, dict, set, *MAPPINGS) else values.enc(value)

    @staticmethod
    def changed(message, args, more, values):
        """The lists and the dictionaries among the arguments that the function changed."""
        pairs = [*zip(itertools.count(), message["args"], args), *((name, message["named"][name], more[name]) for name in more)]
        out = [[place, values.enc(value)] for place, raw, value in pairs
               if type(value) in (list, dict, set) and not same(raw, value, values)]
        return {"out": out} if out else {}

    def answer(self, message, answer, values, context, is_own):
        number = message["id"]
        if context:
            answer |= self.news(context, values, is_own)
        if values.classes:
            answer["classes"] = values.classes
        self.cancelled.discard(number)
        self.send({"re": number, **answer})

    def news(self, context, values, is_own):
        """The context variables that changed here. Rust has some of them, and a snapshot stands for the others."""
        news = {}
        if changed := self.changed_variables(context, values, is_own):
            news["vars"] = changed
        if is_own:
            old, context.last = context.last, self._own_variables()
            if len(old) == len(context.last) and all(context.last.get(name, NOTHING) is value for name, value in old.items()):
                return news
        number = news["snap"] = next(self.next_snapshot)
        self.snapshots[number] = contextvars.copy_context()
        return news

    def _own_variables(self):
        shared = {*self.found.values(), CONTEXT, PROBE}
        return {variable: value for variable, value in contextvars.copy_context().items() if variable not in shared}

    def changed_variables(self, context, values, is_own):
        """The variables that both sides have, and whose value Rust does not know yet."""
        changed = {}
        for name, path in self.variables.items():
            if name not in self.found:
                if path.partition(":")[0] not in sys.modules:
                    continue
                with contextlib.suppress(AttributeError, KeyError):  # the module is loading now
                    self.variable(name)
                    self.find_marks()
                if name not in self.found:
                    continue
            variable = self.found[name]
            old = context.synced.get(name, NOTHING) if context else NOTHING
            now = variable.get(NOTHING)
            if now is old or old is NOTHING and now is default_of(variable):
                continue
            changed[name] = {"$unset": True} if now is NOTHING else values.enc(now)
            if is_own:
                context.synced[name] = now
        return changed

    def find_marks(self):
        for name in self.marks:
            if name.partition(":")[0] in sys.modules:
                with contextlib.suppress(AttributeError, KeyError):
                    self.names[id(named(name))] = name

    # Tasks for the work of `async` functions.

    def start(self, work, message, values, thread, context, place, is_own, args=(), more=None):
        """Waits for the work in a task of the event loop, and sends the answer."""
        if not thread.has_loop():
            raise RuntimeError("only an event loop can wait for an async function")

        async def wait():
            try:
                answer = {"ok": self.shaped(await work, message, values)}
                if "args" in message:
                    answer |= self.changed(message, args, more, values)
            except asyncio.CancelledError:
                answer = {"cancelled": True}
            except BaseException as error:
                answer = {"error": values.enc_error(error)}
            if asyncio.current_task().cancelling():
                answer["told"] = True
            self.answer(message, answer, values, context, is_own)

        if place is None:
            place = context.own if context else contextvars.copy_context()
        if context:
            context.loop = context.loop if context.tasks else thread.loop
            context.tasks += 1
        number = message["id"]
        self.tasks[number] = task = asyncio.Task(wait(), loop=thread.loop, context=place)
        task.add_done_callback(functools.partial(self._ended, number, context), context=contextvars.Context())
        if number in self.cancelled:
            task.cancel()

    def _ended(self, number, context, _):
        self.tasks.pop(number, None)
        if context:
            context.tasks -= 1

    def cancel(self, number):
        if task := self.tasks.get(number):
            with contextlib.suppress(RuntimeError):  # the loop is closed
                task.get_loop().call_soon_threadsafe(task.cancel)

    # The questions of Python.

    def thread(self):
        thread = getattr(self.local, "thread", None)
        if thread is None:
            thread = self.local.thread = Thread(next(self.own_threads))
            self.threads[thread.number] = thread
            # The number goes away with the thread.
            self.local.end = End(self, thread.number)
        return thread

    def question(self, thread, parts, values):
        """The message for a question. Arguments become JSON here, before anybody can change them."""
        message = {"id": next(self.numbers), "thread": thread.number}
        for name, value in parts.items():
            if name == "named":
                message[name] = {key: values.enc(item) for key, item in value.items()}
            elif name == "args":
                message[name] = [values.enc(item) for item in value]
            elif name in ("do", "as"):
                message[name] = value
            else:
                message[name] = value if type(value) is dict else values.enc(value)
        if "args" in message:
            message.setdefault("named", {})
        context = CONTEXT.get(None)
        is_own = context is not None and context.is_current()
        if context:
            message["cx"] = context.number
        if is_own:
            message["own"] = True
        message |= self.news(context, values, is_own)
        if values.classes:
            message["classes"] = values.classes
        return message

    def ask(self, **parts):
        """Asks Rust, and waits for the answer in this thread."""
        thread, values = self.thread(), Values(self)
        message = self.question(thread, parts, values)
        if thread.inside:
            message["in"] = thread.inside
        number = message["id"]
        self.pending[number] = thread.box.put
        self.send(message)
        return self.end(thread.answer(self, number), parts)

    async def ask_async(self, **parts):
        """The same for an `async` function. Other code runs while it waits."""
        loop, number, box = asyncio.get_running_loop(), None, []
        future = loop.create_future()

        def put(message):
            box.append(message)
            if not future.done():
                future.set_result(None)

        thread = self.thread()
        thread.loop = loop
        message = self.question(thread, parts, Values(self))
        number, message["async"] = message["id"], True
        self.pending[number] = lambda answer: loop.call_soon_threadsafe(put, answer)
        self.send(message)
        is_cancelled = False
        while not box:
            try:
                await future
            except asyncio.CancelledError:
                # Rust can end its work first, for example with a last edit of a message.
                if not box:
                    self.send({"cancel": number})
                    future = loop.create_future()
                is_cancelled = True
        answer, = box
        if "cancelled" in answer:
            raise asyncio.CancelledError
        if is_cancelled and not answer.get("told"):
            # Rust was ready before the cancel. So it comes at the next place where this task waits, as in Python.
            asyncio.current_task().uncancel()
            asyncio.current_task().cancel()
        return self.end(answer, parts)

    def end(self, answer, parts):
        """Returns or raises what Rust answered."""
        values = Values(self)
        if context := CONTEXT.get(None):
            if context.is_current():
                self.take(context, answer, values)
        for place, value in answer.get("out", ()):
            old = parts["args"][place] if type(place) is int else parts["named"][place]
            change(old, values.dec(value))
        if "error" in answer:
            raise values.dec_error(answer["error"])
        return values.dec(answer["ok"])

    def call(self, name, args, more):
        """Calls a function of the gateway."""
        return self.ask(on={"$name": name}, do="", args=args, named=more)

    def call_async(self, name, args, more, **parts):
        return self.ask_async(on={"$name": name}, do="", args=args, named=more, **parts)

    def object(self, name):
        """An object of a module of the gateway."""
        return self.ask(on={"$name": name}, do="", **{"as": "ref"})

    def leave(self):
        """This process is a child from `fork`, and the line belongs to its parent."""
        def refuse(**_):
            raise RuntimeError("a child of the agent program cannot ask the gateway")

        self.ask = self.ask_async = refuse


class End:
    """Forgets the number of a thread of Python at its end."""

    def __init__(self, line, number):
        self.line, self.number = line, number

    def __del__(self):
        self.line.threads.pop(self.number, None)
        self.line.dead_threads.append(self.number)


@functools.lru_cache(maxsize=None)
def default_of(variable):
    """What the variable has when nobody set it."""
    try:
        return contextvars.Context().run(variable.get)
    except LookupError:
        return NOTHING
