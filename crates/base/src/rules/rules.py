"""Lets Rust answer the calls of functions of Hermes.

ferrmes replaces the gateway of Hermes function by function. `crates/base/src/rules/mod.rs` has the list of the functions
that Rust has. Each of them gets a new body here, and the new body only asks Rust. The host of the agent uses this
file, and the test kit uses it for the original tests of Hermes, so both check the same code.

One line of JSON for each message. `id` is the number of the call.

to Rust     {"id": 1, "name": "gateway.pairing:PairingStore.list_pending", "args": {...}, "needs": {...}}
            {"id": 1, "cancel": true}     nobody waits for the answer any more
to Python   {"id": 1, "ok": value, "set": {...}}   the answer. `set` has new values: "self.count" is a field, and
                                          "event" is the content of a dictionary or of a list.
            {"id": 1, "error": {"$": "builtins:OSError", "args": ["text"]}, "set": {...}}   the function raises it
                                          `log` is next to `set`: [["warning", "text"], ...] for the logger of the
                                          module, or for the one with its name
            {"id": 1, "python": true}     Rust does not have the function for these arguments, so Python runs it
            {"id": 1, "call": 7, "on": {"$ref": 5}, "do": "send", "args": [...], "named": {...}, "set": {...}}
                                          Rust calls a method of an object, or the object itself. `set` comes
                                          first, and `log`, as in an answer. Without `args` it reads a field.
                                          `"as": "ref"` leaves the result in Python, and Rust gets only its number.
                                          `"as": "later"` does so before the result of an `async` function is there.
                                          `"as": "scope"` enters the result as `with` does, and Rust gets the number
                                          of the object after the word `as` of Python. It ends when the call with
                                          `"leave": number` comes, with the `error` that ends it, or until the
                                          function ends.
            {"id": 1, "call": 7, "yield": value, "set": {...}}   the function is a generator and gives a value to its
                                          caller. The answer is what the caller sends or throws into it. Without it,
                                          the answer of the function is a list of all its values.
            {"id": 1, "stop": 7}          Rust does not wait for this call any more, so it is cancelled
            {"id": 1, "cancelled": true}  the end of a call that Python cancelled
to Rust     {"id": 1, "result": 7, "ok": value, "needs": {...}}   or   "error": {...} in place of "ok"
                                          `needs` has the things that changed since the last message, if Rust sent
                                          a `set`.

The values have the format of `wire.py`, but a text with half of a surrogate pair is plain JSON in the arguments, so Rust
cannot read them and Python does the work. An object that is no plain value is `{"$ref": number}`, and also such a text in
the answer to a call. Rust can write `{"$arg": "event.source"}` for a field of an argument,
`{"$name": "agent.i18n:t"}` for a name of a module, and
`{"$new": "aiohttp.web:Response", "args": [...], "named": {...}}` for the result of a call. `needs` has the other
things that the function reads, see `Rule` in `mod.rs`. Rust can write `{"$need": name}` for the object itself. The
names `$arg`, `$name`, `$need` and `$new` end with a secret of the process, see `Rules.trust`.
"""
import asyncio
import collections
import contextlib
import dis
import functools
import gc
import importlib.util
import inspect
import itertools
import json
import logging
import os
import re
import socket
import sys
import types
import warnings
# Some tests replace functions of the standard library. These names keep the real ones.
from os import environ, getpid, getpid as here
from queue import SimpleQueue
from threading import get_ident

from ferrmes_wire import Codec, module as module_of

HALF = re.compile("[\ud800-\udfff]")  # half of a surrogate pair
RULES = None  # the `Rules` of this process


class Values(Codec):
    """The values of one call."""
    arg, name_of, need, new = "$arg", "$name", "$need", "$new"

    def __init__(self, args, home):
        """`home` has the names that the function sees."""
        self.args, self.home, self.objects, self.found = args, home, {}, {}
        self.scopes = {}  # the open ones, by the number of the call that entered them
        self.entering = None
        self.errors = set()  # those that this call changes into JSON now
        self.is_answer = False
        super().__init__(self.keep, lambda value: self.objects[value["$ref"]])

    def keep(self, value):
        self.objects[id(value)] = value
        return {"$ref": id(value)}

    def enc_error(self, error):
        """Rust can raise the same error again, not only an equal one. Rust reads all other parts of an error at once,
        so a text with half of a surrogate pair has U+FFFD there."""
        if id(error) in self.errors:  # the answer of a server can hold the error that holds this answer
            return self.keep(error)
        self.errors.add(id(error))
        parts = super().enc_error(error)
        self.errors.remove(id(error))
        if type(error).__str__ is not BaseException.__str__:
            with contextlib.suppress(Exception):
                parts["text"] = str(error)
        parts = json.dumps(parts, ensure_ascii=False)
        return {**json.loads(HALF.sub("\ufffd", parts)), "object": self.keep(error)}

    def dec_error(self, value):
        if not value.get("object"):
            return super().dec_error(value)
        error = self.dec(value["object"])
        if value.get("cause") and error.__cause__ is None:  # Rust gave it one
            error.__cause__ = self.dec_error(value["cause"])
        return error

    def result(self, message, value):
        """What Rust gets for one of its calls."""
        if message.get("as") == "scope":
            self.scopes[message["call"]] = self.entering
        self.is_answer = True
        return self.keep(value) if message.get("as") and value is not None else self.enc(value)

    def _load(self):
        self._name(object)  # the name of a class has its module here, so there is nothing to look up

    def cls(self, name):
        module, _, path = name.partition(":")
        if module == plain_name(self.home) and path.partition(".")[0] in self.home:
            # A test can load a module again, and then its functions are there two times.
            return follow(self.home, path)
        if name in ("ferrmes_rules:RULES.inner", "ferrmes_rules:RULES.scope"):
            return functools.partial(getattr(RULES, name.rpartition(".")[2]), self.home)
        return super().cls(f"{same_copy(self.home, module)}:{path}" if path else name)

    def name(self, cls):
        return plain_name(vars(sys.modules[cls.__module__])) + ":" + cls.__qualname__ if is_copy(cls) else super().name(cls)

    def enc(self, value):
        if type(value) is str:
            return self.keep(value) if self.is_answer and not value.isascii() and not is_whole(value) else value
        return self.keep(value) if isinstance(value, only_objects()) else super().enc(value)

    def dec(self, value):
        if type(value) is dict:
            if self.arg in value:
                return follow(self.args, value[self.arg])
            if self.name_of in value:
                return self.cls(value[self.name_of])
            if self.need in value:
                return self.found[value[self.need]]
            if self.new in value:
                named = {key: self.dec(item) for key, item in value["named"].items()}
                return self.cls(value[self.new])(*map(self.dec, value["args"]), **named)
            if "$" in value and type(kept := value.get("object")) is dict:
                number = kept.get("$ref")
                # The class of an error can be inside a function, and then no name finds it.
                if type(number) is int and isinstance(self.objects.get(number), BaseException):
                    return self.dec_error(value)
        return super().dec(value)


APPS = "plugins.platforms."


def plain_name(content):
    """The name of a module, as Rust and the tests of Hermes know it. The gateway loads the files of a chat app with
    another name, such as `hermes_plugins.platforms__slack.adapter`, and two profiles can each have their own copy."""
    file = (content.get("__file__") or "").replace("\\", "/")
    _, is_app, path = file.rpartition("/" + APPS.replace(".", "/"))
    if not is_app:
        return content.get("__name__")
    return APPS + path.removesuffix(".py").removesuffix("/__init__").replace("/", ".")


def same_copy(content, module):
    """The name that another file of a chat app has in the copy of this module."""
    if not module.startswith(APPS) or content.get("__name__", "").startswith(APPS):
        return module
    app = ".".join(module.split(".")[:3])
    inside = plain_name(content).removeprefix(app)
    copy = content["__name__"].removesuffix(inside) + module.removeprefix(app)
    return copy if copy in sys.modules else module


def is_copy(cls):
    return cls.__module__.startswith("hermes_plugins.") and cls.__module__ in sys.modules


def is_whole(text):
    try:
        return bool(text.encode())
    except UnicodeEncodeError:
        return False


class Channel:
    """A connection for one call at a time. A thread of Rust does its work, see `channel.rs`, and the thread of Python
    that calls gets the answer itself."""

    def __init__(self, free, number):
        os.set_inheritable(number, False)
        self.free, self.socket, self.is_used = free, socket.socket(fileno=number), False
        self.lines = self.socket.makefile("rb")

    def begin(self, number):
        self.is_used = True

    def send(self, message):
        self.socket.sendall(json.dumps(message).encode() + b"\n")

    def get(self):
        if line := self.lines.readline():
            return json.loads(line)
        raise SystemExit("ferrmes ended")  # `receive` of `host.py` ends the process

    def __enter__(self):
        return self

    def __exit__(self, error, *_):
        if error is None or not self.is_used:  # else an answer can still come, so no other call can use the connection
            self.is_used = False
            self.free.append(self)


class Shared:
    """The connection for all other calls. One thread of Python gets all answers, and gives each one to its `put`."""

    def __init__(self, rules, put=None):
        self.send, self.calls, box = rules.send, rules.calls, SimpleQueue()
        self.put, self.get, self.number = put or box.put, box.get, None

    def begin(self, number):
        self.number = number
        self.calls[number] = self.put

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.calls.pop(self.number, None)


class Rules:
    def __init__(self, table, send, channels=()):
        """`table` has the functions of Rust, each with its `needs`, `in_step` and `kept`, see `Rule` in `mod.rs`. `send`
        takes a message for Rust. `channels` are the numbers of the connections for `Channel`."""
        self.table, self.send, self.free = table, send, []
        self.free += [Channel(self.free, number) for number in channels]
        self.calls, self.numbers = {}, itertools.count(1)
        self.python = {}  # the functions with their own code
        self.receiver = None  # the thread that is in `receive_all`
        self.copies = {}  # the same, for each copy of a module
        self.files = {}  # the module of each file that has functions of `inner_names`

    @staticmethod
    def trust(secret):
        """Rust ends each name of a value that makes Python do something with this text. It is new in each process, so
        nobody can write such a value into a JSON text that goes through Rust, such as a message of a chat app."""
        for part, tag in ("arg", "$arg"), ("name_of", "$name"), ("need", "$need"), ("new", "$new"):
            setattr(Values, part, tag + secret)

    # The functions get a new body.

    @functools.cached_property
    def of_modules(self):
        """The names in the table, for each module."""
        names = collections.defaultdict(list)
        for name in self.table:
            names[name.partition(":")[0]].append(name)
        return names

    def install(self, module, content):
        """Gives the functions of a module to Rust. Returns each function with its own code and the new one."""
        changed = []

        def change(function, name, cells=False):
            old, new = function.__code__, new_code(self, function, name, self.table[name]["in_step"], cells)
            self.python[name] = with_names(function, function.__globals__), function.__globals__
            self.copies[content.get("__name__"), name] = self.python[name]
            with warnings.catch_warnings(action="ignore", category=DeprecationWarning):  # for `async_steps_of_rust`
                function.__code__ = new
            changed.append((function, old, new))

        for name in self.of_modules.get(module, ()):
            path, setter, _ = name.partition(":")[2].partition(".setter")  # both functions of a property have one name
            if "<" in path:
                self.python[name] = None, content  # Rust makes it, see `inner`, or `functions_in` finds it
                self.files[content.get("__file__")] = module
                continue
            try:
                function = handler(content, path[2:]) if path.startswith("_.") else follow(content, path)
            except AttributeError, KeyError:  # Hermes deletes the function after it used it to make others
                self.python[name] = None, content
                continue
            if isinstance(function, property):
                function = function.fset if setter else function.fget
            function = function.func if isinstance(function, functools.cached_property) else function
            function = inspect.unwrap(getattr(function, "__func__", function))
            change(function, name)
        for function in functions_in(content):
            if (name := self.inner_name(function.__code__)) in self.table:
                change(function, name, cells=True)
        return changed

    def inner_name(self, code):
        """The name of a function that has no name of its own in its module. A decorator made it, or it is a `lambda`.
        `test-kit/snapshot.py` gives the same names."""
        module = self.files.get(code.co_filename)
        name = f"{module}:{code.co_qualname}"
        if code.co_name != "<lambda>":
            return name if "<locals>" in name else None
        name += f":{code.co_firstlineno}"
        if f"{name}:2" not in self.table:
            return name
        file = importlib.util.spec_from_file_location(module, code.co_filename)
        whole = file.loader.get_code(module)
        line = [other for other in lambdas(whole) if other.co_firstlineno == code.co_firstlineno]
        place = line.index(code) + 1
        return f"{name}:{place}" if place > 1 else name

    def install_all(self):
        for module in sorted(self.of_modules):
            self.install(module, vars(importlib.import_module(module)))

    def inner(self, caller, name, known, parameters):
        """A function of Rust that Rust gives to a function of Python. `caller` has the names that the function around
        it sees, `known` has the names that it takes from there, and `parameters` has the names of its own arguments.
        `*args` as the first of them means that it takes all arguments, as `args` and `kwargs`."""
        takes_all = parameters[:1] == ["*args"]

        def args(given, named):
            if takes_all:
                return {**known, "args": given, "kwargs": named}
            return {**known, **dict(zip(parameters, given)), **named}

        home = caller if plain_name(caller) == name.partition(":")[0] else self.python[name][1]

        async def wait(*given, **named):
            return await self.ask_in_step(name, args(given, named), home)

        function = wait if self.table[name]["in_step"] else lambda *given, **named: self.ask(name, args(given, named), home)
        # Hermes looks at the names of the arguments before it calls some functions.
        if not takes_all:
            kind = inspect.Parameter.POSITIONAL_OR_KEYWORD
            function.__signature__ = inspect.Signature([inspect.Parameter(name, kind) for name in parameters])
        function.__name__ = name.rpartition(".")[2]  # discord.py takes an event from the name of the function
        return function

    def scope(self, caller, name, known):
        """The same for a scope that Rust gives to a function of Python. Rust gets the call when Python enters it."""
        home = caller if plain_name(caller) == name.partition(":")[0] else self.python[name][1]
        return contextlib.contextmanager(self.steps)(name, known, home)

    def leave(self):
        """From now on, the functions run their own Python code."""
        self.ask = self.ask_in_step = self.ask_async = self.steps = self.async_steps = self.not_in_rust

    # The calls.

    def receive(self, message):
        """Takes a message from Rust. It can come from any thread."""
        if put := self.calls.get(message["id"]):
            put(message)

    def receive_all(self, connection):
        """Takes all messages of this connection until it ends. One thread does this for all calls, so it must never wait
        for a call. Python collects garbage in the thread that makes the next object, and a `weakref.finalize` of
        Hermes can then call Rust or wait for a lock. So garbage has to wait while this thread makes objects, and a
        function that still runs here, because this thread dropped the last use of an object, does not ask Rust."""
        receive, is_on, off, on, parts = connection.recv, gc.isenabled, gc.disable, gc.enable, []
        self.receiver = get_ident()
        while data := receive(1 << 16):  # this line makes no object that the garbage collection counts
            was_on = is_on()
            off()
            try:
                end, line_end, rest = data.rpartition(b"\n")
                if line_end:
                    for line in b"".join([*parts, end]).split(b"\n"):
                        self.receive(json.loads(line.decode()))
                    parts.clear()
                parts.append(rest)
            finally:
                if was_on:
                    on()
        self.receiver = None

    def way(self):
        """The way for a call that waits with its whole thread."""
        try:
            return self.free.pop()
        except IndexError:
            return Shared(self)

    def ask(self, name, args, home):
        """The call of a plain function. `home` has the names that it sees."""
        if get_ident() == self.receiver:
            return self.not_in_rust(name, args, home)
        values = Values(args, home)
        with self.way() as way:
            number = self._start(name, args, values, way)
            while "call" in (message := way.get()):
                try:
                    answer = {"ok": values.result(message, self._do(name, values, message, enter))}
                except BaseException as error:  # Rust ends the function with it, also when it is a `SystemExit`
                    answer = {"error": values.enc_error(error)}
                self._answer(way, number, name, values, message, answer)
            for scope in reversed([*values.scopes]):
                self._leave(values, {**message, "leave": scope})
        return self._end(name, args, values, message)

    async def ask_in_step(self, name, args, home):
        """The call of an `async` function that works in step with the event loop: other code runs only while Rust waits
        for something of Python that waits too."""
        values = Values(args, home)
        with self.way() as way:
            number = self._start(name, args, values, way)
            while "call" in (message := way.get()):
                try:
                    value = self._do(name, values, message, enter_async)
                    answer = {"ok": values.result(message, await value if waits(message, value) else value)}
                except BaseException as error:  # Rust ends the function with it, also when it is a cancel
                    if sys.is_finalizing():  # Python has ended, and nothing reads the answers of Rust any more
                        raise
                    answer = {"error": values.enc_error(error)}
                self._answer(way, number, name, values, message, answer)
            for scope in reversed([*values.scopes]):
                value = self._leave(values, {**message, "leave": scope})
                if inspect.isawaitable(value):
                    await value
        value = self._end(name, args, values, message)
        return await value if "python" in message else value

    def steps(self, name, args, home):
        """The call of a generator, also of one that `contextlib.contextmanager` makes a scope of."""
        if get_ident() == self.receiver:
            return (yield from self.not_in_rust(name, args, home))
        values = Values(args, home)
        with Shared(self) as way:  # it can wait for its caller for a long time, so it takes no connection for itself
            number, gave = self._start(name, args, values, way), False
            while "call" in (message := way.get()):
                try:
                    if "yield" in message:
                        self._change(name, values, message)
                        gave = True
                        value = yield values.dec(message["yield"])
                    else:
                        value = self._do(name, values, message, enter)
                    answer = {"ok": values.result(message, value)}
                except BaseException as error:  # Rust ends the function with it, also when the caller stops early
                    answer = {"error": values.enc_error(error)}
                self._answer(way, number, name, values, message, answer)
            for scope in reversed([*values.scopes]):
                self._leave(values, {**message, "leave": scope})
        if "python" in message:
            return (yield from self.not_in_rust(name, args, home))
        value = self._end(name, args, values, message)
        if gave or not isinstance(value, list):
            return value
        yield from value  # Rust can also answer with a list of all values

    async def async_steps(self, name, args, home):
        """The same for an `async` generator. It works in step with the event loop."""
        values = Values(args, home)
        with Shared(self) as way:
            number, gave = self._start(name, args, values, way), False
            while "call" in (message := way.get()):
                try:
                    if "yield" in message:
                        self._change(name, values, message)
                        gave = True
                        value = yield values.dec(message["yield"])
                    else:
                        value = self._do(name, values, message, enter_async)
                        value = await value if waits(message, value) else value
                    answer = {"ok": values.result(message, value)}
                except BaseException as error:
                    if sys.is_finalizing():
                        raise
                    answer = {"error": values.enc_error(error)}
                self._answer(way, number, name, values, message, answer)
            for scope in reversed([*values.scopes]):
                value = self._leave(values, {**message, "leave": scope})
                if inspect.isawaitable(value):
                    await value
        if "python" in message:
            async for value in self.not_in_rust(name, args, home):
                yield value
            return
        values = self._end(name, args, values, message)
        if not gave:
            for value in values or ():
                yield value

    async def ask_async(self, name, args, home):
        """The call of an `async` function. Rust can have more than one Python function at work at the same time."""
        box, loop, tasks, values = asyncio.Queue(), asyncio.get_running_loop(), {}, Values(args, home)
        message, is_late = {"error": {"$": "asyncio:CancelledError", "args": []}}, False
        way = Shared(self, lambda message: loop.call_soon_threadsafe(box.put_nowait, message))
        number = self._start(name, args, values, way)

        async def do(message):
            try:
                value = self._do(name, values, message, enter_async)
                answer = {"ok": values.result(message, await value if waits(message, value) else value)}
            except (Exception, SystemExit, asyncio.CancelledError) as error:  # Hermes also catches a `SystemExit`
                answer = {"error": values.enc_error(error)}
            self._answer(way, number, name, values, message, answer)

        async def last_message():
            while not {"call", "stop"}.isdisjoint(message := await box.get()):
                if "stop" in message:
                    if task := tasks.get(message["stop"]):
                        task.cancel()
                    continue
                if "leave" in message or message.get("as") == "scope":
                    await do(message)  # not in a task, because a scope can change the context of all later calls
                    continue
                tasks[message["call"]] = task = loop.create_task(do(message))
                task.add_done_callback(lambda _, call=message["call"]: tasks.pop(call))
            return message

        try:
            try:
                message = await last_message()
            except asyncio.CancelledError:
                # Rust can end its work first, for example with a last edit of a message.
                self.send({"id": number, "cancel": True})
                try:
                    message = await last_message()
                except asyncio.CancelledError:
                    self.send({"id": number, "cancel": True})  # the second one ends the work at once
                    raise
                if "cancelled" in message:
                    message["error"] = {"$": "asyncio:CancelledError", "args": []}  # for the open scopes
                    # As in Python, the end of a function comes after the end of the ones that it waited for.
                    for task in tasks.values():
                        if not task.cancelling():
                            task.cancel()
                    if tasks:
                        await asyncio.wait([*tasks.values()])
                    raise
                is_late = "told" not in message
        finally:
            del self.calls[number]
            for task in tasks.values():
                task.cancel()
            for scope in reversed([*values.scopes]):
                value = self._leave(values, {**message, "leave": scope})
                if inspect.isawaitable(value):
                    await value
        value = self._end(name, args, values, message)
        if is_late:
            # Rust was ready before the cancel. So it comes at the next place where this task waits, as in Python.
            asyncio.current_task().uncancel()
            asyncio.current_task().cancel()
        return await value if inspect.isawaitable(value) else value

    def _start(self, name, args, values, way):
        number = next(self.numbers)
        values.needs = self._needs(name, values)
        kept = self.table[name]["kept"]
        coded = {key: values.enc(value) if value is None or key not in kept else values.keep(value)
                 for key, value in args.items()}
        coded |= {"$HERMES_HOME": environ.get("HERMES_HOME"), "$PID": getpid(), "$HERE": here()}
        way.begin(number)
        way.send({"id": number, "name": name, "args": coded, "needs": values.needs})
        return number

    def _needs(self, name, values):
        needs = {}
        for need in self.table[name]["needs"]:
            try:
                values.found[need] = self._look_up(values, need)
                needs[need] = values.enc(values.found[need])
            except RecursionError:  # a value with too many levels goes as an object
                needs[need] = values.keep(values.found[need])
            except (AttributeError, KeyError, RuntimeError):
                pass  # an object of a test does not always have all fields, and a test not always an event loop
        return needs

    def _answer(self, way, number, name, values, message, answer):
        if "set" in message:
            old, values.needs = values.needs, self._needs(name, values)
            answer["needs"] = {need: value for need, value in values.needs.items() if need not in old or old[need] != value}
        way.send({"id": number, "result": message["call"], **answer})

    @staticmethod
    def _look_up(values, need):
        need, _, fields = need.partition("[")
        if fields:
            return [fields_of(item, fields[:-1].split(",")) for item in Rules._look_up(values, need) or ()]
        need, _, method = need.partition("().")
        if method:  # such as `asyncio:get_running_loop().time()`
            return getattr(Rules._look_up(values, f"{need}()"), method.removesuffix("()"))()
        module, colon, path = need.removesuffix("()").rpartition(":")
        if module.startswith(APPS) and module not in sys.modules and values.home.get("__name__", "").startswith("gateway."):
            raise AttributeError(need)  # the gateway does not load a chat app that nobody uses
        if module == "$env":
            return os.environ[path]
        if not colon:
            value = follow(values.args, path[1:] if path.startswith(".") else f"self.{path}")
        else:
            value = follow(vars(module_of(same_copy(values.home, module))) if module else values.home, path)
        return value() if need.endswith("()") else value

    def _do(self, name, values, message, enter):
        self._change(name, values, message)
        if "leave" in message:
            return self._leave(values, message)
        on = values.dec(message["on"])
        value = functools.reduce(part_of, filter(None, message["do"].split(".")), on)
        if "args" in message:
            value = value(*map(values.dec, message["args"]), **{key: values.dec(v) for key, v in message["named"].items()})
        if message.get("as") == "scope":
            values.entering, value = enter(value)
        return value

    @staticmethod
    def _leave(values, message):
        leave = values.scopes.pop(message["leave"])
        error = values.dec_error(message["error"]) if message.get("error") else None
        return leave(type(error) if error else None, error, None)

    def _end(self, name, args, values, message):
        try:
            if "python" in message:
                return self.not_in_rust(name, args, values.home)
            self._change(name, values, message)
            if "error" in message:
                raise values.dec_error(message["error"])
            return values.dec(message["ok"])
        finally:
            # An error leads to the frame of this call, and that one leads to `values`. So it must not hold anything large.
            values.objects.clear()
            values.args = values.found = {}

    def _change(self, name, values, message):
        for what, value in message.get("set", {}).items():
            owner, *fields = what.split(".")
            owner, value = values.args[owner], values.dec(value)
            if fields:
                object.__setattr__(functools.reduce(getattr, fields[:-1], owner), fields[-1], value)
            elif isinstance(owner, list):
                owner[:] = value
            else:
                owner.clear()
                owner.update(value)
        for level, text in message.get("log", ()):
            names = values.home
            logger = names.get("logger") or names.get("_log") or logging.getLogger(names["__name__"])
            getattr(logger, level)("%s", text)

    def not_in_rust(self, name, args, home):
        """Runs the function with its own Python code."""
        function, _ = self.copies.get((home.get("__name__"), name)) or self.python[name]
        bound = inspect.BoundArguments(inspect.signature(function), args)
        return with_names(function, home, args)(*bound.args, **bound.kwargs)


class Callback:
    """A function that Rust gives to the agent. It puts its arguments into a queue of the event loop, from any thread.
    Rust reads `(name, arguments, arguments with a name)` there. Make it on the event loop."""

    def __init__(self, queue, name):
        self.queue, self.name, self.loop = queue, name, asyncio.get_running_loop()

    def __call__(self, *args, **named):
        self.loop.call_soon_threadsafe(self.queue.put_nowait, (self.name, args, named))


def only_objects():
    """The classes that look like plain values, but their objects have methods or a state that changes."""
    # `aiohttp` counts these two as a dictionary. Not from `aiohttp.web`, where a test can put another class.
    request, response = map(sys.modules.get, ("aiohttp.web_request", "aiohttp.web_response"))
    chats = sys.modules.get("gateway.session_authority")
    http = (request.BaseRequest, response.StreamResponse) if request and response else ()
    return http + ((chats.LiveSession,) if hasattr(chats, "LiveSession") else ())


def enter(scope):
    """Enters a scope as `with` does. Returns the function for its end and the value of its start."""
    return scope.__exit__, scope.__enter__()


def enter_async(scope):
    """The same in an `async` function, for `with` and for `async with`. Some scopes, such as `nullcontext`, have both."""
    return (scope.__aexit__, scope.__aenter__()) if hasattr(scope, "__aenter__") else enter(scope)


def waits(message, value):
    """Whether Rust wants the result of an `async` function, and not the function that works. A task in a field stays a
    task."""
    is_field = not {"args", "leave"} & message.keys() and message.get("as") != "scope"
    return not is_field and message.get("as") != "later" and inspect.isawaitable(value)


def follow(content, path):
    """The object at the end of `path`. The first name is a key of `content`, and the others are fields."""
    first, *rest = path.split(".")
    return functools.reduce(getattr, rest, content[first])


def part_of(thing, name):
    """`thing.name`. A class has `__setattr__` only for its objects, so its own fields need `setattr`."""
    if name == "__setattr__" and isinstance(thing, type):
        return functools.partial(setattr, thing)
    return getattr(thing, name)


def fields_of(thing, names):
    """The value of each field that the object has. A name can have dots."""
    fields = {}
    for name in names:
        with contextlib.suppress(AttributeError):
            fields[name] = functools.reduce(getattr, name.split("."), thing)
    return fields


def handler(content, method):
    """The function that answers a method of the terminal server. Most of these functions have the name `_`, so a rule
    has the name of the method too: `tui_gateway.methods_tools:_.skills.manage`."""
    def inner(function):
        if function.__name__ in ("_", "body"):
            return function
        # A decorator of the module made a function around it.
        parts = [cell.cell_contents for cell in function.__closure__ or ()]
        return next(filter(None, (inner(part) for part in parts if isinstance(part, types.FunctionType))), None)

    return inner(dict(content["_registry"]._pending)[method])


def lambdas(code):
    """The code of each `lambda` in the code of a module, from the first one to the last one."""
    for part in code.co_consts:
        if isinstance(part, types.CodeType):
            if part.co_name == "<lambda>":
                yield part
            yield from lambdas(part)


def functions_in(content):
    """Each function that these values lead to, also through a list and through a function that a decorator made."""
    seen, rest = set(), [*content.values(), getattr(content.get("_registry"), "_pending", ())]
    while rest:
        thing = rest.pop()
        if id(thing) in seen:
            continue
        seen.add(id(thing))
        if isinstance(thing, types.FunctionType):
            yield thing
            rest += thing.__defaults__ or ()
            for cell in thing.__closure__ or ():
                with contextlib.suppress(ValueError):  # it has no value yet
                    rest.append(cell.cell_contents)
        elif isinstance(thing, type) and thing.__module__ == content.get("__name__"):
            rest += vars(thing).values()
        elif isinstance(thing, dict):
            rest += thing.values()
        elif isinstance(thing, (list, tuple)):
            rest += thing


def with_names(function, names, cells={}):
    """A copy of the function that sees these names. The older terminal server has such copies of the functions of other
    modules, so that they see its own names. A test can also load a module two times. `cells` can have other values for
    the variables of the function around it."""
    old = zip(function.__code__.co_freevars, function.__closure__ or ())
    closure = tuple(types.CellType(cells[name]) if name in cells else cell for name, cell in old)
    copy = types.FunctionType(function.__code__, names, function.__name__, function.__defaults__, closure)
    copy.__kwdefaults__ = function.__kwdefaults__
    return copy


def bodies():
    """The five new bodies. Each one can see the variables of a function around it, such as `cell` here."""
    cell = None

    def ask_rust():
        nonlocal cell
        return "ferrmes".ask("name", locals(), globals())

    async def ask_rust_async():
        nonlocal cell
        return await "ferrmes".ask_async("name", locals(), globals())

    async def ask_rust_in_step():
        nonlocal cell
        return await "ferrmes".ask_in_step("name", locals(), globals())

    def steps_of_rust():
        nonlocal cell
        return (yield from "ferrmes".steps("name", locals(), globals()))

    def async_steps_of_rust():  # not an `async` generator itself, because Python has no `yield from` for these
        nonlocal cell
        return "ferrmes".async_steps("name", locals(), globals())

    return ask_rust, ask_rust_async, ask_rust_in_step, steps_of_rust, async_steps_of_rust


ask_rust, ask_rust_async, ask_rust_in_step, steps_of_rust, async_steps_of_rust = bodies()
TAKE_CELLS = dis.opmap["COPY_FREE_VARS"]  # the first step of each body


def new_code(rules, function, name, in_step, cells):
    """The code of a function with the same parameters that only asks Rust. It is one of the five functions above, and
    a compiler for each of the thousands of functions would make the start of the gateway longer. With `cells`, Rust
    gets the variables of the function around it too."""
    old = function.__code__
    ask = ask_rust
    if inspect.iscoroutinefunction(function):
        ask = ask_rust_in_step if in_step else ask_rust_async
    elif inspect.isgeneratorfunction(function):
        ask = steps_of_rust
    elif inspect.isasyncgenfunction(function):
        ask = async_steps_of_rust
    code, parts = ask.__code__, {"ferrmes": rules, "name": name}
    of_parameters = old.co_flags & (inspect.CO_VARARGS | inspect.CO_VARKEYWORDS)
    names = old.co_varnames[:old.co_argcount + old.co_kwonlyargcount + of_parameters.bit_count()]
    first = [TAKE_CELLS, len(old.co_freevars)] if cells and old.co_freevars else [dis.opmap["NOP"], 0]
    return code.replace(
        co_code=bytes(first) + code.co_code[2:], co_filename="<ferrmes>", co_name=old.co_name, co_qualname=old.co_qualname,
        co_flags=code.co_flags | of_parameters, co_argcount=old.co_argcount,
        co_posonlyargcount=old.co_posonlyargcount, co_kwonlyargcount=old.co_kwonlyargcount,
        co_varnames=names, co_nlocals=len(names), co_consts=tuple(parts.get(part, part) for part in code.co_consts),
        # Python wants the same free variables, for example for a method that uses `super()`.
        co_freevars=old.co_freevars)
