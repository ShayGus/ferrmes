"""Finds the Python definitions of Hermes that a test reads: constants, records, enums and error classes.

Some tests call no function of Hermes. They judge its definitions, for example that a list of states is complete.
Rust has to have the same definitions, so `hkit_pytest.py` asks Rust for each one that such a test reads.
"""
import ast
import functools
import inspect
import sys
from importlib.util import resolve_name

from hkit_source import ROOT, source_path

TESTS = ROOT + "tests/"


def read_by(item):
    """The name (`module:definition`) and the value of each definition, from the source of the test and its fixtures."""
    functions, names = [item.function], list(item._fixtureinfo.argnames)
    for name in names:
        for fixture in item._fixtureinfo.name2fixturedefs.get(name, [])[-1:]:
            functions.append(fixture.func)
            names += [other for other in fixture.argnames if other not in names]
    seen, found = set(), {}
    for function in functions:
        function = inspect.unwrap(getattr(function, "__func__", function))
        if source_path(function.__code__.co_filename).startswith(TESTS):
            _follow(function.__module__, function.__qualname__, seen, found)
    return found


def _follow(module, path, seen, found):
    """`path` is a function, a class or a variable of a test file. Also looks at what it uses in the test files."""
    if (module, path) in seen:
        return
    seen.add((module, path))
    package = sys.modules[module].__package__
    source = _source(sys.modules[module].__file__, package)
    owner = path.rpartition(".")[0]
    node = source.get(path)
    if node is None:
        return
    imports = {**source["imports"], **_imports(node, package)}
    for part in ast.walk(node):
        chain = _chain(part)
        if chain and chain[0] == "self" and owner:
            _follow(module, f"{owner}.{chain[1]}" if chain[1:] else owner, seen, found)
        elif chain and chain[0] in imports:
            _add([*imports[chain[0]], *chain[1:]], seen, found)
        elif chain:
            _follow(module, chain[0], seen, found)


def _add(names, seen, found):
    for end in range(len(names) - 1, 0, -1):
        module = ".".join(names[:end])
        if module not in sys.modules:
            continue
        value = getattr(sys.modules[module], names[end], None)
        file = source_path(getattr(sys.modules[module], "__file__", None) or "")
        if inspect.ismodule(value) or not file.startswith(ROOT):
            return
        if file.startswith(TESTS):
            _follow(module, names[end], seen, found)
        elif inspect.isclass(value) or inspect.isfunction(value):
            if source_path(sys.modules[value.__module__].__file__ or "").startswith(ROOT):
                found[f"{value.__module__}:{value.__qualname__}"] = value
        else:
            found[f"{module}:{names[end]}"] = value
        return


@functools.cache
def _source(path, package):
    """The top-level definitions of a file and the parts of its classes by name, and the names that it imports."""
    with open(path) as file:
        tree = ast.parse(file.read())
    found = {"imports": _imports(ast.Module([n for n in tree.body if not hasattr(n, "name")], []), package)}

    def add(nodes, before):
        for node in nodes:
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                found[before + node.name] = node
                add(node.body if isinstance(node, ast.ClassDef) else [], f"{before}{node.name}.")
            elif isinstance(node, (ast.Assign, ast.AnnAssign)):
                for target in getattr(node, "targets", None) or [node.target]:
                    found.update({before + n.id: node for n in ast.walk(target) if isinstance(n, ast.Name)})
    add(tree.body, "")
    return found


def _imports(node, package):
    names = {}
    for part in ast.walk(node):
        if isinstance(part, ast.ImportFrom):
            source = resolve_name("." * part.level + (part.module or ""), package).split(".")
            names.update({a.asname or a.name: [*source, a.name] for a in part.names})
        elif isinstance(part, ast.Import):
            names.update({a.asname or a.name.split(".")[0]: a.name.split(".")[:None if a.asname else 1] for a in part.names})
    return names


def _chain(node):
    """["a", "b", "c"] for the expression `a.b.c`."""
    names = []
    while isinstance(node, ast.Attribute):
        names.insert(0, node.attr)
        node = node.value
    return [node.id, *names] if isinstance(node, ast.Name) else []
