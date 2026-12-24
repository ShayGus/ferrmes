"""Runs a script of `libraries.py` with the Python libraries of Hermes. It prints one line for each step."""
import ast
import asyncio
import io
import json
import sys
import threading
import types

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


MAIN.Listener, MAIN.Answers, MAIN.Routes = Listener, Answers, Routes
sys.modules["script"] = MAIN


# Rust has plain texts for these.
TEXTS = {"yarl:URL", "mautrix.types.event.type:EventType", "mautrix.types.event.message:MessageType", "mautrix.types.event.message:RelationType", "mautrix.types.event.state:Membership"}


def shown(value):
    match value:
        case bytes(): return {"bytes": value.decode(errors="replace")}
        case tuple(): return {"tuple": [*map(shown, value)]}
        case list(): return [*map(shown, value)]
        case dict(): return {str(key): shown(item) for key, item in value.items()}
        case None | bool() | int() | float() | str(): return value
    if name_of(type(value)) in TEXTS:
        return str(value)
    if hasattr(value, "items"):  # such as the attributes of a message
        return shown(dict(value.items()))
    return {"object": name_of(type(value))}


def name_of(kind):
    return f"{kind.__module__}:{kind.__qualname__}"


async def main():
    names = {}
    for node in ast.parse(sys.stdin.read()).body:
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
