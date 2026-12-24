#!/usr/bin/env python3
"""Gives the tests of Hermes to the store, for the functions that `port.py` wrote.

    test-kit/venv/bin/python test-kit/hermes_tests.py FILE... > TESTS.json
    HERMES_TESTS=TESTS.json cargo test -p ferrmes-stdlib --test hermes

These functions run only in the store, so pytest cannot call them. This program runs the test files (such as
`tests/hermes_cli/test_kanban_db.py`) with pytest and plain Hermes, and writes down the tests that pass: their code as
trees, their fixtures and their parameters. `crates/stdlib/tests/hermes` runs the trees with the functions in Rust.
Fixtures that every test has are left out, except the ones in `AUTOMATIC`.
"""

import ast
import json
import os
import pathlib
import subprocess
import sys
import tempfile

KIT = pathlib.Path(__file__).resolve().parent
HERMES = (KIT / "hermes").resolve()
OUT = "HERMES_TESTS_OUT"
# What pytest or the runner has itself.
OWN = {"tmp_path", "monkeypatch", "capsys", "caplog", "request", "tmp_path_factory", "capfd", "recwarn"}
# Fixtures of `conftest.py` that every test has and that change what the code under test does.
AUTOMATIC = {"_neutralize_kanban_memory_guard", "_neutralize_git_safe_directory_read"}


class Recorder:
    """The plugin of pytest."""

    def __init__(self):
        self.items, self.passed = {}, set()

    def pytest_collection_modifyitems(self, items):
        for item in items:
            info = item._fixtureinfo
            spec = getattr(item, "callspec", None)
            indices = dict(spec.indices) if spec else {}
            # With two `parametrize`, pytest counts the tests here and not the values.
            for mark in item.iter_markers("parametrize"):
                names, values, *_ = [*mark.args, *(mark.kwargs[name] for name in ("argnames", "argvalues") if name in mark.kwargs)]
                names = [name.strip() for name in names.split(",")] if isinstance(names, str) else list(names)
                for place, value in enumerate(values if isinstance(values, (list, tuple)) else ()):
                    parts = value.values if hasattr(value, "marks") else [value] if len(names) == 1 else value
                    if all(spec.params.get(name) is part for name, part in zip(names, parts)):
                        indices[names[0]] = place
            # What the test asks for, and what these fixtures ask for.
            asked, names = set(), list(info.argnames)
            while names:
                name = names.pop()
                if name not in asked and name in info.name2fixturedefs:
                    asked.add(name)
                    names += info.name2fixturedefs[name][-1].argnames
            fixtures = []
            for name in item.fixturenames:
                if name in OWN or name not in info.name2fixturedefs:
                    continue
                found = info.name2fixturedefs[name][-1]
                function = getattr(found.func, "__wrapped__", found.func)
                if not hasattr(function, "__code__") or type(found).__name__ == "PseudoFixtureDef":
                    continue
                file = pathlib.Path(function.__code__.co_filename)
                if not file.is_relative_to(HERMES):
                    continue
                if name not in asked | AUTOMATIC and file != item.path:
                    continue
                file = str(file.relative_to(HERMES))
                fixtures.append({"name": name, "file": file, "path": function.__qualname__, "args": list(found.argnames),
                                 "index": indices.get(name)})
            # A fixture that another one uses comes first.
            known, ordered = {one["name"]: one for one in fixtures}, []

            def put(one):
                for name in one["args"]:
                    if name != one["name"] and name in known:
                        put(known[name])
                if one not in ordered:
                    ordered.append(one)

            for one in fixtures:
                put(one)
            self.items[item.nodeid] = {
                "name": item.nodeid, "file": str(item.path.relative_to(HERMES)), "class": item.cls and item.cls.__name__,
                "function": item.originalname, "args": list(info.argnames), "fixtures": ordered, "indices": indices,
                "marks": sorted({mark.name for mark in item.iter_markers()}),
            }

    def pytest_runtest_logreport(self, report):
        if report.when == "call" and report.passed:
            self.passed.add(report.nodeid)

    def pytest_unconfigure(self):
        out = [item for name, item in self.items.items() if name in self.passed]
        pathlib.Path(os.environ[OUT]).write_text(json.dumps([len(self.items), out]))


def pytest_configure(config):
    config.pluginmanager.register(Recorder(), "hermes_tests_recorder")


def record(files):
    with tempfile.TemporaryDirectory(prefix="hkt.") as home:
        os.mkdir(f"{home}/t")
        environment = {"PATH": f"{KIT}/venv/bin:/usr/local/bin:/usr/bin:/bin", "HOME": home, "TMPDIR": f"{home}/t", "TZ": "UTC",
                       "LANG": "C.UTF-8", "PYTHONHASHSEED": "0", OUT: f"{home}/out", "PYTHONPATH": str(KIT)}
        done = subprocess.run([sys.executable, "-m", "pytest", *files, "-q", "--tb=no", "-p", "no:cacheprovider", "-p", "hermes_tests",
                               f"--basetemp={home}/p"], cwd=HERMES, env=environment, capture_output=True, text=True, check=False)
        try:
            return json.loads(pathlib.Path(f"{home}/out").read_text())
        except FileNotFoundError:
            sys.exit(done.stdout + done.stderr)


def tree(node):
    if isinstance(node, ast.Constant):
        kind = type(node.value).__name__
        value = node.value.hex() if kind == "bytes" else str(node.value) if kind in ("int", "float") else node.value
        return {"_": "Constant", "kind": kind, "value": None if kind == "ellipsis" else value}
    if isinstance(node, ast.AST):
        fields = {name: tree(value) for name, value in ast.iter_fields(node) if name not in ("ctx", "type_comment", "returns", "annotation", "type_params")}
        fields["_"] = type(node).__name__
        if isinstance(node, ast.stmt):
            fields["line"] = node.lineno
        if getattr(node, "is_keep", False):
            fields["_"] = "Keep"
        if isinstance(node, ast.Assert):
            fields["text"] = ast.unparse(node.test)
        return fields
    if isinstance(node, list):
        return [tree(item) for item in node]
    return node


def is_fixture(node):
    return any("fixture" in ast.unparse(one) for one in node.decorator_list)


class Keep(ast.NodeTransformer):
    """The `yield` of a fixture ends it. What comes after it only cleans up, and the runner does that itself."""

    def visit_FunctionDef(self, node):
        if is_fixture(node):
            node.body = [Yield().visit(line) for line in node.body]
        node.decorator_list = [one for one in node.decorator_list if "pytest" not in ast.unparse(one)]
        return node

    visit_AsyncFunctionDef = visit_FunctionDef


class Yield(ast.NodeTransformer):
    def visit_FunctionDef(self, node):
        return node

    visit_AsyncFunctionDef = visit_FunctionDef

    def visit_Expr(self, node):
        if isinstance(node.value, ast.Yield):
            line = ast.copy_location(ast.Return(node.value.value), node)
            line.is_keep = True
            return line
        return node


def parameters(source, item):
    """The values of `pytest.mark.parametrize` for this test: the expression and its place."""
    out = []
    function = None
    for node in ast.walk(source):
        if isinstance(node, ast.ClassDef) and node.name == item["class"]:
            function = next((one for one in node.body if getattr(one, "name", None) == item["function"]), None)
            decorators = function.decorator_list + node.decorator_list if function else []
        elif not item["class"] and isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name == item["function"]:
            function, decorators = node, node.decorator_list
    for one in decorators:
        if isinstance(one, ast.Call) and ast.unparse(one.func) == "pytest.mark.parametrize":
            names = ast.literal_eval(one.args[0])
            is_one = isinstance(names, str) and "," not in names
            names = [name.strip() for name in names.split(",")] if isinstance(names, str) else list(names)
            out.append({"names": names, "is_one": is_one, "values": tree(one.args[1]), "index": item["indices"][names[0]]})
    return out


def fixture_values(source, fixture):
    """The expression of `@pytest.fixture(params=...)`."""
    for node in ast.walk(source):
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name == fixture["path"].rpartition(".")[2]:
            for one in node.decorator_list:
                if isinstance(one, ast.Call):
                    for keyword in one.keywords:
                        if keyword.arg == "params":
                            return tree(keyword.value)
    return None


def main():
    count, items = record(sys.argv[1:])
    sources, wanted = {}, [item["file"] for item in items] + [one["file"] for item in items for one in item["fixtures"]]
    while wanted:
        file = wanted.pop()
        if file in sources:
            continue
        sources[file] = source = ast.parse((HERMES / file).read_text())
        for node in ast.walk(source) if not file.endswith("conftest.py") else ():
            modules = [node.module, *(f"{node.module}.{name.name}" for name in node.names)] if isinstance(node, ast.ImportFrom) and node.module \
                else [name.name for name in node.names] if isinstance(node, ast.Import) else []
            for module in modules:
                place = module.replace(".", "/")
                if module.startswith("tests"):
                    wanted += [name for name in (f"{place}.py", f"{place}/__init__.py") if (HERMES / name).is_file()]
    for item in items:
        item["parameters"] = parameters(sources[item["file"]], item)
        for one in item["fixtures"]:
            if one["index"] is not None:
                one["values"] = fixture_values(sources[one["file"]], one)
    files = {}
    for file, source in sources.items():
        source = Keep().visit(source)
        files[file] = tree(source.body)
    json.dump({"files": files, "tests": items}, sys.stdout, ensure_ascii=False, separators=(",", ":"))
    print(f"{len(items)} of {count} tests pass in Hermes", file=sys.stderr)


if __name__ == "__main__":
    main()
