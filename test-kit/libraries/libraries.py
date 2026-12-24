"""Runs a script two times: with the Python libraries of Hermes, and with the Rust that stands in their place. Both sides
talk to the same false server. Then it compares the values, the errors and the requests.

    python3 test-kit/libraries/libraries.py [NAME...]

It needs `test-kit/venv` (see `test-kit/README.md`) and `cargo build -p ferrmes-library-test`."""
import ast
import difflib
import importlib
import json
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "oracle"), str(HERE.parent / "sessions")]
RUST = Path(os.environ.get("CARGO_TARGET_DIR", HERE.parents[1] / "target")) / "debug/ferrmes-library-test"
CASES = {}


def case(name, server, **options):
    """A script with the name of its function. The doc string is the code, and the function gives its values."""
    def add(function):
        CASES[f"{name}: {function.__name__.replace('_', ' ')}"] = (server, function, options)
        return function
    return add


def steps(code):
    """The steps of a script, for a program that cannot read Python. An imported name is `module:name`."""
    imports, found = {}, []

    def path(node):
        if type(node) is ast.Name:
            return imports.get(node.id)
        if type(node) is ast.Attribute and (start := path(node.value)):
            return f"{start}{'.' if ':' in start else ':'}{node.attr}"

    def value(node):
        if known := path(node):
            return {"name": known}
        match node:
            case ast.Constant(bytes() as data): return {"bytes": [*data]}
            case ast.Constant(data): return {"value": data}
            case ast.UnaryOp(ast.USub(), ast.Constant(data)): return {"value": -data}
            case ast.Name(name): return {"var": name}
            case ast.Attribute(of, name): return {"field": [value(of), name]}
            case ast.Subscript(of, key): return {"item": [value(of), value(key)]}
            case ast.Await(work): return {"wait": value(work)}
            case ast.List(items): return {"list": [*map(value, items)]}
            case ast.Tuple(items): return {"tuple": [*map(value, items)]}
            case ast.Dict(keys, values): return {"dict": [value(part) for pair in zip(keys, values) for part in pair]}
            case ast.Call(function, args, named):
                return {"call": [value(function), [*map(value, args)], {part.arg: value(part.value) for part in named}]}
        raise ValueError(f"a script cannot have {ast.unparse(node)}")

    for node in ast.parse(code).body:
        match node:
            case ast.Import(names): imports |= {name.asname or name.name: name.name for name in names}
            case ast.ImportFrom(module, names): imports |= {name.asname or name.name: f"{module}:{name.name}" for name in names}
            case ast.Assign([ast.Name(name)], new): found.append({"set": name, "do": value(new)})
            case ast.Expr(new): found.append({"do": value(new)})
            case _: raise ValueError(f"a script cannot have {ast.unparse(node)}")
    return found


def run(side, name):
    make, function, options = CASES[name]
    server = make()
    try:
        code = function(server)
        env = {"PATH": "/usr/bin:/bin", "HOME": "/nonexistent", "TZ": "UTC", "FERRMES_FALSE": "1", **server.env, **options.get("env", {})}
        if side == "python":
            command, given = [HERE.parent / "venv/bin/python3", "-W", "ignore", HERE / "python_side.py"], json.dumps(code)
        else:
            command, given = [RUST], "".join(json.dumps(step) + "\n" for step in steps(code))
        done = subprocess.run(command, input=given, env=env, text=True, capture_output=True, timeout=120)
        values = [json.loads(line) for line in done.stdout.splitlines()]
        lines = [ast.unparse(node) for node in ast.parse(code).body if type(node) not in (ast.Import, ast.ImportFrom)]
        result = {"steps": [[line, value] for line, value in zip(lines, values)], "requests": server.asked}
        if len(values) < len(lines):
            result["stopped"] = done.stderr[-2000:]
        text = re.sub(r"eyJ[\w-]+\.[\w-]+\.[\w-]+", "TOKEN", json.dumps(result))  # a token has the time in it
        result = json.loads(text.replace(str(server.port), "PORT"))
        return options.get("clean", lambda result: result)(result)
    finally:
        server.close()


def shown(result):
    return json.dumps(result, indent=1, ensure_ascii=False, sort_keys=True).splitlines()


def main():
    for file in sorted(HERE.glob("scripts_*.py")):
        importlib.import_module(file.stem)
    names = [name for name in CASES if all(word in name for word in sys.argv[1:])]
    with ThreadPoolExecutor(8) as pool:
        both = [[pool.submit(run, side, name) for side in ("python", "rust")] for name in names]
        bad = 0
        for name, pair in zip(names, both):
            old, new = (shown(job.result()) for job in pair)
            print(f"{'same     ' if old == new else 'DIFFERENT'} {name}", flush=True)
            if old != new:
                bad += 1
                print("\n".join(difflib.unified_diff(old, new, "python", "rust", n=4, lineterm="")))
    print(f"{len(names) - bad} of {len(names)} are the same")
    return bool(bad)


if __name__ == "__main__":
    sys.modules["libraries"] = sys.modules["__main__"]
    sys.exit(main())
