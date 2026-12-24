"""Runs a script of `libraries.py` with the Python libraries of Hermes. Each line has a part of the script as JSON. It
prints one line for each step."""
import ast
import asyncio
import io
import json
import sys
import threading
import types
from pathlib import Path

MAIN = types.ModuleType("script")


class Listener:
    """A function that remembers what it gets, and then calls these methods of its first argument."""

    def __init__(self, *methods):
        self.methods, self.got, self.change = methods, [], threading.Condition()

    def __call__(self, *args):
        with self.change:
            self.got.append(args)
            method = self.methods and self.methods[min(len(self.got), len(self.methods)) - 1]
            self.change.notify_all()
        if method:
            getattr(args[0], method)()

    def calls(self, count=1):
        with self.change:
            self.change.wait_for(lambda: len(self.got) >= count, 20)
            return [*self.got]


class Answers:
    """An `async` function that remembers what it gets, and always has the same answer. Without one it raises an error."""

    def __init__(self, answer=None):
        self.answer, self.got = answer, []

    async def __call__(self, event):
        self.got.append((event,))
        if self.answer is None:
            raise ValueError("no answer")
        return self.answer

    def calls(self):
        return [*self.got]


class Routes:
    """A server for `App` that serves nothing."""

    def register_route(self, method, path, handler):
        pass


async def wait_all(tasks):
    """Waits for the tasks, and for what they started."""
    await asyncio.gather(*tasks)
    await asyncio.sleep(0.2)


def rooms_of(rooms, joined, client):
    """The rooms of a client as Hermes gives them to the encryption."""
    sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "hermes"))
    from plugins.platforms.matrix.adapter_crypto import _CryptoStateStore
    return _CryptoStateStore(rooms, joined, client)


MAIN.wait_all, MAIN.rooms_of = wait_all, rooms_of
MAIN.Listener, MAIN.Answers, MAIN.Routes = Listener, Answers, Routes
sys.modules["script"] = MAIN


# Rust has plain texts for these.
TEXTS = {"yarl:URL", "mautrix.types.event.type:EventType", "mautrix.types.event.message:MessageType", "mautrix.types.event.message:RelationType", "mautrix.types.event.state:Membership"}

LOOSE = {"mautrix.types.util.obj:Obj"}  # they have each field that one asks for


def shown(value):
    match value:
        case bytes(): return {"bytes": value.decode(errors="replace")}
        case tuple(): return {"tuple": [*map(shown, value)]}
        case list(): return [*map(shown, value)]
        case dict(): return {str(key): shown(item) for key, item in value.items()}
        case None | bool() | int() | float() | str(): return value
    if name_of(type(value)) in TEXTS:
        return str(value)
    if name_of(type(value)) in LOOSE:
        return {"object": name_of(type(value))}
    if hasattr(value, "items"):  # such as the attributes of a message
        return shown(dict(value.items()))
    return {"object": name_of(type(value))}


def name_of(kind):
    return f"{kind.__module__}:{kind.__qualname__}"


async def main():
    names = {}
    while line := await asyncio.to_thread(sys.stdin.readline):
        for node in ast.parse(json.loads(line)).body:
            shows = type(node) is ast.Expr
            if shows:
                node = ast.Assign([ast.Name("_result", ast.Store())], node.value)
            code = compile(ast.fix_missing_locations(ast.Module([node], [])), "script", "exec", ast.PyCF_ALLOW_TOP_LEVEL_AWAIT)
            try:
                if (work := eval(code, names)) is not None:
                    await work
                result = shown(names["_result"]) if shows else None
            except Exception as error:
                result = {"error": name_of(type(error)), "text": str(error)}
            if type(node) not in (ast.Import, ast.ImportFrom):
                print(json.dumps(result), flush=True)


asyncio.run(main())
