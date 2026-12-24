#!/usr/bin/env python3
"""Asks Python 3.14 for the right results of `crates/stdlib`, and Hermes for the ones of the gateway.

    test-kit/venv/bin/python test-kit/stdlib.py [FOLDER ...]

`cases/NAME.py` in each of the folders has small pieces of Python with a blank line between them. The first one runs
before each of the others. The value of the last line is the result, or the error that comes. `T` is an empty folder.
This program runs all pieces and writes their results to `results.json`, together with the pieces as trees. The Rust tests
`crates/stdlib/tests/python` and `src/gateway/live/cases.rs` run the trees with the functions in Rust and compare. FOLDER
has other pieces in its `cases`, such as the ones of `record_store.py`. `at(1700000000.5)` stops the clock, see `fixed.py`.
"""

import ast
import asyncio
import inspect
import json
import os
import pathlib
import re
import shutil
import signal
import sys
import tempfile
import warnings

import fixed

ROOT = pathlib.Path(__file__).resolve().parent.parent
LONGEST = 1_000_000  # letters of a result
SECONDS = 20  # for one piece
HOME = "/tmp/somebody"  # a new one for each piece
PLACES = ["crates/background/tests/python", "crates/shared/tests/python", "crates/stdlib/tests/python", "src/gateway/live"]
sys.path.insert(1, str(pathlib.Path(__file__).resolve().parent / "hermes"))


def tree(node):
    if isinstance(node, ast.Constant):
        kind = type(node.value).__name__
        value = node.value.hex() if kind == "bytes" else str(node.value) if kind in ("int", "float") else node.value
        return {"_": "Constant", "kind": kind, "value": None if kind == "ellipsis" else value}
    if isinstance(node, ast.AST):
        fields = {name: tree(value) for name, value in ast.iter_fields(node) if name not in ("ctx", "type_comment")}
        return {"_": type(node).__name__} | fields
    if isinstance(node, list):
        return [tree(item) for item in node]
    return node


def run(first, piece, folder):
    before = dict(os.environ)
    names = {"T": folder, "__name__": "__main__", "at": fixed.at}
    fixed.end()
    code = ast.parse(first + "\n" + piece)
    last = code.body.pop() if isinstance(code.body[-1], ast.Expr) else None
    flags = ast.PyCF_ALLOW_TOP_LEVEL_AWAIT

    async def work():
        done = eval(compile(code, "piece", "exec", flags), names)
        if inspect.iscoroutine(done):
            await done
        if last is None:
            return None
        value = eval(compile(ast.Expression(last.value), "piece", "eval", flags), names)
        if inspect.iscoroutine(value):
            value = await value
        return repr(value)

    def stop(*_):
        raise TimeoutError("it did not end")

    signal.signal(signal.SIGALRM, stop)
    signal.alarm(SECONDS)
    try:
        result = asyncio.run(work())
    except BaseException as error:
        kind = type(error)
        text = str(error)
        result = f"{kind.__module__}:{kind.__qualname__}: {text}"
        if text == "it did not end":
            print(text, piece, file=sys.stderr)
    signal.alarm(0)
    os.environ.clear()
    os.environ.update(before)
    return result if result is None else result.replace(folder, "$T")


def results_of(file):
    # The Python program behind the gateway does not see that the gateway goes to another folder.
    stays = file.parent.parent == ROOT / PLACES[-1]
    first, *pieces = re.split(r"\n\s*\n(?=\S)", file.read_text().strip())
    for piece in pieces:
        shutil.rmtree(HOME, ignore_errors=True)
        with tempfile.TemporaryDirectory(prefix="stdlib-") as folder:
            os.chdir("/" if stays else folder)
            result = run(first, piece, os.path.realpath(folder))
            os.chdir("/")
        # A text in Rust cannot have half of a pair of surrogates, and some recorded calls give a whole chat again and again.
        row = {"file": file.stem, "piece": piece, "result": result, "tree": tree(ast.parse(first + "\n" + piece).body)}
        row = json.dumps(row, ensure_ascii=False, separators=(",", ":"))
        if len(result or "") > LONGEST or re.search("[\ud800-\udfff]", row):
            print("left out:", file.stem, piece[:60], file=sys.stderr)
        else:
            yield row


def main():
    environment = {"HOME": HOME, "LANG": "C.UTF-8", "PATH": "/usr/bin:/bin", "TZ": "UTC"}
    if dict(os.environ) != environment:
        # Python reads some of them only when it starts.
        os.execve(sys.executable, [sys.executable, *sys.argv], environment)
    warnings.simplefilter("ignore")
    fixed.install()
    for place in sys.argv[1:] or PLACES:
        folder = ROOT / place
        results = [result for file in sorted((folder / "cases").glob("*.py")) for result in results_of(file)]
        lines = ",\n".join(results)
        (folder / "results.json").write_text(f"[\n{lines}\n]\n")
        print(place, len(results), "pieces", file=sys.stderr)


if __name__ == "__main__":
    main()
