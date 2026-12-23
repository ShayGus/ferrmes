"""Lets Rust answer the calls of functions of Hermes.

ferrmes replaces the gateway of Hermes function by function. `src/gateway/rules/mod.rs` has the list of the functions
that Rust has. Each of them gets a new body here, and the new body only asks Rust. The host of the agent uses this
file, and the test kit uses it for the original tests of Hermes, so both check the same code.

One line of JSON for each message. `id` is the number of the call.

to Rust     {"id": 1, "name": "gateway.pairing:PairingStore.list_pending", "args": {...}, "needs": {...}}
            {"id": 1, "cancel": true}     nobody waits for the answer any more
to Python   {"id": 1, "ok": value, "set": {...}}   the answer. `set` has new values: "self.count" is a field, and
                                          "event" is the content of a dictionary or of a list.
            {"id": 1, "error": {"$": "builtins:OSError", "args": ["text"]}, "set": {...}}   the function raises it
            {"id": 1, "python": true}     Rust does not have the function for these arguments, so Python runs it
            {"id": 1, "call": 7, "on": {"$ref": 5}, "do": "send", "args": [...], "named": {...}}
                                          Rust calls a method of an object, or the object itself. Without `args` it
                                          reads a field. With `"keep": true` the answer is `{"$ref": number}`, so that
                                          Rust can change the object, or call its methods.
to Rust     {"id": 1, "result": 7, "ok": value}   or   {"id": 1, "result": 7, "error": {...}}

The values have the format of `wire.py`, but a text with half of a surrogate pair stays plain JSON. An object that is
no plain value is `{"$ref": number}`. Rust can write `{"$arg": "event.source"}` for a field of an argument, and
`{"$class": "agent.i18n:t"}` for a name of a module. `needs` has the other things that the function reads, see `Rule`
in `mod.rs`.
"""
import asyncio
import functools
import importlib
import inspect
import itertools
import os
import types
# Some tests replace functions of the standard library. These names keep the real ones.
from os import getpid
from queue import SimpleQueue

from ferrmes_wire import Codec

RULES = None  # the `Rules` of this process


class Values(Codec):
    """The values of one call."""

    def __init__(self, args):
        self.args, self.objects = args, {}
        super().__init__(self._keep, lambda value: self.objects[value["$ref"]])

    def _keep(self, value):
        self.objects[id(value)] = value
        return {"$ref": id(value)}

    def answer(self, message, value):
        """What Rust gets for one of its calls."""
        return self._keep(value) if message.get("keep") and value is not None else self.enc(value)

    def _load(self):
        self._name(object)  # the name of a class has its module here, so there is nothing to look up

    def enc(self, value):
        return value if type(value) is str else super().enc(value)

    def dec(self, value):
        return follow(self.args, value["$arg"]) if type(value) is dict and "$arg" in value else super().dec(value)


class Rules:
    def __init__(self, table, send):
        """`table` has the functions of Rust, with what each one needs. `send` takes a message for Rust."""
        self.table, self.send = table, send
        self.calls, self.numbers = {}, itertools.count(1)
        self.python = {}  # the functions with their own code

    # The functions get a new body.

    def install(self, module, content):
        """Gives the functions of a module to Rust. Returns each function with its own code and the new one."""
        changed = []
        for name in self.table:
            home, _, path = name.partition(":")
            if home != module:
                continue
            function = follow(content, path)
            function = function.fget if isinstance(function, property) else function
            function = inspect.unwrap(getattr(function, "__func__", function))
            old, new = function.__code__, new_code(function, name)
            copy = types.FunctionType(old, function.__globals__, function.__name__, function.__defaults__, function.__closure__)
            copy.__kwdefaults__ = function.__kwdefaults__
            self.python[name] = copy, inspect.signature(function), function.__globals__
            function.__code__ = new
            changed.append((function, old, new))
        return changed

    def install_all(self):
        for module in sorted({name.partition(":")[0] for name in self.table}):
            self.install(module, vars(importlib.import_module(module)))

    # The calls.

    def receive(self, message):
        """Takes a message from Rust. It can come from any thread."""
        if put := self.calls.get(message["id"]):
            put(message)

    def ask(self, name, args):
        """The call of a plain function."""
        box, values = SimpleQueue(), Values(args)
        number = self._start(name, args, values, box.put)
        try:
            while "call" in (message := box.get()):
                try:
                    answer = {"ok": values.answer(message, self._do(values, message))}
                except Exception as error:
                    answer = {"error": values.enc_error(error)}
                self.send({"id": number, "result": message["call"], **answer})
        finally:
            del self.calls[number]
        return self._end(name, args, values, message)

    async def ask_async(self, name, args):
        """The call of an `async` function. Rust can have more than one Python function at work at the same time."""
        box, loop, tasks, values = asyncio.Queue(), asyncio.get_running_loop(), set(), Values(args)
        number = self._start(name, args, values, lambda message: loop.call_soon_threadsafe(box.put_nowait, message))

        async def do(message):
            try:
                value = self._do(values, message)
                answer = {"ok": values.answer(message, await value if inspect.isawaitable(value) else value)}
            except Exception as error:
                answer = {"error": values.enc_error(error)}
            self.send({"id": number, "result": message["call"], **answer})

        try:
            while "call" in (message := await box.get()):
                task = loop.create_task(do(message))
                tasks.add(task)
                task.add_done_callback(tasks.discard)
        except asyncio.CancelledError:
            self.send({"id": number, "cancel": True})
            raise
        finally:
            del self.calls[number]
            for task in tasks:
                task.cancel()
        value = self._end(name, args, values, message)
        return await value if inspect.isawaitable(value) else value

    def _start(self, name, args, values, put):
        number, needs = next(self.numbers), {}
        for need in self.table[name]:
            try:
                needs[need] = values.enc(self._look_up(name, args, need))
            except (AttributeError, KeyError):
                pass  # an object of a test does not always have all fields
        coded = {key: values.enc(value) for key, value in args.items()}
        coded |= {"$HERMES_HOME": os.environ.get("HERMES_HOME"), "$PID": getpid()}
        self.calls[number] = put
        self.send({"id": number, "name": name, "args": coded, "needs": needs})
        return number

    def _look_up(self, name, args, need):
        module, colon, path = need.removesuffix("()").rpartition(":")
        if not colon:
            value = follow(args, f"self.{path}")
        else:
            value = follow(vars(importlib.import_module(module)) if module else self.python[name][2], path)
        return value() if need.endswith("()") else value

    @staticmethod
    def _do(values, message):
        value = functools.reduce(getattr, filter(None, message["do"].split(".")), values.dec(message["on"]))
        if "args" not in message:
            return value
        return value(*map(values.dec, message["args"]), **{key: values.dec(v) for key, v in message["named"].items()})

    def _end(self, name, args, values, message):
        if "python" in message:
            return self.not_in_rust(name, args)
        for what, value in message["set"].items():
            owner, *fields = what.split(".")
            owner, value = args[owner], values.dec(value)
            if fields:
                object.__setattr__(functools.reduce(getattr, fields[:-1], owner), fields[-1], value)
            elif isinstance(owner, list):
                owner[:] = value
            else:
                owner.clear()
                owner.update(value)
        if "error" in message:
            raise values.dec_error(message["error"])
        return values.dec(message["ok"])

    def not_in_rust(self, name, args):
        """Runs the function with its own Python code."""
        function, signature, _ = self.python[name]
        bound = inspect.BoundArguments(signature, args)
        return function(*bound.args, **bound.kwargs)


def follow(content, path):
    """The object at the end of `path`. The first name is a key of `content`, and the others are fields."""
    first, *rest = path.split(".")
    return functools.reduce(getattr, rest, content[first])


def new_code(function, name):
    """The code of a function with the same parameters that only asks Rust."""
    signature = inspect.signature(function)
    # The defaults stay with the function. The code needs only the names.
    plain = [p.replace(default=p.empty, annotation=p.empty) for p in signature.parameters.values()]
    wait, ask = ("async ", "await ferrmes_rules.RULES.ask_async") if inspect.iscoroutinefunction(function) \
        else ("", "ferrmes_rules.RULES.ask")
    source = f"""
{wait}def body{signature.replace(parameters=plain, return_annotation=signature.empty)}:
    ferrmes_args = locals()
    import ferrmes_rules
    return {ask}({name!r}, ferrmes_args)
"""
    names = {}
    exec(compile(source, "<ferrmes>", "exec"), names)
    # Python wants the same free variables, for example for a method that uses `super()`.
    return names["body"].__code__.replace(co_freevars=function.__code__.co_freevars)
