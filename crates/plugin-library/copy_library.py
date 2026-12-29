#!/usr/bin/env python3
"""Copies the code that plugins use from Hermes v1.0.8 into `library/`.

    copy_library.py HERMES            writes library/ and library.sha256
    copy_library.py HERMES --check    makes the same files in memory, and compares

HERMES is a checkout of the tag v1.0.8. The script only reads it. It needs Python 3.14 and no packages.

A name is copied only when all code behind it is copied too. Code of Hermes often answers with a default value after an
error, so a copied function above a missing part could give a wrong answer without an error. Such a name stays out, and
`library/names.json` says which name it waits for. When a later task adds that name in `own/`, the next run copies all
names that waited only for it. It also copies the names that ferrmes itself takes from Hermes: those that `own/` and the
loader in `../plugins/src` import with `from ... import`.

The script cannot see everything in a source text: a value that changes in memory, a module that is loaded by a
computed name, a line that does something when the module is imported. It stops at each such place until
`decisions.toml` has an answer with a reason.
"""

import argparse
import ast
import hashlib
import json
import re
import sys
import tomllib
from collections import defaultdict
from collections.abc import Iterable, Iterator
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, field
from functools import cached_property
from pathlib import Path

CRATE = Path(__file__).resolve().parent
LIBRARY = CRATE / "library"
CHECKSUMS = CRATE / "library.sha256"
LOADER = CRATE.parent / "plugins/src"
VERSION = "1.0.8"
HEADER = """\
# Copied from Hermes Agent v{version}, file {path}.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""
HEADER_EMPTY = "# This folder is a package of Hermes without a file of its own. copy_library.py made this file.\n"
FOOTER = '\n__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name\n'
# In place of the part that runs only when Python starts the file as a program, as in `python -m pm.cli`.
PROGRAM = """\
if __name__ == "__main__":
    raise __import__("ferrmes_library").MissingName("the program {module}")"""
# Folders of the checkout that hold no code of the installed program.
NOT_INSTALLED = frozenset(
    "tests website apps ui-tui evals scripts plugin-catalog web docs optional-skills skills tests-js nix docker "
    "contributors node_modules".split()
)
# Calls that give a value which nothing changes later.
FIXED_CALLS = re.compile(
    r"(.*\.)?(bool|bytes\.fromhex|cast|compile|dedent|Decimal|dict\.fromkeys|environ\.get|find_spec|float|format|"
    r"frozenset|fromhex|get|getenv|getLogger|getattr|int|ip_network|IPv4Network|IPv6Network|join|keys|len|Literal|lower|"
    r"maketrans|MappingProxyType|max|min|namedtuple|NewType|object|ParamSpec|Path|range|replace|resolve|sorted|"
    r"split|str|strip|sum|timedelta|tuple|TypeVar|TypedDict|union|with_suffix|itemgetter|attrgetter|lstrip|rstrip|"
    r"encode|decode|escape|isinstance|hasattr|dict|list|set|zip|enumerate|items|values|any|all|ZoneInfo|repr|chr|ord|"
    r"casefold|upper|index|map|PurePosixPath|ip_address|"
    r"startswith|endswith|removeprefix|removesuffix|sep|splitlines|expanduser|basename|dirname|abspath|system|machine)"
)
CHANGING_CALLS = frozenset(
    "add acquire append appendleft arm cache_clear clear discard extend insert move_to_end pop popitem popleft put "
    "put_nowait register release remove reset set set_result setdefault sort unregister update".split()
)
LOADERS = frozenset("import_module __import__ find_spec spec_from_file_location module_from_spec iter_modules "
                    "walk_packages reload".split())

# Python inside ferrmes has other values here than the Python that runs Hermes.
OF_THE_PROCESS = frozenset(["sys.argv", "sys.executable", "sys.modules"])

type Name = tuple[str, str | None]  # the module and the name in it; without a name it is the module itself


@dataclass
class Statement:
    """One statement at the top level of a module."""

    first: int
    last: int
    kind: str  # docstring, note, future, types, import, definition, value, effect or program
    binds: set[str] = field(default_factory=set)
    uses: set[Name] = field(default_factory=set)
    calls: set[Name] = field(default_factory=set)
    dots: set[str] = field(default_factory=set)  # such as `send` in `adapter.send` and in `getattr(adapter, "send")`
    changes: set[Name] = field(default_factory=set)
    called: str = ""  # the call that makes the value, unless its answer never changes
    questions: set[str] = field(default_factory=set)
    star: list[str] | None = None  # the names in __all__
    deletes: bool = False
    loads: list[tuple[str, str]] = field(default_factory=list)  # for an import: each name, and the module it loads
    members: dict[str, list["Statement"]] = field(default_factory=dict)  # for a split class: its functions and values


@dataclass
class Module:
    name: str
    path: str
    is_package: bool
    lines: list[str]
    statements: list[Statement]
    imports: dict[str, Name]  # the names that an import at the top level makes, with what they stand for

    @cached_property
    def binds(self) -> dict[str, list[int]]:
        result = defaultdict(list)
        for index, statement in enumerate(self.statements):
            for name in statement.binds:
                result[name].append(index)
        return dict(result)


def name_of(text: str) -> Name:
    module, _, name = text.partition(":")
    return module, name or None


# ---------------------------------------------------------------------------------------------------------------------
# Reading Hermes


def module_files(hermes: Path) -> Iterator[tuple[str, Path]]:
    for path in sorted(hermes.rglob("*.py")):
        parts = path.relative_to(hermes).with_suffix("").parts
        if parts[0] in NOT_INSTALLED or parts[0].startswith(".") or "tests" in parts or "node_modules" in parts:
            continue
        if parts == ("setup",) or parts[-1] == "conftest" or not all(part.isidentifier() for part in parts):
            continue
        yield ".".join(parts[:-1] if parts[-1] == "__init__" else parts), path


class ModuleReader:
    """Reads one file, and finds for each statement what it makes, uses and changes."""

    def __init__(self, name: str, path: Path, hermes: Path, modules: frozenset[str], split: frozenset[Name]):
        self.name, self.modules, self.split = name, modules, split
        self.package = name if path.name == "__init__.py" else name.rpartition(".")[0]
        source = path.read_text(encoding="utf-8")
        self.tree = ast.parse(source)
        self.imports: dict[str, Name] = {}
        self.module = Module(name, str(path.relative_to(hermes)), path.name == "__init__.py", source.split("\n"), [],
                             self.imports)

    def read(self) -> Module:
        for number, node in enumerate(self.tree.body):
            self.module.statements.append(self.outline(node, number))
        self.names = {name for statement in self.module.statements for name in statement.binds}
        self.module_getters = {
            node.name: target for node in self.tree.body if (target := self.returned_module(node)) is not None
        }
        for node, statement in zip(self.tree.body, self.module.statements, strict=True):
            if statement.kind in ("definition", "value", "effect", "program"):
                self.study(node, statement)
            elif statement.kind == "import":
                statement.uses |= {(full, None) for _, _, full in self.imported(node) if full in self.modules}
        return self.module

    def imported(self, node: ast.Import | ast.ImportFrom) -> list[tuple[str, Name, str]]:
        """For each name of an import: the name here, what it stands for, and the module that is loaded."""
        if isinstance(node, ast.Import):
            return [(alias.asname or alias.name.partition(".")[0],
                     (alias.name if alias.asname else alias.name.partition(".")[0], None), alias.name)
                    for alias in node.names]
        base = node.module or ""
        if node.level:
            parts = self.package.split(".") if self.package else []
            parts = parts[: len(parts) - node.level + 1]
            base = ".".join([*parts, node.module] if node.module else parts)
        result = []
        for alias in node.names:
            inner = f"{base}.{alias.name}"
            if inner in self.modules:
                result.append((alias.asname or alias.name, (inner, None), inner))
            else:
                result.append((alias.asname or alias.name, (base, alias.name), base))
        return result

    def outline(self, node: ast.stmt, number: int) -> Statement:
        first = min([node.lineno, *(item.lineno for item in getattr(node, "decorator_list", []))])
        statement = Statement(first, node.end_lineno or node.lineno, "effect")
        if isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant):
            statement.kind = "docstring" if number == 0 else "note"
        elif isinstance(node, ast.ImportFrom) and node.module == "__future__":
            statement.kind = "future"
        elif isinstance(node, ast.If) and ast.unparse(node.test) == "__name__ == '__main__'":
            statement.kind = "program"
        elif isinstance(node, ast.If) and any(
            "TYPE_CHECKING" in (getattr(part, "id", ""), getattr(part, "attr", "")) for part in ast.walk(node.test)
        ):
            # The part under `else` runs: it stands for the name when the program runs.
            statement.kind = "value" if node.orelse else "types"
            for part in node.orelse:
                self.collect_binds(part, statement.binds)
        elif isinstance(node, ast.Import | ast.ImportFrom):
            statement.kind = "import"
            for name, target, full in self.imported(node):
                if name == "*":
                    raise SystemExit(f"{self.name}: the script cannot follow an import of all names")
                statement.binds.add(name)
                statement.loads.append((name, full))
                self.imports[name] = target
        elif isinstance(node, ast.FunctionDef | ast.AsyncFunctionDef | ast.ClassDef):
            statement.kind = "definition"
            statement.binds.add(node.name)
        else:
            self.collect_binds(node, statement.binds)
            statement.deletes = isinstance(node, ast.Delete)
            if statement.binds or isinstance(node, ast.Assign | ast.AugAssign | ast.Delete):
                statement.kind = "value"
        return statement

    def collect_binds(self, node: ast.AST, binds: set[str]) -> None:
        """The names that a statement makes in the module, without the names inside of its functions."""
        if isinstance(node, ast.FunctionDef | ast.AsyncFunctionDef | ast.ClassDef):
            binds.add(node.name)
        elif isinstance(node, ast.Lambda | ast.ListComp | ast.SetComp | ast.DictComp | ast.GeneratorExp):
            binds |= {part.target.id for part in ast.walk(node) if isinstance(part, ast.NamedExpr)}
        elif isinstance(node, ast.Import | ast.ImportFrom):
            for name, target, _ in self.imported(node):
                binds.add(name)
                self.imports.setdefault(name, target)
        else:
            if isinstance(node, ast.Name) and isinstance(node.ctx, ast.Store | ast.Del):
                binds.add(node.id)
            for child in ast.iter_child_nodes(node):
                self.collect_binds(child, binds)

    def returned_module(self, node: ast.stmt) -> str | None:
        """The module that a function without parameters gives back, such as `def _gw(): from x import y; return y`."""
        if not isinstance(node, ast.FunctionDef) or node.args.args or node.args.kwonlyargs:
            return None
        local = {name: target[0] for part in ast.walk(node) if isinstance(part, ast.Import | ast.ImportFrom)
                 for name, target, _ in self.imported(part) if target[1] is None and target[0] in self.modules}
        found = {local.get(part.value.id) for part in ast.walk(node)
                 if isinstance(part, ast.Return) and isinstance(part.value, ast.Name)}
        return found.pop() if len(found) == 1 else None

    def study(self, node: ast.stmt, statement: Statement) -> None:
        if isinstance(node, ast.If) and "TYPE_CHECKING" in ast.unparse(node.test):
            node = ast.If(node.test, [], node.orelse)
        if isinstance(node, ast.ClassDef) and (self.name, node.name) in self.split:
            node = self.study_members(node, statement)
        StatementStudy(self, node, statement).run()

    def study_members(self, node: ast.ClassDef, statement: Statement) -> ast.ClassDef:
        """Studies each function and each plain value of a class alone, and gives back the class without them."""
        rest = []
        for number, part in enumerate(node.body, 1):
            match part:
                case ast.FunctionDef(name=name) | ast.AsyncFunctionDef(name=name) \
                        | ast.Assign(targets=[ast.Name(id=name)]):
                    member = self.outline(part, number)
                    StatementStudy(self, ast.ClassDef(node.name, [], [], [part], [], []), member).run()
                    # These run in the body of the class, where another member has no dot before its name.
                    early = [part.value] if isinstance(part, ast.Assign) else part.decorator_list
                    member.dots |= {inner.id for top in early for inner in ast.walk(top) if isinstance(inner, ast.Name)}
                    statement.members.setdefault(name, []).append(member)
                    statement.changes |= member.changes
                case _:
                    rest.append(part)
        return ast.ClassDef(node.name, node.bases, node.keywords, rest, node.decorator_list, node.type_params)


def calls_in(node: ast.AST) -> Iterator[ast.Call]:
    """The calls that a statement makes when it runs, without those in the functions that it defines."""
    if isinstance(node, ast.Call):
        yield node
    for child in ast.iter_child_nodes(node):
        if not isinstance(child, ast.FunctionDef | ast.AsyncFunctionDef | ast.ClassDef | ast.Lambda):
            yield from calls_in(child)


class StatementStudy:
    def __init__(self, reader: ModuleReader, node: ast.stmt, statement: Statement):
        self.reader, self.node, self.statement = reader, node, statement
        self.local: dict[str, list[Name]] = defaultdict(list)
        self.explained: set[int] = set()  # parts of the tree that need no second look

    def run(self) -> None:
        reader, statement = self.reader, self.statement
        parts = list(ast.walk(self.node))
        in_function = isinstance(self.node, ast.FunctionDef | ast.AsyncFunctionDef | ast.ClassDef)
        for part in parts:
            if isinstance(part, ast.Import | ast.ImportFrom):
                for name, target, full in reader.imported(part):
                    if reader.imports.get(name) != target:
                        self.local[name].append(target)
                    if full in reader.modules:
                        statement.uses |= {target, (full, None)}
            match getattr(part, "body", None):
                case [ast.Expr(value=ast.Constant() as docstring), *_]:
                    self.explained.add(id(docstring))
        shared = {name for part in parts if isinstance(part, ast.Global) for name in part.names}
        for part in parts:
            match part:
                case ast.Assign(targets=[ast.Name(id=name)], value=ast.Call() as value) \
                        | ast.NamedExpr(target=ast.Name(id=name), value=ast.Call() as value) \
                        if (module := self.module_of(value)) is not None:
                    self.local[name].append((module, None))
                    self.explained |= {id(inner) for inner in ast.walk(value)}
                    statement.uses.add((module, None))
        for part in parts:
            match part:
                case ast.Attribute():
                    statement.dots.add(part.attr)
                    self.attribute(part)
                case ast.Call():
                    statement.calls |= self.targets_of(part.func)
                    self.call(part)
                case ast.Compare(ops=[ast.Is() | ast.IsNot()], comparators=[ast.Constant(value=None)]):
                    self.explained.add(id(part.left))
        if (target := reader.module_getters.get(getattr(self.node, "name", ""))) is not None:
            self.explained |= {id(part.value) for part in parts if isinstance(part, ast.Return)}
            statement.uses.add((target, None))
        for part in parts:
            match part:
                case ast.Name():
                    self.name(part, shared)
                case ast.Call(func=ast.Name()) if id(part) not in self.explained and (module := self.module_of(part)):
                    statement.questions.add(f"the module {module} as a value")
                case ast.Constant(value=str(text)) if id(part) not in self.explained:
                    if "." in text and text in reader.modules:
                        statement.questions.add(f"the text {text!r}")
                case ast.Subscript(ctx=ast.Store() | ast.Del()) | ast.Attribute(ctx=ast.Store() | ast.Del()):
                    self.changed(part.value)
        value = getattr(self.node, "value", None)
        if not in_function:
            for call in calls_in(self.node):
                called = ast.unparse(call.func)
                if not FIXED_CALLS.fullmatch(called) and called not in statement.binds:
                    statement.called = called[:60]
        if statement.binds == {"__all__"} and value is not None:
            try:
                statement.star = list(ast.literal_eval(value))
            except (ValueError, TypeError):
                statement.star = None

    def targets_of(self, node: ast.expr) -> set[Name]:
        """The names of Hermes that an expression can stand for."""
        reader = self.reader
        match node:
            case ast.Name(id=name) if name in self.local:
                return set(self.local[name])
            case ast.Name(id=name) if name in reader.names:
                return {(reader.name, name)}
            case ast.Attribute(value=value, attr=attr) if (module := self.module_of(value)) is not None:
                return {(module, attr)}
        return set()

    def module_of(self, node: ast.AST) -> str | None:
        """The module of Hermes that an expression stands for."""
        reader = self.reader
        match node:
            case ast.Name(id=name):
                targets = self.local.get(name) or ([reader.imports[name]] if name in reader.imports else [])
                return next((module for module, inner in targets if inner is None and module in reader.modules), None)
            case ast.Attribute(value=value, attr=attr):
                base = self.module_of(value)
                return f"{base}.{attr}" if base and f"{base}.{attr}" in reader.modules else None
            case ast.Call(func=ast.Name(id=name), args=[]) if name in reader.module_getters:
                return reader.module_getters[name]
            case ast.Call(func=func, args=[ast.Constant(value=str(text)), *_]) if text in reader.modules \
                    and ast.unparse(func).rpartition(".")[2] in ("import_module", "__import__"):
                return text
        return None

    def attribute(self, node: ast.Attribute) -> None:
        module = self.module_of(node.value)
        if module is not None:
            self.explained |= {id(part) for part in ast.walk(node.value)}
            if node.attr.startswith("__") and node.attr != "__version__":
                self.statement.questions.add(f"{module}.{node.attr}")
            elif self.module_of(node) is None:
                self.statement.uses.add((module, node.attr))
                if not isinstance(node.ctx, ast.Load):
                    self.statement.changes.add((module, node.attr))
        if node.attr in ("__file__", "__path__", "__spec__", "__globals__"):
            self.statement.questions.add(node.attr)
        if (text := ast.unparse(node)) in OF_THE_PROCESS:
            self.statement.questions.add(text)

    def call(self, node: ast.Call) -> None:
        name = ast.unparse(node.func).rpartition(".")[2] if not isinstance(node.func, ast.Call) else ""
        first = node.args[0] if node.args else None
        if name == "getLogger" and first is not None:
            self.explained.add(id(first))
        elif name in ("getattr", "hasattr") and len(node.args) > 1 and isinstance(node.args[1], ast.Constant):
            self.statement.dots.add(node.args[1].value)
            if (module := self.module_of(first)) is not None:
                self.explained |= {id(part) for part in ast.walk(first)}
                self.statement.uses.add((module, node.args[1].value))
        elif name in LOADERS:
            if isinstance(first, ast.Constant) and isinstance(first.value, str):
                if first.value in self.reader.modules:
                    self.explained.add(id(first))
                    self.statement.uses.add((first.value, None))
                    if id(node) not in self.explained:
                        self.statement.questions.add(f"the module {first.value}")
            else:
                self.statement.questions.add(f"{name}() with a computed name")
        elif name in CHANGING_CALLS and isinstance(node.func, ast.Attribute):
            self.changed(node.func.value)

    def changed(self, node: ast.expr) -> None:
        reader = self.reader
        while isinstance(node, ast.Subscript):
            node = node.value
        match node:
            case ast.Name(id=name) if name in self.local:
                self.statement.changes |= {target for target in self.local[name] if target[1] is not None}
            case ast.Name(id=name) if name in reader.imports:
                if reader.imports[name][1] is not None:
                    self.statement.changes.add(reader.imports[name])
            case ast.Name(id=name) if name in reader.names:
                self.statement.changes.add((reader.name, name))
            case ast.Attribute(value=value, attr=attr) if (module := self.module_of(value)) is not None:
                self.statement.changes.add((module, attr))
            case ast.Attribute(value=ast.Name(id="cls"), attr=attr) if isinstance(self.node, ast.ClassDef):
                self.statement.questions.add(f"the value {attr} of the class changes")

    def name(self, node: ast.Name, shared: set[str]) -> None:
        reader, statement, name = self.reader, self.statement, node.id
        stored = not isinstance(node.ctx, ast.Load)
        if name in ("__file__", "__path__", "__spec__", "__loader__", "globals"):
            statement.questions.add(name)
        if stored and name in shared:
            statement.changes.add((reader.name, name))
            statement.uses.add((reader.name, name))
        if name in reader.names and not (stored and name in statement.binds):
            statement.uses.add((reader.name, name))
        if id(node) not in self.explained and not stored and (module := self.module_of(node)) is not None:
            statement.questions.add(f"the module {module} as a value")


def read_file(arguments: tuple[str, Path, Path, frozenset[str], frozenset[Name]]) -> Module:
    return ModuleReader(*arguments).read()


def read_hermes(hermes: Path, split: frozenset[Name]) -> tuple[dict[str, Module], frozenset[str]]:
    files = list(module_files(hermes))
    # A folder without __init__.py is a package too.
    names = frozenset(".".join(name.split(".")[:count]) for name, _ in files for count in range(1, name.count(".") + 2))
    with ProcessPoolExecutor() as pool:
        read = pool.map(read_file, [(name, path, hermes, names, split) for name, path in files], chunksize=40)
        return {module.name: module for module in read}, names


# ---------------------------------------------------------------------------------------------------------------------
# Decisions


class Decisions:
    def __init__(self, path: Path):
        data = tomllib.loads(path.read_text(encoding="utf-8"))
        self.live = self.answers(data["live"])
        self.same = self.answers(data["same"])
        self.needs = {entry["name"]: entry["names"] for entry in data["needs"]}
        self.keep = self.answers(data["keep"])
        self.skip = self.answers(data["skip"])
        self.split = frozenset(name_of(text) for text in self.answers(data["split"]))
        self.shared = data["shared"]
        self.lazy = data["lazy"]
        self.at_import = [name_of(text) for text in data["at_import"]["names"].split()]
        self.data = data["data"]["files"].split()
        self.used: set[str] = set()

    @staticmethod
    def answers(entries: list[dict]) -> dict[str, str]:
        result = {}
        for entry in entries:
            if not entry["reason"]:
                raise SystemExit(f"no reason for {entry['names']}")
            for name in entry["names"].split():
                if name in result:
                    raise SystemExit(f"decisions.toml names {name} two times")
                result[name] = entry["reason"]
        return result

    def unused(self) -> list[str]:
        """Answers to questions that the script does not ask."""
        return sorted((self.live.keys() | self.same.keys() | self.keep.keys() | self.skip.keys()) - self.used)

    def is_live(self, name: Name) -> bool:
        module, inner = name
        if self.is_same(module, [inner or ""]):
            return False
        for key in (f"{module}:{inner}", f"{module}:*"):
            if key in self.live:
                self.used.add(key)
                return True
        # `package.*` is a package with all modules in it.
        parts = module.split(".")
        for count in range(1, len(parts) + 1):
            key = ".".join(parts[:count]) + ".*"
            if key in self.live:
                self.used.add(key)
                return True
        return False

    def is_same(self, module: str, names: Iterable[str]) -> bool:
        found = {f"{module}:{name}" for name in names} & self.same.keys()
        self.used |= found
        return bool(found)


# ---------------------------------------------------------------------------------------------------------------------
# Choosing


class Library:
    """Chooses what is copied, and writes the files."""

    def __init__(self, hermes: Path):
        self.hermes = hermes
        self.decisions = Decisions(CRATE / "decisions.toml")
        self.modules, self.module_names = read_hermes(hermes, self.decisions.split)
        self.moves = self.read_moves()
        self.own = self.read_own()
        self.lazy = self.read_lazy()
        self.made_at_runtime = {tuple(line.split(":")) for line in read_lines(CRATE / "runtime_names.txt")}
        self.loaded = frozenset(read_lines(CRATE / "loaded_modules.txt"))
        self.changed_by: dict[Name, set[tuple[str, int]]] = defaultdict(set)
        self.filled_by: dict[Name, set[int]] = defaultdict(set)
        for module in self.modules.values():
            for index, statement in enumerate(module.statements):
                for name in statement.changes:
                    owner = self.owner(name)
                    if owner[0] == module.name and statement.kind != "definition":
                        self.filled_by[owner].add(index)  # it runs one time, at the import
                    else:
                        self.changed_by[owner].add((module.name, index))
        self.waits_for: dict[Name, Name] = {}
        self.problems: list[str] = []
        self.wanted = self.read_wanted()
        self.for_ferrmes = self.read_for_ferrmes()
        self.copied = self.choose()

    def literal(self, module: str, name: str) -> object:
        """The value of a table that is written out in the source."""
        source = self.modules[module]
        statement = source.statements[source.binds[name][0]]
        node = ast.parse("\n".join(source.lines[statement.first - 1 : statement.last])).body[0]
        return table_value(node.value)

    def read_moves(self) -> dict[str, str]:
        """The old names of modules that Hermes still accepts."""
        return self.literal("hermes_agent.compat.moves", "MOVES")

    def read_own(self) -> dict[str, tuple[str, set[str]]]:
        result = {}
        for path in sorted((CRATE / "own").rglob("*.py")):
            parts = path.relative_to(CRATE / "own").with_suffix("").parts
            name = ".".join(parts[:-1] if parts[-1] == "__init__" else parts)
            source = path.read_text(encoding="utf-8")
            if name == "ferrmes_library":
                continue
            binds: set[str] = set()
            for node in ast.parse(source).body:
                for part in ast.walk(node) if isinstance(node, ast.Assign | ast.AnnAssign) else [node]:
                    if isinstance(part, ast.FunctionDef | ast.AsyncFunctionDef | ast.ClassDef):
                        binds.add(part.name)
                    elif isinstance(part, ast.Name) and isinstance(part.ctx, ast.Store):
                        binds.add(part.id)
            result[name] = (source, binds)
        return result

    def read_lazy(self) -> dict[Name, Name | None]:
        """The names that a module gives through its own `__getattr__`, with the place where they are defined."""
        result = {}
        for entry in self.decisions.lazy:
            module, prefix = entry["module"], entry.get("prefix", "")
            table = self.literal(module, entry["table"]) if "table" in entry else entry["names"].split()
            pairs = list(table.items()) if isinstance(table, dict) else [(name, entry.get("home")) for name in table]
            for key, value in pairs:
                if "values_of_the_module" in entry or value is None:
                    result[module, key] = None
                elif isinstance(value, tuple):
                    result |= {(module, name): (prefix + key, name) for name in value}
                else:
                    result[module, key] = (prefix + value.removeprefix("."), key)
        return result

    def owner(self, name: Name) -> Name:
        """The place where a name is defined: follows the imports from module to module."""
        seen = set()
        while name not in seen:
            seen.add(name)
            module, inner = name
            module = self.current(module)
            if inner is None or module not in self.modules:
                break
            source = self.modules[module]
            target = self.lazy.get((module, inner)) or source.imports.get(inner)
            if target is None or self.current(target[0]) not in self.module_names:
                break
            name = target
        return name

    def current(self, module: str) -> str:
        """The current name of a module that has moved."""
        parts = module.split(".")
        for count in range(len(parts), 0, -1):
            head = ".".join(parts[:count])
            if head in self.moves:
                return ".".join([self.moves[head], *parts[count:]])
        return module

    def exists(self, name: Name) -> bool:
        module, inner = name
        if inner is None:
            return module in self.module_names
        if module in self.own and inner in self.own[module][1]:
            return True
        return module in self.modules and (inner in self.modules[module].binds or name in self.lazy
                                           or name in self.made_at_runtime or bool(self.member(name)))

    def split_class(self, name: Name) -> Statement:
        """The statement of a split class."""
        source = self.modules[name[0]]
        return source.statements[source.binds[name[1]][-1]]

    def member(self, name: Name) -> list[Statement]:
        """The statements of a member of a split class, such as `gateway.config:Platform._missing_`."""
        inner, _, member = (name[1] or "").partition(".")
        cls = (name[0], inner)
        return self.split_class(cls).members.get(member, []) if cls in self.decisions.split else []

    def read_wanted(self) -> dict[str, Name]:
        """The names of the public API of Hermes, and the names that the plugins of its catalog use."""
        names = set(read_lines(CRATE / "catalog_names.txt"))
        entries = json.loads((self.hermes / "hermes_cli/data/plugin_api.json").read_text(encoding="utf-8"))
        for entry in public_entries(entries):
            module, _, inner = entry.partition(":")
            if inner:
                names.add(entry)
                continue
            source = self.modules.get(self.current(module))
            if source is None:
                self.problems.append(f"the public list names {module}, and the script does not find it")
                continue
            names |= {f"{module}:{name}" for name in self.public_names(source)}
        result = {}
        for text in sorted(names):
            module, _, inner = text.partition(":")
            result[text] = (self.current(module), inner or None)
        return result

    def read_for_ferrmes(self) -> set[Name]:
        """The names of Hermes that the own Python code of ferrmes imports."""
        imports = [node for path in [*(CRATE / "own").rglob("*.py"), *LOADER.glob("*.py")]
                   for node in ast.walk(ast.parse(path.read_text(encoding="utf-8"))) if isinstance(node, ast.ImportFrom)]
        wanted = {self.place((node.module, alias.name)) for node in imports if self.current(node.module) in self.module_names
                  for alias in node.names}
        # An import at the head of an own file also puts the name into that module, where Hermes can have it too.
        heads = {(module, alias.asname or alias.name) for module, (source, _) in self.own.items()
                 for node in ast.parse(source).body if isinstance(node, ast.ImportFrom) for alias in node.names}
        return wanted | {name for name in heads if name[0] in self.modules and self.exists(name)}

    def public_names(self, source: Module) -> set[str]:
        """The names without an underscore that a module of the public list makes itself or takes from Hermes."""
        names = {name for name in source.binds if not name.startswith("_") and name != "annotations"}
        names = {name for name in names
                 if name not in source.imports or source.imports[name][0] in self.module_names}
        return names | {name for module, name in self.lazy if module == source.name}

    # What a name needs

    def statements_for(self, name: Name) -> list[int]:
        """The statements that make a name, without the imports."""
        source = self.modules[name[0]]
        found = {*source.binds.get(name[1], []), *self.filled_by.get(name, ())}
        return sorted(index for index in found if source.statements[index].kind != "import")

    def needs(self, name: Name) -> set[Name]:
        module, inner = name
        if inner is None or module not in self.modules or self.is_own(name):
            return set()
        source, result = self.modules[module], set()
        if name in self.lazy:
            result |= {(module, "__getattr__")} | ({self.lazy[name]} if self.lazy[name] else set())
        target = source.imports.get(inner)
        if target is not None and self.current(target[0]) in self.module_names:
            result.add(target)
        for index in self.statements_for(name):
            statement = source.statements[index]
            result |= statement.uses | self.members_for(statement, statement.uses)
            result |= {(module, other) for other in statement.binds}
        for statement in self.member(name):
            me = (module, inner.partition(".")[0])
            result |= statement.uses | {me} | self.members_for(statement, statement.uses | {me})
        for text in self.decisions.needs.get(f"{module}:{inner}", []):
            other, _, part = text.partition(":")
            result.add((other, part))
        for index, _ in self.kept_effects(module):
            result |= source.statements[index].uses
        return {self.place(other) for other in result} - {name}

    def members_for(self, statement: Statement, uses: set[Name]) -> set[Name]:
        """The members of split classes that a statement needs. It has their name after a dot, and it uses the class or
        the name is private and not in `shared`. `needs` in decisions.toml has the other cases, such as `adapter.send`
        without the class."""
        private = statement.dots - self.decisions.shared.keys()
        result = {name for dot in private for name in self.private_members.get(dot, ())}
        for cls in {self.owner(name) for name in uses} & self.families.keys():
            for relative in self.families[cls]:
                members = self.split_class(relative).members.keys() & statement.dots
                result |= {(relative[0], f"{relative[1]}.{member}") for member in members}
            # Python calls `_missing_` for a value that the class does not know.
            for_other_values = (cls[0], f"{cls[1]}._missing_")
            if self.member(for_other_values) and cls in map(self.owner, statement.calls):
                result.add(for_other_values)
        return result

    @cached_property
    def private_members(self) -> dict[str, set[Name]]:
        result = defaultdict(set)
        for module, cls in self.decisions.split:
            for member in self.split_class((module, cls)).members:
                if member.startswith("_") and not member.endswith("__"):
                    result[member].add((module, f"{cls}.{member}"))
        return dict(result)

    @cached_property
    def families(self) -> dict[Name, set[Name]]:
        """For each split class: the class, the split classes that its first lines and fields name, and the reverse."""
        above = {cls: {self.owner(name) for name in self.split_class(cls).uses} & self.decisions.split
                 for cls in self.decisions.split}
        for cls in above:
            above[cls] = self.classes_above(cls, above)
        return {cls: above[cls] | {other for other in above if cls in above[other]} for cls in above}

    @staticmethod
    def classes_above(cls: Name, bases: dict[Name, set[Name]]) -> set[Name]:
        found, todo = set(), [cls]
        while todo:
            if (name := todo.pop()) not in found:
                found.add(name)
                todo += bases[name]
        return found

    def place(self, name: Name) -> Name:
        """The same name with the current name of its module; a module inside a package is no name of the package."""
        module, inner = self.current(name[0]), name[1]
        if inner is not None and not self.exists((module, inner)) and f"{module}.{inner}" in self.module_names:
            return (f"{module}.{inner}", None)
        return (module, inner)

    def is_own(self, name: Name) -> bool:
        return name[0] in self.own and name[1] in self.own[name[0]][1]

    def kept_effects(self, module: str) -> list[tuple[int, Statement]]:
        return [(index, statement) for index, statement in enumerate(self.modules[module].statements)
                if self.is_effect(module, statement) and self.effect_key(module, statement) in self.decisions.keep]

    def is_effect(self, module: str, statement: Statement) -> bool:
        """It does something at the import that no name of the module stands for."""
        if statement.kind == "value" and not statement.binds:
            return any(self.owner(name)[0] != module for name in statement.changes) or not statement.changes
        return statement.kind == "effect" and (
            not statement.changes or any(self.owner(name)[0] != module for name in statement.changes))

    def effect_key(self, module: str, statement: Statement) -> str:
        """A name for a statement that has none: its module and its first word, such as `gateway.status:if`."""
        line = self.modules[module].lines[statement.first - 1]
        word = re.match(r"\w+(\.\w+)*", line)
        return f"{module}:{word.group() if word else line}"

    # The choice

    def closure(self, start: Iterable[Name], stop) -> set[Name]:
        seen: set[Name] = set()
        todo = list(start)
        while todo:
            name = todo.pop()
            if name in seen:
                continue
            seen.add(name)
            if not stop(name):
                todo += self.needs(name)
        return seen

    def choose(self) -> set[Name]:
        start = {self.place(name) for name in self.wanted.values()}
        start = {name for name in start if self.exists(name)}
        start |= set(self.decisions.at_import) | self.for_ferrmes
        start |= {(module, f"{cls}.{member}") for module, cls in self.decisions.split
                  for member in self.split_class((module, cls)).members}

        def stop(name: Name) -> bool:
            return name[1] is not None and not self.is_own(name) and (
                self.decisions.is_live(name) or name in self.made_at_runtime or not self.exists(name))

        everything = self.closure(start, stop)
        used_by = defaultdict(set)
        for name in everything:
            if not stop(name):
                for other in self.needs(name):
                    used_by[other].add(name)
        todo = [(name, name) for name in sorted(everything, key=str) if stop(name)]
        self.waits_for |= todo  # a live name waits only for its own version
        for name, _ in todo:
            if not self.exists(name):
                self.problems.append(f"{name[0]}:{name[1]}: copied code uses it, and it is not in the source text")
        while todo:
            name, reason = todo.pop(0)
            for other in sorted(used_by[name], key=str):
                if other not in self.waits_for:
                    self.waits_for[other] = reason
                    todo.append((other, reason))
        copied = self.closure(start - self.waits_for.keys(), lambda name: False)
        for module, inner in sorted(set(self.decisions.at_import) - copied):
            self.problems.append(f"{module}:{inner}: it must run at the import, and it is not here")
        for name in sorted(self.for_ferrmes - copied, key=str):
            self.problems.append(f"{name[0]}:{name[1]}: ferrmes itself imports it, and it is not here")
        self.check_decisions(copied)
        return copied

    def check_decisions(self, copied: set[Name]) -> None:
        """Each place that the script cannot judge needs an answer."""
        missing = {inner.partition(".")[2] for _, inner in self.waits_for if inner} - self.decisions.shared.keys()
        for name in sorted((name for name in copied if name[1] is not None), key=str):
            module, inner = name
            if module not in self.modules or self.is_own(name):
                continue
            source = self.modules[module]
            for statement in [*(source.statements[index] for index in self.statements_for(name)), *self.member(name)]:
                why = statement.questions | {f"the object before .{dot} can be a class without it, see `split`"
                                             for dot in statement.dots & missing}
                if statement.called:
                    why.add(f"{statement.called}() makes the value")
                if name in self.changed_by:
                    why.add("changed by " + ", ".join(sorted(self.changers(name))))
                if why and not self.decisions.is_same(module, {inner, *statement.binds}):
                    self.problems.append(f"{module}:{inner} line {statement.first}: {'; '.join(sorted(why))}")
        with_names = {module for module, inner in copied if module in self.modules and inner is not None}
        # Python runs the file of a package before each module in it.
        packages = {name for name, module in self.modules.items() if module.is_package and self.current(name) == name}
        for module in sorted(with_names | packages):
            for statement in self.modules[module].statements:
                key = self.effect_key(module, statement)
                if not self.is_effect(module, statement):
                    continue
                if key in self.decisions.skip or (key in self.decisions.keep and module in with_names):
                    self.decisions.used.add(key)
                    continue
                self.problems.append(f"{key} line {statement.first}: it does something at the import")

    # The files

    def files(self) -> dict[str, bytes]:
        """All files of the library, with their paths in it."""
        names = defaultdict(set)
        for module, inner in self.copied:
            names[module]
            if inner is not None and "." not in inner:
                names[module].add(inner)
        for module in list(names):
            for full in self.loaded_modules(module, names[module]):
                names[full]
        for module in list(names):
            for count in range(1, module.count(".") + 1):
                names[".".join(module.split(".")[:count])]
        result = {}
        for module, inner in sorted(names.items()):
            path, text = self.render(module, inner)
            result[path] = text.encode()
        for name in self.decisions.data:
            result[name] = (self.hermes / name).read_bytes()
        result["hermes_cli/left_core_migration/plugin_aliases.json"] = self.plugin_aliases()
        result["HERMES-LICENSE"] = (self.hermes / "LICENSE").read_bytes()
        for path in ferrmes_files():
            result[path.name] = path.read_bytes()
        result["names.json"] = self.name_list(names).encode()
        return result

    def plugin_aliases(self) -> bytes:
        """Project the literal plugin keys without starting Hermes's migration callbacks."""
        path = self.hermes / "hermes_cli/left_core_migration/rows.py"
        source = ast.parse(path.read_text(encoding="utf-8"))
        rows = next(node.value for node in source.body if isinstance(node, ast.AnnAssign)
                    and isinstance(node.target, ast.Name) and node.target.id == "LEFT_CORE")
        keys = {}
        for row in rows.elts:
            fields = {field.arg: field.value for field in row.keywords}
            if "plugin_key" in fields:
                plugin = ast.literal_eval(fields["plugin"])
                names = ast.literal_eval(fields["plugin_names"]) if "plugin_names" in fields else ()
                for key in (ast.literal_eval(fields["plugin_key"]), *names):
                    keys.setdefault(key, plugin)
        return (json.dumps(keys, indent=2, sort_keys=True) + "\n").encode()

    def submodules(self, package: str) -> set[str]:
        """The modules of a package that a plugin finds in it without importing them."""
        found = {full.rpartition(".")[2] for full in self.loaded if full.rpartition(".")[0] == package}
        source = self.modules.get(package)
        # A package can take a function from a module with the same name. Then the name stands for the function.
        return {name for name in found if source is None or name not in source.binds or self.is_submodule(source, name)}

    @staticmethod
    def is_submodule(source: Module, name: str) -> bool:
        """The package imports its own module, such as `from cron import notepad` in `cron`."""
        return source.imports.get(name) == (f"{source.name}.{name}", None)

    def loaded_modules(self, module: str, names: set[str]) -> set[str]:
        """The modules of Hermes that the kept imports of a file load."""
        if module not in self.modules:
            return set()
        source = self.modules[module]
        return {self.current(full) for statement in source.statements if statement.kind == "import"
                for name, full in statement.loads if name in names and full in self.module_names}

    def render(self, module: str, names: set[str]) -> tuple[str, str]:
        """The text of one file: the statements of Hermes that make the names, as they are."""
        source = self.modules.get(module)
        if source is None:
            return module.replace(".", "/") + "/__init__.py", HEADER_EMPTY + FOOTER
        kept = {index for name in names if not self.is_own((module, name)) for index in self.statements_for((module, name))}
        kept |= {index for index, _ in self.kept_effects(module)} if names else set()
        parts, last = [], 0
        for index, statement in enumerate(source.statements):
            if statement.first <= last:
                raise SystemExit(f"{module} line {statement.first}: two statements in one line")
            text = None
            if statement.star is not None and set(statement.star) <= names:
                names.add("__all__")
                kept.add(index)
            if statement.kind in ("docstring", "future") or index in kept:
                text = self.statement_text(source, statement, last)
                if statement.members:
                    text = self.class_text(source, statement, text)
            elif statement.kind == "import":
                text = self.import_text(source, statement, names)
            elif statement.kind == "program":
                if {name for use in statement.uses if self.exists(name := self.place(use))} <= self.copied:
                    raise SystemExit(f"{module} line {statement.first}: all code of this program is here now. Copy it too.")
                text = PROGRAM.format(module=module)
            if text is not None:
                parts.append((statement, text))
            last = statement.last
        body, own = "", ""
        if module in self.own:
            own = (f"\n# From here to the next line of dashes: the own version of ferrmes, from own/{source.path}.\n"
                   f"{self.own[module][0].strip()}\n# {"-" * 100}\n")
        before = None
        for statement, text in parts:
            if own and statement.kind not in ("docstring", "future"):
                body, own = body + own, ""
            body += "\n" * self.blank_lines(before, statement) + text + "\n"
            before = statement
        return source.path, HEADER.format(version=VERSION, path=source.path) + body + own + FOOTER

    @staticmethod
    def blank_lines(before: Statement | None, statement: Statement) -> int:
        if before is None:
            return 0
        if "definition" in (before.kind, statement.kind):
            return 2
        return 0 if before.kind == statement.kind and before.kind in ("import", "value") else 1

    @staticmethod
    def statement_text(source: Module, statement: Statement, last: int) -> str:
        """The lines of a statement, with the comment directly above it."""
        first = statement.first
        while first - 1 > last and source.lines[first - 2].startswith("#") and statement.kind != "docstring":
            first -= 1
        return "\n".join(source.lines[first - 1 : statement.last])

    def missing_members(self, module: str, statement: Statement) -> dict[str, Name]:
        """The members of a split class that are not here, with the name that each one waits for."""
        names = {member: (module, f"{cls}.{member}") for cls in statement.binds for member in statement.members}
        return {member: self.waits_for[name] for member, name in names.items() if name not in self.copied}

    def class_text(self, source: Module, statement: Statement, text: str) -> str:
        """The lines of a split class, with a line for each member that is not here."""
        lines = text.split("\n")
        start = statement.last - len(lines) + 1
        for name in self.missing_members(source.name, statement):
            for count, part in enumerate(statement.members[name]):
                first = part.first - start
                indent = lines[first][: len(lines[first]) - len(lines[first].lstrip())]
                while lines[first - 1].startswith(f"{indent}#"):
                    first -= 1
                lines[first : part.last - start + 1] = [None] * (part.last - start + 1 - first)
                if count == 0:
                    lines[first] = f'{indent}{name} = __import__("ferrmes_library").MissingMember()'
        return "\n".join(line for line in lines if line is not None)

    @staticmethod
    def import_text(source: Module, statement: Statement, names: set[str]) -> str | None:
        """An import with only the names that the file still needs."""
        wanted = [name in names for name, _ in statement.loads]
        text = "\n".join(source.lines[statement.first - 1 : statement.last])
        if not any(wanted):
            return None
        if all(wanted):
            return text
        node = ast.parse(text).body[0]
        node.names = [alias for alias, keep in zip(node.names, wanted, strict=True) if keep]
        line = ast.unparse(node)
        if len(line) <= 120:
            return line
        head, _, tail = line.partition(" import ")
        return f"{head} import (\n    " + ",\n    ".join(tail.split(", ")) + ",\n)"

    def name_list(self, names: dict[str, set[str]]) -> str:
        """The list that says for each name of Hermes: copied, own version, or missing."""
        served = defaultdict(set)
        for module, inner in [*self.lazy, *self.made_at_runtime]:
            served[module].add(inner)
        modules, waits = {}, {}
        for module in sorted(name for name in self.module_names if self.current(name) == name):
            source = self.modules.get(module)
            everything = set(served[module])
            if source is not None:
                everything |= {name for name, indexes in source.binds.items()
                               if not source.statements[indexes[-1]].deletes and not self.is_submodule(source, name)}
            own = self.own.get(module, ("", set()))[1]
            everything -= {"__getattr__", "__dir__"}  # Python calls these two; no plugin asks for them by name
            copied = names.get(module, set()) & everything - own
            groups = {"copied": copied, "own": own, "missing": everything - copied - own, "missing_members": set(),
                      "submodules": self.submodules(module)}
            for cls in copied:
                if (module, cls) in self.decisions.split:
                    for member, reason in self.missing_members(module, self.split_class((module, cls))).items():
                        groups["missing_members"].add(f"{cls}.{member}")
                        waits[f"{module}:{cls}.{member}"] = "{}:{}".format(*reason)
            modules[module] = {key: " ".join(sorted(group)) for key, group in groups.items() if group}
        for name in self.wanted.values():
            place = self.place(name)
            if self.exists(place) and place not in self.copied:
                waits[f"{place[0]}:{place[1]}"] = "{}:{}".format(*self.waits_for[place])
        paths = json.dumps([path.name for path in ferrmes_files()])
        lines = ["{", f' "hermes": "{VERSION}",', f' "ferrmes_files": {paths},',
                 ' "moved": {', *json_lines(self.moves), " },",
                 ' "modules": {', *json_lines(modules), " },", ' "waits_for": {', *json_lines(waits), " }", "}"]
        return "\n".join(lines) + "\n"

    def summary(self, files: dict[str, bytes]) -> str:
        wanted = {self.place(name) for name in self.wanted.values()}
        wanted = {name for name in wanted if self.exists(name)}
        lines = sum(data.count(b"\n") for path, data in files.items() if path.endswith(".py"))
        return (f"{len(files)} files, {lines} lines. Plugins use {len(wanted)} names of Hermes: "
                f"{len(wanted & self.copied)} are here, {len(wanted - self.copied)} are missing.")

    def changers(self, name: Name) -> set[str]:
        return {module + ":" + "/".join(sorted(self.modules[module].statements[index].binds)[:3])
                for module, index in self.changed_by[name]}


def ferrmes_files() -> list[Path]:
    return sorted((CRATE / "own").glob("ferrmes_*.py"))


def json_lines(table: dict) -> list[str]:
    """The entries of a JSON object, one in each line."""
    lines = [f"  {json.dumps(key)}: {json.dumps(value)}" for key, value in sorted(table.items())]
    return [line + "," for line in lines[:-1]] + lines[-1:]


def read_lines(path: Path) -> list[str]:
    return [line for line in path.read_text(encoding="utf-8").splitlines() if line and not line.startswith("#")]


def table_value(node: ast.expr) -> object:
    """Like `ast.literal_eval`, and it knows `**` and `dict.fromkeys` in a table."""
    match node:
        case ast.Dict(keys=keys, values=values):
            result = {}
            for key, value in zip(keys, values, strict=True):
                result |= table_value(value) if key is None else {table_value(key): table_value(value)}
            return result
        case ast.Call(func=ast.Attribute(value=ast.Name(id="dict"), attr="fromkeys"), args=[keys, value]):
            return dict.fromkeys(table_value(keys), table_value(value))
        case ast.Call(func=ast.Name(id="frozenset"), args=[names]):
            return sorted(ast.literal_eval(names))
        case ast.Name() | ast.Attribute() | ast.Lambda():
            return ast.unparse(node)
    return ast.literal_eval(node)


def public_entries(data: dict) -> list[str]:
    """The entries of plugin_api.json: `module`, or `module:Name`."""
    return [entry for group in data["groups"] for entry in group["entries"]]


def checksums(files: dict[str, bytes]) -> str:
    return "".join(f"{hashlib.sha256(data).hexdigest()}  {path}\n" for path, data in sorted(files.items()))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.partition("\n")[0])
    parser.add_argument("hermes", type=Path, help="a checkout of Hermes, tag v1.0.8")
    parser.add_argument("--check", action="store_true", help="change nothing, and say if the files are up to date")
    options = parser.parse_args()
    library = Library(options.hermes.resolve())
    library.problems += [f"decisions.toml: {name} is not used" for name in library.decisions.unused()]
    if library.problems:
        print("\n".join(library.problems), file=sys.stderr)
        print(f"{len(library.problems)} places need an answer in decisions.toml. Nothing is written.", file=sys.stderr)
        return 1
    files = library.files()
    on_disk = {str(path.relative_to(LIBRARY)): path for path in LIBRARY.rglob("*")
               if path.is_file() and "__pycache__" not in path.parts}
    different = sorted(path for path in files.keys() | on_disk.keys()
                       if path not in files or path not in on_disk or files[path] != on_disk[path].read_bytes())
    sums = checksums(files)
    if options.check:
        if different or CHECKSUMS.read_text() != sums:
            print("\n".join(["These files are not what the script makes:", *different]), file=sys.stderr)
            return 1
        print(f"{len(files)} files are up to date")
        return 0
    for path in on_disk.keys() - files.keys():
        on_disk[path].unlink()
    for path in different:
        if path in files:
            target = LIBRARY / path
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(files[path])
    CHECKSUMS.write_text(sums)
    print(library.summary(files))
    return 0


if __name__ == "__main__":
    sys.exit(main())
