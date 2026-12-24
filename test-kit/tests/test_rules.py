"""The Python side of the functions that Rust has, with a small Rust side in this file. It needs no Hermes."""
import asyncio
import fractions
import gc
import importlib.util
import re
import socket
import sys
import types
import unittest
from pathlib import Path

SOURCE = Path(__file__).resolve().parents[2] / "crates/base/src/rules"


def load(name):
    spec = importlib.util.spec_from_file_location(f"ferrmes_{name}", SOURCE / f"{name}.py")
    module = sys.modules[spec.name] = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


load("wire")
rules = load("rules")

HERMES = '''
import asyncio
import contextlib
import logging

logger = logging.getLogger("hermes_part")

class Counter:
    number = 2

    def count(self): ...
    async def last(self): ...
    async def dotted(self, event): ...
    async def steps(self): ...

    def give(self):
        yield

    @contextlib.contextmanager
    def lent(self):
        yield

    async def give_later(self):
        yield

    def show(self):
        self.number += 1
        return f"seen {self.number}"

    async def work(self):
        try:
            await asyncio.sleep(60)
        finally:
            self.stopped = True

    async def tidy(self):
        try:
            await asyncio.sleep(60)
        finally:
            await asyncio.sleep(0.01)
            self.tidied = True

    async def fail(self):
        raise asyncio.CancelledError

    async def leave(self):
        raise SystemExit(75)

    def scope(self):
        return Scope(self)


def twice(times):
    def around(function):
        def both(*args):
            return [function(*args)] * times
        return both
    return around


@twice(2)
def read(text):
    return text


table = {"read": (read, lambda text: f"{text}!")}


class Scope:
    def __init__(self, counter):
        self.counter = counter

    async def __aenter__(self):
        self.counter.number = "in"

    async def __aexit__(self, kind, error, trace):
        self.counter.number = str(error)
'''


class RulesTest(unittest.TestCase):
    def setUp(self):
        self.hermes = types.ModuleType("hermes_part")
        exec(HERMES, vars(self.hermes))
        self.sent = []
        needs = {"count": ["number"], "last": [], "dotted": [".event.internal", ".event.missing"], "steps": [],
                 "give": [], "lent": [], "give_later": []}
        table = {f"hermes_part:Counter.{name}": {"needs": needs[name], "in_step": name == "steps", "alone": False, "kept": []} for name in needs}
        rules.RULES = self.rules = rules.Rules(table, self.take)
        self.rules.install("hermes_part", vars(self.hermes))
        self.counter = self.hermes.Counter()

    def take(self, message):
        self.sent.append(message)
        for answer in self.rust(message):
            self.rules.receive({"id": message["id"], **answer})

    @staticmethod
    def call(do, number=1, **more):
        return {"call": number, "on": {"$arg": "self"}, "do": do, "args": [], "named": {}, **more}

    def test_the_fields_of_an_object_stay_in_step(self):
        def rust(message):
            if "name" in message:
                yield self.call("show", set={"self.number": 10})
            else:
                yield {"ok": None, "set": {"self.number": 20}}

        self.rust = rust
        self.counter.count()
        self.assertEqual(self.sent[0]["needs"], {"number": 2})
        self.assertEqual(self.sent[1], {"id": 1, "result": 1, "ok": "seen 11", "needs": {"number": 11}})
        self.assertEqual(self.counter.number, 20)

    def test_the_thread_that_brings_the_answers_does_not_wait_for_one(self):
        ours, connection = socket.socketpair()
        ours.sendall(b'{"id": 1}\n')
        ours.close()
        self.rust, self.rules.receive = lambda message: [], lambda message: self.counter.count()
        with connection:
            self.rules.receive_all(connection)
        self.assertEqual(self.sent, [])

    def test_a_need_can_be_a_field_of_a_parameter(self):
        self.rust = lambda message: [{"ok": None, "set": {}}]
        asyncio.run(self.counter.dotted(types.SimpleNamespace(internal=True)))
        self.assertEqual(self.sent[0]["needs"], {".event.internal": True})

    def test_the_log_of_hermes_gets_the_lines_of_rust(self):
        def rust(message):
            if "name" in message:
                yield self.call("show", log=[["info", "100% first"]])
            else:
                yield {"ok": None, "set": {}, "log": [["warning", "last"]]}

        self.rust = rust
        with self.assertLogs("hermes_part") as log:
            self.counter.count()
        self.assertEqual(log.output, ["INFO:hermes_part:100% first", "WARNING:hermes_part:last"])

    def test_rust_reads_a_field_and_uses_a_need(self):
        def rust(message):
            if "name" in message:
                yield {"call": 1, "on": {"$arg": "self"}, "do": "number.real"}
            elif message["result"] == 1:
                self.assertEqual(message["ok"], 2)
                yield {"call": 2, "on": {"$need": "number"}, "do": "__add__", "args": [3], "named": {}}
            else:
                yield {"ok": message["ok"], "set": {}}

        self.rust = rust
        self.assertEqual(self.counter.count(), 5)

    def test_an_answer_can_be_the_result_of_a_call(self):
        half = {"$new": "fractions:Fraction", "args": [1, {"$new": "builtins:int", "args": ["2"], "named": {}}], "named": {}}
        self.rust = lambda message: [{"ok": half, "set": {}}]
        self.assertEqual(self.counter.count(), fractions.Fraction(1, 2))

    def test_an_error_whose_class_has_no_name_stays_the_same_error(self):
        class Flood(Exception):
            wait = 30

        self.counter.number = Flood("slow down")

        def rust(message):
            if "name" in message:
                yield {"call": 1, "on": {"$name": "builtins:getattr"}, "do": "__call__",
                       "args": [message["needs"]["number"], "wait", None], "named": {}}
            else:
                yield {"ok": message["ok"], "set": {}}

        self.rust = rust
        self.assertEqual(self.counter.count(), 30)

    def test_a_text_from_outside_cannot_make_python_do_something(self):
        """JSON from a chat app can look like a value of the wire."""
        self.rules.trust(" secret")
        self.addCleanup(self.rules.trust, "")
        seen = []
        self.hermes.run = seen.append
        call = {"args": ["x"], "named": {}}
        for value in (
            {"$new": "hermes_part:run", **call}, {"$need": "number"}, {"$arg": "self"}, {"$name": "hermes_part:run"},
            {"$class": "hermes_part:run"}, {"$enum": "hermes_part:run", "v": "x"}, {"$": "hermes_part:run", "f": {"x": 1}},
            {"$": "hermes_part:run", "args": ["x"]}, {"$enum": "no_such_module:run", "v": "x"}, {"$ref": "#/part"},
        ):
            self.rust = lambda message, value=value: [{"ok": value, "set": {}}]
            self.assertEqual(self.counter.count(), value)
        self.assertEqual(seen, [])
        self.rust = lambda message: [{"ok": {"$new secret": "hermes_part:run", **call}, "set": {}}]
        self.counter.count()
        self.assertEqual(seen, ["x"])

    def test_rust_writes_the_secret_names_only_with_the_secret(self):
        """Python takes a value with the plain name for a text from outside, so a function that writes one is wrong."""
        source = SOURCE.parent
        self.assertEqual([str(path) for path in source.rglob("*.rs") if re.search(r'"\$(new|need|arg|name)"', path.read_text())], [])

    def cancel(self, rust):
        async def run():
            task = asyncio.create_task(self.counter.last())
            await asyncio.sleep(0.01)
            task.cancel()
            return await task

        self.rust = rust
        return asyncio.run(run())

    def test_a_cancel_waits_for_the_end_in_rust(self):
        def rust(message):
            if "name" in message:
                yield self.call("work")
            elif "cancel" in message:
                yield {"stop": 1}
                yield self.call("show", 2)
            elif message["result"] == 2:
                yield {"ok": message["ok"], "set": {}, "told": True}

        self.assertEqual(self.cancel(rust), "seen 3")
        self.assertTrue(self.counter.stopped)

    def test_a_cancel_waits_for_the_end_of_a_function_of_python(self):
        def rust(message):
            if "name" in message:
                yield self.call("tidy")
            elif "cancel" in message:
                yield {"stop": 1}
                yield {"cancelled": True}

        with self.assertRaises(asyncio.CancelledError):
            self.cancel(rust)
        self.assertTrue(self.counter.tidied)

    def test_a_cancel_that_comes_too_late_stops_the_next_wait(self):
        async def run():
            async def work():
                done.append(await self.counter.last())
                await asyncio.sleep(60)

            task = asyncio.create_task(work())
            await asyncio.sleep(0.01)
            task.cancel()
            await task

        done = []
        # Rust had its answer on the way when the cancel came.
        self.rust = lambda message: [{"ok": "ready", "set": {}}] if "cancel" in message else []
        with self.assertRaises(asyncio.CancelledError):
            asyncio.run(run())
        self.assertEqual(done, ["ready"])

    def test_a_cancel_goes_on_to_the_caller(self):
        def rust(message):
            if "cancel" in message:
                yield {"cancelled": True}

        with self.assertRaises(asyncio.CancelledError):
            self.cancel(rust)

    def test_rust_hears_that_a_function_of_python_was_cancelled(self):
        def rust(message):
            if "name" in message:
                yield self.call("fail")
            else:
                yield {"ok": message["error"]["$"], "set": {}}

        self.rust = rust
        self.assertIn("CancelledError", asyncio.run(self.counter.last()))

    def test_a_function_in_step_lets_nothing_else_run_between_its_calls(self):
        def rust(message):
            if "name" in message:
                yield self.call("show")
            elif message["result"] == 1:
                self.assertFalse(other_ran)
                yield self.call("work", 2)
            else:
                self.assertTrue(other_ran)
                yield {"error": message["error"], "set": {}}

        other_ran = []

        async def run():
            task = asyncio.create_task(self.counter.steps())
            asyncio.get_running_loop().call_soon(asyncio.get_running_loop().call_soon, other_ran.append, 1)
            await asyncio.sleep(0.01)
            task.cancel()
            await task

        self.rust = rust
        with self.assertRaises(asyncio.CancelledError):
            asyncio.run(run())
        self.assertTrue(self.counter.stopped)

    def test_a_scope_hears_of_the_error_that_ends_it(self):
        for name in "steps", "last":
            def rust(message):
                if "name" in message:
                    yield self.call("scope", **{"as": "scope"})
                else:
                    self.assertEqual(self.counter.number, "in")
                    yield {"error": {"$": "builtins:ValueError", "args": ["bad"]}, "set": {}}

            self.rust = rust
            with self.subTest(name), self.assertRaises(ValueError):
                asyncio.run(getattr(self.counter, name)())
            self.assertEqual(self.counter.number, "bad")

    def test_a_generator_gives_values_and_hears_what_its_caller_does(self):
        def rust(message):
            if "name" in message or message.get("ok") == "more":
                yield {"call": len(self.sent), "yield": {"$tuple": [1, "a"]}, "set": {"self.number": len(self.sent)}}
            elif "error" in message:
                yield {"error": message["error"], "set": {"self.number": "closed"}}
            else:
                yield {"ok": "end", "set": {}}

        self.rust = rust
        steps = self.counter.give()
        self.assertEqual(self.sent, [])  # as in Python, nothing runs before the first step
        self.assertEqual(next(steps), (1, "a"))
        self.assertEqual(self.counter.number, 1)
        self.assertEqual(steps.send("more"), (1, "a"))
        with self.assertRaises(StopIteration) as end:
            next(steps)
        self.assertEqual(end.exception.value, "end")
        steps = self.counter.give()
        next(steps)
        steps.close()
        self.assertEqual(self.counter.number, "closed")

    def test_a_scope_of_rust_gets_the_error_of_its_body(self):
        def rust(message):
            if "name" in message:
                yield {"call": 1, "yield": "it"}
            elif "error" in message:
                yield {"ok": None, "set": {"self.number": message["error"]["args"][0]}}

        self.rust = rust
        with self.counter.lent() as thing:
            self.assertEqual(thing, "it")
            raise OSError("gone")
        self.assertEqual(self.counter.number, "gone")

    def test_an_async_generator_gives_values(self):
        def rust(message):
            if message.get("result") != 2:
                yield {"call": message.get("result", 0) + 1, "yield": "x"}
            else:
                yield {"ok": None, "set": {}}

        self.rust = rust

        async def read():
            return [value async for value in self.counter.give_later()]

        self.assertEqual(asyncio.run(read()), ["x", "x"])

    def test_rust_sets_a_field_of_a_class(self):
        def rust(message):
            if "name" in message:
                yield self.call("__class__.__setattr__", args=["limit", 5])
            else:
                yield {"ok": None, "set": {}}

        self.rust = rust
        self.counter.count()
        self.assertEqual(self.hermes.Counter.limit, 5)

    def test_the_values_of_a_generator_can_be_one_list(self):
        self.rust = lambda message: [{"ok": [{"$tuple": [1, "a"]}, 2], "set": {}}]

        async def read():
            return [value async for value in self.counter.give_later()]

        self.assertEqual(list(self.counter.give()), [(1, "a"), 2])
        self.assertEqual(asyncio.run(read()), [(1, "a"), 2])
        self.rust = lambda message: [{"ok": None, "set": {}}]
        self.assertEqual(list(self.counter.give()), [])
        self.assertEqual(asyncio.run(read()), [])

    def test_a_function_without_a_name_of_its_own_goes_to_rust_with_its_variables(self):
        line = self.hermes.table["read"][1].__code__.co_firstlineno
        both, mark = "hermes_part:twice.<locals>.around.<locals>.both", f"hermes_part:<lambda>:{line}"
        table = {name: {"needs": [], "in_step": False, "alone": False, "kept": []} for name in (both, mark)}
        self.hermes.__file__ = "<string>"
        self.rules = rules.Rules(table, self.take)
        self.rules.install("hermes_part", vars(self.hermes))
        self.rust = lambda message: [{"ok": message["name"], "set": {}}]
        self.assertEqual([function("a") for function in self.hermes.table["read"]], [both, mark])
        self.assertEqual(self.sent[0]["args"]["times"], 2)
        self.assertEqual(self.sent[0]["args"]["args"], {"$tuple": ["a"]})
        self.rust = lambda message: [{"python": True, "set": {}}]
        self.assertEqual([function("a") for function in self.hermes.table["read"]], [["a", "a"], "a!"])

    def test_an_exit_of_the_program_goes_to_the_caller_and_not_to_the_event_loop(self):
        async def run():
            with self.assertRaises(SystemExit):
                await self.counter.last()
            return "still there"

        self.rust = lambda message: [self.call("leave") if "name" in message else {"error": message["error"], "set": {}}]
        self.assertEqual(asyncio.run(run()), "still there")

    def test_the_thread_that_receives_leaves_the_garbage_to_the_others(self):
        ours, connection = socket.socketpair()
        ours.sendall('{"id": 1}\n{"id": 2}\n{"id": 3, "ok": "h\N{LATIN SMALL LETTER E WITH ACUTE}"}\n{"id"'.encode())
        ours.close()
        seen, collections = [], []

        def note(*_):
            collections.append(len(seen))

        def receive(message):
            seen.append(message)
            message["more"] = [[] for _ in range(20 * gc.get_threshold()[0])]

        self.rules.receive = receive
        gc.callbacks.append(note)
        try:
            self.rules.receive_all(connection)
            at_the_end = list(collections)
        finally:
            gc.callbacks.remove(note)
            connection.close()
        self.assertEqual([(message["id"], message.get("ok")) for message in seen], [(1, None), (2, None), (3, "h\xe9")])
        self.assertEqual(at_the_end, [])
        self.assertTrue(gc.isenabled())

    def test_a_large_whole_number_keeps_its_value(self):
        values = rules.Codec()
        for number in (0, -(2**63), 2**64 - 1):
            self.assertEqual(values.enc(number), number)
        for number in (2**64, -(2**63) - 1, 10**400):
            self.assertEqual(list(values.enc(number)), ["$int"])
            self.assertEqual(values.dec(values.enc(number)), number)

    def test_each_profile_has_its_own_copy_of_a_chat_app(self):
        """Hermes gives the files of a chat app another name in each profile. A rule has the name of the file."""
        app, part = "plugins.platforms.demo.adapter", "plugins.platforms.demo.part"
        rule = {"in_step": False, "alone": False, "kept": []}
        table = {f"{app}:size": {"needs": [f"{part}:LIMIT"], **rule}, f"{app}:late.<locals>.size": {"needs": [], **rule}}
        rules.RULES = self.rules = rules.Rules(table, self.take)
        copies = []
        for limit, name in enumerate(("platforms__demo", "platforms__demo__home_0123456789ab"), 1):
            for file in ("part", "adapter"):
                module = types.ModuleType(f"hermes_plugins.{name}.{file}")
                module.__file__, module.LIMIT = f"/hermes/plugins/platforms/demo/{file}.py", limit
                exec("class Broken(Exception): ...\ndef size(): return LIMIT * 10", vars(module))
                sys.modules[module.__name__] = module
                self.addCleanup(sys.modules.pop, module.__name__)
            self.rules.install(app, vars(module))
            copies.append(module)

        def rust(message):
            if "name" in message:
                yield {"call": 1, "on": {"$name": f"{part}:size"}, "do": "", "args": [], "named": {}}
            elif message["result"] == 1:
                yield {"call": 2, "on": {"$new": "ferrmes_rules:RULES.inner", "args": [f"{app}:late.<locals>.size", {}, []],
                                         "named": {}}, "do": "", "args": [], "named": {}, "set": {}}
            else:
                yield {"error": message["error"], "set": {}}

        for limit, module in enumerate(copies, 1):
            self.sent, self.rust = [], lambda _: [{"python": True}]
            self.assertEqual(module.size(), limit * 10)
            self.assertEqual(self.sent[0]["needs"], {f"{part}:LIMIT": limit})

            def end(message, module=module):
                if message["name"].endswith("<locals>.size"):
                    return [{"error": {"$": f"{part}:Broken", "args": ["bad"]}, "set": {}}]
                return rust(message)

            self.sent, self.rust = [], lambda message, end=end: end(message) if "name" in message else rust(message)
            with self.assertRaises(sys.modules[module.__name__.replace("adapter", "part")].Broken):
                module.size()
            self.assertEqual([m["ok"] for m in self.sent if "ok" in m], [limit * 10])
            self.assertEqual(self.sent[-1]["error"]["$"], f"{part}:Broken")


if __name__ == "__main__":
    unittest.main()
