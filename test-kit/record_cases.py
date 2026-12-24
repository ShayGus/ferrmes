#!/usr/bin/env python3
"""Makes pieces for `stdlib.py` from the calls that Hermes's own tests do.

    test-kit/venv/bin/python test-kit/record_cases.py FOLDER[,FOLDER ...] NAME [TEST ...]

The tests of Hermes cannot call functions that run only in the store of the gateway. This program runs
the tests of Hermes without Rust, writes down with which plain arguments they call the functions of this folder, and
keeps some calls of each function: the ones with different results first. `stdlib.py` then asks Python again, and the
Rust test `src/gateway/live/cases.rs` compares. Without `TEST`, it takes the test files that name the modules of
the folder most often. A function that ends a process, starts one or deletes something is left out.
"""

import collections
import concurrent.futures
import dataclasses
import datetime
import decimal
import enum
import json
import math
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import types

KIT = pathlib.Path(__file__).resolve().parent
HERMES = KIT / "hermes"
OUT = "RECORD_CASES"
DANGER = {"kill", "killpg", "terminate", "Popen", "rmtree", "unlink", "rmdir", "remove_tree", "execv", "execve", "_exit",
          "create_subprocess_exec", "create_subprocess_shell", "check_output", "check_call", "urlopen", "Client", "AsyncClient"}
CALLS = 8  # for each function
FILES = 12  # with tests, for each module
LONGEST = 700  # letters of one call


class NotPlain(Exception):
    pass


def written(value, modules):
    """The Python that makes this value. `modules` gets the modules that it needs."""
    kind = type(value)
    if value is None or value is ... or kind in (bool, int, str, bytes):
        # GitHub refuses a file with the made-up keys of the tests.
        return repr(value).replace("sk-proj-", r"sk-proj\x2d")
    if kind is float:
        return repr(value) if math.isfinite(value) else f"float('{value}')"
    if kind in (list, tuple, set, frozenset, collections.deque):
        items = [written(item, modules) for item in value]
        if kind is list:
            return f"[{', '.join(items)}]"
        if kind is tuple:
            return f"({', '.join(items)}{',' if len(items) == 1 else ''})"
        if kind is set and items:
            return "{%s}" % ", ".join(sorted(items))
        name = kind.__name__
        if kind is collections.deque:
            raise NotPlain(kind)
        return f"{name}([{', '.join(sorted(items))}])"
    if kind in (dict, collections.OrderedDict):
        return "{%s}" % ", ".join(f"{written(key, modules)}: {written(item, modules)}" for key, item in value.items())
    if isinstance(value, pathlib.PurePath):
        modules.add("pathlib")
        return f"pathlib.Path({str(value)!r})"
    if kind in (datetime.datetime, datetime.date, datetime.timedelta, datetime.timezone, datetime.time):
        modules.add("datetime")
        return repr(value)
    if kind is decimal.Decimal:
        modules.add("decimal")
        return f"decimal.{value!r}"
    if kind is types.SimpleNamespace:
        modules.add("types")
        return f"types.SimpleNamespace({', '.join(f'{name}={written(item, modules)}' for name, item in vars(value).items())})"
    if isinstance(value, types.MappingProxyType):
        modules.add("types")
        return f"types.MappingProxyType({written(dict(value), modules)})"
    if isinstance(value, enum.Enum):
        return f"{of_module(kind, modules)}.{value.name}"
    if dataclasses.is_dataclass(value) and not isinstance(value, type):
        fields = []
        for field in dataclasses.fields(value):
            if field.init:
                fields.append(f"{field.name}={written(getattr(value, field.name), modules)}")
        return f"{of_module(kind, modules)}({', '.join(fields)})"
    if isinstance(value, tuple) and hasattr(kind, "_fields"):
        return f"{of_module(kind, modules)}({', '.join(written(item, modules) for item in value)})"
    if isinstance(value, (type, types.FunctionType)):
        return of_module(value, modules)
    raise NotPlain(kind)


def of_module(thing, modules):
    module, path = thing.__module__, thing.__qualname__
    found = sys.modules.get(module)
    for part in path.split("."):
        found = getattr(found, part, None)
    if found is not thing or module.startswith(("test", "conftest", "builtins")) and module != "builtins":
        raise NotPlain(thing)
    if module == "builtins":
        return path
    modules.add(module)
    return f"{module}.{path}"


class Recorder:
    """The plugin of pytest, see `sys.monitoring`."""

    def __init__(self, names):
        self.wanted = collections.defaultdict(set)
        for name in names:
            module, _, path = name.partition(":")
            self.wanted[module].add(path)
        self.files = {}
        for module in self.wanted:
            place = HERMES / module.replace(".", "/")
            self.files[str(place / "__init__.py" if place.is_dir() else place.with_suffix(".py"))] = module
        self.calls = collections.defaultdict(dict)
        self.open = {}
        self.busy = False

    def start(self):
        watch = sys.monitoring
        watch.use_tool_id(watch.PROFILER_ID, "record_cases")
        watch.register_callback(watch.PROFILER_ID, watch.events.PY_START, self.begin)
        watch.register_callback(watch.PROFILER_ID, watch.events.PY_RETURN, self.end)
        watch.set_events(watch.PROFILER_ID, watch.events.PY_START | watch.events.PY_RETURN)

    def begin(self, code, _):
        module = self.files.get(code.co_filename)
        if module is None or code.co_qualname not in self.wanted[module] or DANGER & set(code.co_names):
            return sys.monitoring.DISABLE
        if self.busy or len(self.calls[module, code.co_qualname]) > 400:
            return None
        self.busy = True
        try:
            frame = sys._getframe(1)
            if frame.f_code is code:
                self.open[id(frame)] = self.call(module, code, frame.f_locals)
        except (NotPlain, RecursionError):
            pass
        except Exception as error:
            print("record_cases:", module, code.co_qualname, repr(error), file=sys.stderr)
        finally:
            self.busy = False
        return None

    def call(self, module, code, values):
        modules = {module}
        count, flags = code.co_argcount, code.co_flags
        names = list(code.co_varnames[:count + code.co_kwonlyargcount])
        path, given = code.co_qualname, []
        positional, named = names[:count], names[count:]
        owner, _, last = path.rpartition(".")
        prefix = f"{module}."
        is_property = False
        if owner:
            found = sys.modules[module]
            for part in owner.split("."):
                found = getattr(found, part)
            kept = next((vars(base)[last] for base in found.__mro__ if last in vars(base)), None)
            is_property = isinstance(kept, property) or type(kept).__name__ == "cached_property"
            if isinstance(kept, classmethod):
                positional = positional[1:]
            elif not isinstance(kept, staticmethod):
                prefix = written(values[positional[0]], modules) + "."
                path, positional = last, positional[1:]
                if last in ("__init__", "__post_init__", "__new__"):
                    raise NotPlain(last)
        given += [written(values[name], modules) for name in positional]
        rest = len(names)
        if flags & 0x04:
            given += [written(value, modules) for value in values[code.co_varnames[rest]]]
            rest += 1
        given += [f"{name}={written(values[name], modules)}" for name in named]
        if flags & 0x08:
            given += [f"{name}={written(value, modules)}" for name, value in values[code.co_varnames[rest]].items()]
        text = prefix + path + ("" if is_property else f"({', '.join(given)})")
        if flags & 0x20:
            text = f"list({text})"
        elif flags & 0x80:
            text = f"await {text}"
        elif flags & 0x200:
            raise NotPlain("async generator")
        if len(text) > LONGEST or "/tmp/hkc" in text or " at 0x" in text:
            raise NotPlain("long")
        return module, code.co_qualname, text, sorted(modules)

    def end(self, code, _, value):
        if self.files.get(code.co_filename) is None:
            return sys.monitoring.DISABLE
        frame = sys._getframe(1)
        if self.busy or (call := self.open.pop(id(frame), None)) is None:
            return None
        self.busy = True
        try:
            module, path, text, modules = call
            shape = repr(value)
            self.calls[module, path].setdefault(text, [modules, re.sub(r"0x[0-9a-f]+", "", shape)[:300]])
        except Exception:
            pass
        finally:
            self.busy = False
        return None

    def pytest_unconfigure(self):
        sys.monitoring.set_events(sys.monitoring.PROFILER_ID, 0)
        out = pathlib.Path(os.environ[OUT]) / f"{os.getpid()}.json"
        out.write_text(json.dumps([[*name, calls] for name, calls in self.calls.items()]))


def pytest_configure(config):
    recorder = Recorder(json.loads((pathlib.Path(os.environ[OUT]) / "names").read_text()))
    recorder.start()
    config.pluginmanager.register(recorder, "record_cases_recorder")


def tests_of(modules):
    """The test files that name each module most often."""
    texts = {str(file.relative_to(HERMES)): file.read_text() for file in (HERMES / "tests").rglob("test_*.py")}
    found = set()
    for module in modules:
        package, _, name = module.rpartition(".")
        # A test of a whole package names it for its parts.
        wanted = [rf"(?:from|import)\s+{re.escape(module)}(?![\w.])", rf"[\"']{re.escape(module)}[.:\"']"][not package:]
        if package:
            wanted.append(rf"from\s+{re.escape(package)}\s+import\s+(?:\([^)]*|[^\n(]*)\b{name}\b")
        wanted = re.compile("|".join(wanted))
        counts = {file: len(wanted.findall(text)) + 5 * (name in file) for file, text in texts.items()
                  if name in text and wanted.search(text)}
        found.update(sorted(counts, key=lambda file: (-counts[file], file))[:FILES])
    return sorted(found)


def run_tests(tests, out):
    home = tempfile.mkdtemp(prefix="hkc.")
    os.makedirs(f"{home}/t")
    environment = {"PATH": f"{KIT}/venv/bin:/usr/local/bin:/usr/bin:/bin", "HOME": home, "TMPDIR": f"{home}/t", "TZ": "UTC",
                   "LANG": "C.UTF-8", "PYTHONHASHSEED": "0", OUT: out, "PYTHONPATH": str(KIT)}
    try:
        subprocess.run([sys.executable, "-m", "pytest", *tests, "-q", "--tb=no", "-m", "", "-p", "no:cacheprovider", "-p", "record_cases",
                        f"--basetemp={home}/p"], cwd=HERMES, env=environment, timeout=300, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL, check=False)
    except subprocess.TimeoutExpired:
        print("too slow:", *tests, file=sys.stderr)
    finally:
        shutil.rmtree(home, ignore_errors=True)


def main():
    folders, name, *tests = sys.argv[1:]
    text = "\n".join(file.read_text() for folder in folders.split(",") for file in pathlib.Path(folder).rglob("*.rs"))
    names = sorted(set(re.findall(r'\b(?:code|plain|inner|flow|function)!\(\s*"([^"<]+:[^"<]+)"', text)))
    modules = {name.partition(":")[0] for name in names}
    tests = tests or tests_of(modules)
    print(len(names), "functions,", len(tests), "test files", file=sys.stderr)
    with tempfile.TemporaryDirectory(prefix="cases-") as out:
        (pathlib.Path(out) / "names").write_text(json.dumps(names))
        with concurrent.futures.ThreadPoolExecutor(3) as pool:
            parts = [tests[start::40] for start in range(40)]
            list(pool.map(lambda part: part and run_tests(part, out), parts))
        choose(name, names, pathlib.Path(out))


def choose(name, names, out):
    """Writes the pieces from the calls in this folder."""
    calls = collections.defaultdict(dict)
    for file in sorted(out.glob("*.json")):
        for module, path, found in json.loads(file.read_text()):
            calls[f"{module}:{path}"] |= found
    pieces = []
    for function in names:
        kinds = collections.defaultdict(list)
        for text, (needs, shape) in sorted(calls.get(function, {}).items(), key=lambda item: len(item[0])):
            if "object at" not in shape:
                kinds[shape].append(f"import {', '.join(needs)}\n{text}")
        pieces += [some.pop(0) for some in kinds.values()][:CALLS]
        pieces += [call for some in kinds.values() for call in some][:max(0, CALLS - len(kinds)) // 2]
    target = KIT.parent / "src/gateway/live/cases" / f"{name}.py"
    target.parent.mkdir(exist_ok=True)
    print(len(pieces), "pieces before the check", file=sys.stderr)
    write(target, stable(target, pieces))
    done = {name for name in names if calls.get(name)}
    print("No plain call for:", *sorted(set(names) - done), sep="\n", file=sys.stderr)


def write(target, pieces):
    head = '"""The calls that tests of Hermes do. `test-kit/record_cases.py` writes this file."""'
    target.write_text("\n\n".join([head, *pieces]) + "\n")


def stable(target, pieces):
    """The pieces that have the same result each time, also one day later, and soon, and that ask no server."""
    write(target, pieces)
    seen = [collections.defaultdict(list) for _ in range(4)]
    for results, later in zip(seen, (0, 0, 0, 24 * 60 * 60)):
        done = subprocess.run([sys.executable, "-c", CHECK, str(KIT), str(target), str(later)], stdout=subprocess.PIPE, text=True, check=True)
        for line in done.stdout.splitlines():
            if line.startswith('["piece", '):
                _, piece, result, seconds = json.loads(line)
                if seconds < 1 and " at 0x" not in (result or ""):
                    results[piece].append(result)
    return [piece for piece in pieces if seen[0][piece] and all(results[piece] == seen[0][piece] for results in seen)]


CHECK = """
import json, os, pathlib, socket, sys, time
kit, target, later = sys.argv[1:]
environment = {"HOME": "/home/somebody", "LANG": "C.UTF-8", "PATH": "/usr/bin:/bin", "TZ": "UTC"}
if dict(os.environ) != environment:
    os.execve(sys.executable, [sys.executable, "-c", open("/proc/self/cmdline").read().split("\\0")[2], kit, target, later], environment)
sys.path.insert(0, kit)
import stdlib
asked = []
def refuse(*_, **__):
    asked.append(True)
    raise OSError("a piece asks no server")
socket.socket.connect = socket.socket.connect_ex = socket.getaddrinfo = refuse
out = os.fdopen(os.dup(1), "w")
clock = time.time
time.time = lambda: clock() + int(later)
before = time.monotonic()
for result in stdlib.results_of(pathlib.Path(target)):
    now = time.monotonic()
    result = json.loads(result)
    if not asked:
        print(json.dumps(["piece", result["piece"], result["result"], now - before]), file=out, flush=True)
    asked.clear()
    before = now
"""


if __name__ == "__main__":
    main()
