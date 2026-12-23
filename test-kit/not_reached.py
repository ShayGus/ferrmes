#!/usr/bin/env python3
"""Finds the functions of the older terminal server (`tui_gateway`) that a running gateway cannot reach.

usage: not_reached.py [--write]

The older server has two lives. In its own program it answers one terminal alone. In a gateway it answers only the
requests that the gateway itself does not know. Hermes has a list that says which ones these are, and a Hermes test
compares it with the code: `tests/hermes_cli/serve_handler_ledger.json`.

This starts from those requests and from all other Hermes files that name `tui_gateway`. A function is reached if
reached code has its name, as a word or as a text. So a function with a common name counts as reached although nothing
calls it, and a rare path, an error or a client of another kind never hides one. Three facts make it narrower:

- In a gateway the older server has no open chat. All that can open one are requests that the gateway refuses. So the
  code after "session not found" and the work for each open chat do not run.
- A gateway has an owner of its chats before it starts its group chats and its website (`gateway/run_runtime.py`). So
  the ways to start these without an owner (`NO_GATEWAY`) do not run.
- Two classes use a request whose name they get while they run, and this does not follow them. `HostedRoomServerRPC` is
  for the group chats of the older server, and a gateway has its own (`gateway/session_hosted_rpc.py`). `ComputeHost` is
  a helper program for the turns of an open chat of the older server.

`--write` writes `lists/not_reached.tsv`, which `pieces.py` reads.
"""
import argparse
import ast
import collections
import json
import re

from pieces import HERMES, KIT, method

LIST = KIT / "lists" / "not_reached.tsv"
FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef)
LEDGER = HERMES / "tests/hermes_cli/serve_handler_ledger.json"
# Tests of Hermes and the tools of its authors.
OTHERS = ("tests/", "scripts/", "evals/", "apps/")
NO_GATEWAY = {"_start_hosted_room_worker_sync", "standalone_lifespan"}
HEAD = """# test-kit/not_reached.py writes this list: functions that run only when the older terminal server is its own program.
"""


def live(statements):
    """The statements that run although the server has no open chat."""
    for place, line in enumerate(statements):
        if isinstance(line, ast.For) and "_sessions" in re.split(r"\W", ast.unparse(line.iter)):
            yield line.iter
            continue
        yield line
        asks = isinstance(line, ast.Assign) and re.match(r"\w+, err = _sess(_nowait|_building)?\(", ast.unparse(line))
        if asks and ast.unparse(statements[place + 1]).startswith("if err:\n    return "):
            yield statements[place + 1]
            return


def words(node, inner=None, run=live):
    """The names and the short texts in the code of a node. `inner` gets each function and class of a module."""
    found, todo = set(), [node]
    while todo:
        node = todo.pop()
        if isinstance(node, ast.Name):
            found.add(node.id)
        elif isinstance(node, ast.Attribute):
            found.add(node.attr)
        elif isinstance(node, ast.alias):
            found |= set(node.name.split("."))
        elif isinstance(node, ast.ImportFrom):
            found |= set((node.module or "").split("."))
        elif isinstance(node, ast.Constant) and isinstance(node.value, str) and re.fullmatch(r"[\w.:]+", node.value):
            found |= set(re.split(r"[.:]", node.value))
        elif isinstance(node, (ast.Subscript, ast.Call)):
            # One request can use another one of the same server.
            found |= {f"-> {name}" for name in re.findall(r"^_methods(?:\.get\(|\[)'([\w.]+)'", ast.unparse(node))}
        for name, value in ast.iter_fields(node):
            parts = value if isinstance(value, list) else [value]
            for part in run(parts) if name == "body" else parts:
                is_note = isinstance(part, ast.Expr) and isinstance(part.value, ast.Constant)
                if inner is not None and isinstance(part, (*FUNCTIONS, ast.ClassDef)):
                    inner.append(part)
                    todo += part.decorator_list
                elif isinstance(part, ast.AST) and not is_note and getattr(part, "name", "") not in NO_GATEWAY:
                    todo.append(part)
    return found


def read(path, parts, requests):
    """Puts the code of a module, of its functions and of its classes in `parts`, by their short names."""
    module = path.relative_to(HERMES).with_suffix("").as_posix().removesuffix("/__init__").replace("/", ".")
    outer = []
    code = words(ast.parse(path.read_text()), outer)
    parts[module.rpartition(".")[2]].append(([], code, code))
    for node in outer:
        names, short = [node.name], node.name
        if isinstance(node, ast.ClassDef):
            # A program can make the name of a method while it runs, so a class is one thing. What the class itself
            # calls runs when Python loads the module.
            loads = set().union(*(words(part) for part in node.body if not isinstance(part, FUNCTIONS)))
            names = [part.name for part in node.body if isinstance(part, FUNCTIONS) and part.name not in loads]
            names = [f"{node.name}.{name}" for name in names]
        elif request := method(node).partition("_.")[2]:
            # Some requests have only the last part of their name here.
            request = next((known for known in requests if f".{known}".endswith(f".{request}")), None)
            if request is None and node.name == "_":
                raise ValueError(f"{module} answers a request that Hermes does not list: {method(node)}")
            names = [method(node) if node.name == "_" else node.name]
            short = f"-> {request}" if request else node.name
        found = ([f"{module}:{name}" for name in names], words(node), words(node, run=iter))
        parts[short].append(found)
        if short != node.name != "_":
            parts[node.name].append(found)


def reached(parts, todo, place):
    """The names of all that the code with these words can reach."""
    seen, todo = set(), set(todo)
    while todo:
        word = todo.pop()
        seen.add(word)
        for found in parts.get(word, []):
            todo |= found[place] - seen
    return seen


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--write", action="store_true")
    options = parser.parse_args()
    parts = collections.defaultdict(list)
    rows = [row for row in json.loads(LEDGER.read_text())["handlers"] if row["kind"] == "rpc"]
    for path in (HERMES / "tui_gateway").rglob("*.py"):
        read(path, parts, [row["handler"] for row in rows])
    start = {f"-> {row['handler']}" for row in rows if "legacy fallback" in row["current_path"]}
    refused = {f"-> {row['handler']}" for row in rows} & set(parts) - start
    for path in HERMES.rglob("*.py"):
        name = path.relative_to(HERMES).as_posix()
        if not name.startswith((*OTHERS, "tui_gateway/")) and "tui_gateway" in (text := path.read_text()):
            start |= words(ast.parse(text))
    known = reached(parts, start, 1)
    ways = {name: reached(parts, [name], 2) for name in sorted(refused - known)}
    lines = {}
    alive = {name for short in known for found in parts.get(short, []) for name in found[0]}
    with_chat = reached(parts, start, 2)
    for short, found in parts.items():
        by = [name.removeprefix("-> ") for name, names in ways.items() if short in names]
        reason = "Only tests of Hermes call it"
        if by:
            reason = "Only the older server alone answers " + ", ".join(by[:2]) + (" and more" if by[2:] else "")
        elif short in with_chat or short in NO_GATEWAY:
            reason = "It needs an open chat of the older server, and a gateway has none there"
        lines |= {name: f"{name}\t{reason}.\n"
                  for names, *_ in found for name in names if name not in alive}
    print(f"{len(lines)} functions")
    if options.write:
        LIST.write_text(HEAD + "".join(sorted(lines.values())))


if __name__ == "__main__":
    main()
