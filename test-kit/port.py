#!/usr/bin/env python3
"""Writes Python functions of Hermes as Rust functions that work on the values of the store.

usage: port.py [--asked] FOLDER MODULE...
       port.py --behind FOLDER LIST
       port.py FOLDER...

FOLDER is a folder of a package, such as `crates/storage/src/base`. Each module gives one file there, and `mod.rs` has
the list of all names (`NAMES`). `cargo fmt` runs over them. A function that the script cannot write stops it, with the
name and the line. The script leaves out each function that Rust has in another folder, such as a rule. So a function
that needs other code than Python has gets it there, by hand. `persistence.core.*` is a module with all modules in it.
Without a module, the script writes the modules of the last time again, and it takes more than one folder.
With `--asked` it writes only the functions that other Rust code names, and those that they use: a module of the agent can
have some that no gateway needs.

LIST is the name of a file in `test-kit/lists` with one `module:function` in a line. Each of them has a rule that knows only
the usual arguments. The script writes it nevertheless, and the store runs this code when the rule has no answer.

The next steps for a new module: put it into `HELPERS` in `test-kit/snapshot.py` and run that script, give `NAMES` of the
folder to `World::new`, and compare the functions with Python in `crates/stdlib/tests/python/cases`, see `stdlib.py`.

The Rust code does what the Python code says, step by step: a local name is a `Val`, an operator or a call is a function
of `crates/stdlib/src/code.rs`, and `try`, `with` and loops are blocks that give a `Flow`. A name of the module goes
through the store (`gateway.config:Platform`), and a function of the module can change it. A name that an inner function
also uses is a `Shared`. The store knows the parameters and the decorators of a function from `hermes.json`.

What is different from Python: `(f(x) for x in all)` makes all its values at once, except in `any`, `all` and `next`. A
name without a value is `None` and no `NameError`.
"""
import ast
import builtins
import functools
import importlib
import inspect
import json
import re
import subprocess
import sys
import types
from collections import Counter
from pathlib import Path

import pieces

KIT = Path(__file__).resolve().parent
HERMES = (KIT / "hermes").resolve()

RUST_WORDS = set("""as async await box break const continue crate do dyn else enum extern false final fn for gen if impl in
let loop macro match mod move mut override priv pub ref return self Self static struct super trait true try type typeof
unsafe unsized use virtual where while yield abstract become""".split())
# Names that the Rust code of each function uses itself.
OWN_WORDS = {"world", "locals", "args", "text", "call", "item", "slice", "list", "set", "op", "equal", "ordered", "contains",
             "block", "enter", "leave", "takes", "raised", "shown", "change", "unpack", "negative", "inverted", "code", "ok", "unknown"}
OPERATORS = {ast.Add: "Add", ast.Sub: "Sub", ast.Mult: "Mul", ast.Div: "Div", ast.FloorDiv: "Floor", ast.Mod: "Mod",
             ast.Pow: "Pow", ast.BitOr: "Or", ast.BitAnd: "And", ast.BitXor: "Xor", ast.LShift: "Left", ast.RShift: "Right"}
ORDERS = {ast.Lt: "is_lt", ast.LtE: "is_le", ast.Gt: "is_gt", ast.GtE: "is_ge"}
ALLOWED = ["unused_assignments", "unused_parens", "unused_variables"]
# They use names of `ctypes` that only Windows has, and the store runs on Linux.
ONLY_WINDOWS = {"persistence.sqlite._state.holders:_rm_ctypes"}
FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef, ast.Lambda)


FROM = "//! From: "
ASKED = "--asked"
BEHIND = "--behind"


class CannotWrite(Exception):
    pass


def rust_text(value):
    """A text as Rust writes it."""
    out = []
    for letter in value:
        if letter in '"\\':
            out.append("\\" + letter)
        elif letter == "\n":
            out.append("\\n")
        elif letter == "\r":
            out.append("\\r")
        elif letter == "\t":
            out.append("\\t")
        elif letter.isprintable() and not 0xD800 <= ord(letter) < 0xE000:
            out.append(letter)
        elif 0xD800 <= ord(letter) < 0xE000:
            raise CannotWrite("a half letter (surrogate)")
        else:
            out.append(f"\\u{{{ord(letter):x}}}")
    return '"' + "".join(out) + '"'


class Names(ast.NodeVisitor):
    """The names that the body of one function binds, and the functions directly in it."""

    def __init__(self, function=None):
        self.bound, self.globals, self.others, self.inner, self.used = {}, set(), set(), [], set()
        self.stores, self.params = Counter(), []
        if function:
            self.read(function)

    @classmethod
    def of(cls, *nodes):
        """The same for lines in a function."""
        names = cls()
        for node in nodes:
            names.visit(node)
        return names

    def every(self):
        """All names that these lines use or bind."""
        return self.used.union(self.bound, *map(free_names, self.inner))

    def bind(self, name):
        self.bound.setdefault(name)
        self.stores[name] += 1

    def read(self, function):
        args = function.args
        self.params = [arg.arg for arg in (*args.posonlyargs, *args.args, args.vararg, *args.kwonlyargs, args.kwarg) if arg]
        for name in self.params:
            self.bound[name] = None
        for line in [function.body] if isinstance(function, ast.Lambda) else function.body:
            self.visit(line)
        if "locals" in self.used:
            self.used.update(self.params)
        for name in self.globals | self.others:
            self.bound.pop(name, None)

    def visit_Name(self, node):
        if isinstance(node.ctx, ast.Load):
            self.used.add(node.id)
        else:
            self.bind(node.id)

    def visit_Call(self, node):
        if isinstance(node.func, ast.Name) and node.func.id == "super" and not node.args and self.params:
            self.used.add(self.params[0])
        self.generic_visit(node)

    def visit_Global(self, node):
        self.globals.update(node.names)

    def visit_Nonlocal(self, node):
        self.others.update(node.names)

    def visit_FunctionDef(self, node):
        self.bind(node.name)
        self.inside(node)
        for part in node.decorator_list:
            self.visit(part)

    visit_AsyncFunctionDef = visit_FunctionDef

    def visit_Lambda(self, node):
        self.inside(node)

    def inside(self, node):
        self.inner.append(node)
        for value in (*node.args.defaults, *filter(None, node.args.kw_defaults)):
            self.visit(value)

    def visit_ClassDef(self, node):
        raise CannotWrite(f"line {node.lineno}: a class in a function")

    def visit_alias(self, node):
        self.bind((node.asname or node.name).split(".")[0])

    def visit_ExceptHandler(self, node):
        if node.name:
            self.bind(node.name)
        self.generic_visit(node)

    def comprehension(self, node):
        # The names of the loops are only in there.
        own = {name.id for loop in node.generators for name in ast.walk(loop.target) if isinstance(name, ast.Name)}
        names = Names()
        names.generic_visit(node)
        for part in ast.walk(node):
            if isinstance(part, ast.NamedExpr):
                self.bind(part.target.id)
        self.used |= names.used - own
        self.inner += names.inner

    visit_ListComp = visit_SetComp = visit_DictComp = visit_GeneratorExp = comprehension

    def visit_AnnAssign(self, node):
        self.visit(node.target)
        if node.value:
            self.visit(node.value)

    def visit_arg(self, node):
        pass


def free_names(function):
    """The names that the function and those inside it use from outside."""
    names = Names(function)
    free = names.used - names.bound.keys() | names.others
    for inner in names.inner:
        free |= free_names(inner) - names.bound.keys()
    return free - names.globals


def is_generator(function):
    if isinstance(function, ast.Lambda):
        return False
    todo = list(function.body)
    while todo:
        node = todo.pop()
        if isinstance(node, (ast.Yield, ast.YieldFrom)):
            return True
        if not isinstance(node, (*FUNCTIONS, ast.ClassDef)):
            todo += ast.iter_child_nodes(node)
    return False


class Endless(ast.NodeTransformer):
    """A generator becomes a list here, so one without an end goes into the loop that reads it: `all = (f(i) for i in
    count())` and `for x in all if test(x)` give `for i in count() for x in [f(i)] if test(x)`."""

    def visit_FunctionDef(self, node):
        self.generic_visit(node)
        for line in list(node.body):
            if not isinstance(line, ast.Assign) or not isinstance(line.value, ast.GeneratorExp) or not isinstance(line.targets[0], ast.Name):
                continue
            made, name = line.value, line.targets[0].id
            if ast.unparse(made.generators[0].iter).partition("(")[0] not in ("count", "itertools.count", "cycle", "itertools.cycle"):
                continue
            uses = [part for part in ast.walk(node) if isinstance(part, ast.Name) and part.id == name and isinstance(part.ctx, ast.Load)]
            readers = [part for part in ast.walk(node) if isinstance(part, ast.GeneratorExp) and part.generators[0].iter in uses]
            if len(uses) != 1 or len(readers) != 1:
                raise ValueError(f"line {line.lineno}: `{name}` has no end")
            readers[0].generators[0].iter = ast.List([made.elt], ast.Load())
            readers[0].generators[:0] = made.generators
            node.body.remove(line)
        return node


@functools.cache
def known_inside():
    """The functions in other functions that the store calls by their name: what a decorator of Hermes puts around
    others, and those that a module holds."""
    text = (KIT.parent / "crates/objects/src/hermes.json").read_text()
    functions = json.loads(text)["functions"].values()
    around = {kind[3:] for function in functions for kind in function["is"] if kind.startswith("in ")}
    return around | set(re.findall(r'"\$fn": ?"([^"]*<locals>[^"]*)"', text))


class Module:
    def __init__(self, name, is_done):
        self.name, self.is_done = name, is_done
        self.real = importlib.import_module(name)
        self.path = Path(self.real.__file__)
        self.tree = Endless().visit(ast.parse(self.path.read_text()))
        self.package = name if self.path.name == "__init__.py" else name.rpartition(".")[0]
        self.functions, self.taken = [], set()
        self.written = {}  # the Rust names of the functions, a line can ask for one two times

    def read(self):
        self.walk(self.tree.body, "", None)
        return self

    def write(self):
        """The Rust code of all functions, and their names."""
        library = "ferrmes_stdlib::{code, code::*}" if self.functions else "ferrmes_objects::Names"
        lines = [f"//! `{self.name}` of Hermes, written by `test-kit/port.py`.", "", f"use {library};", ""]
        used = self.used_functions()
        for _, _, code in used:
            lines += [code, ""]
        lines.append("pub(super) static NAMES: Names = &[")
        nodes = {rust: node for node, rust in self.written.items()}
        for name, rust, _ in self.functions:
            name += self.place(nodes[rust]) if name.endswith(".<lambda>") else ""
            if "<locals>" not in name or (name in known_inside() and not self.is_done(name)):
                lines.append(f"    code!({rust_text(name)}, {rust}),")
        lines += ["];", ""]
        return "\n".join(lines)

    def outside(self):
        """All parts of the module outside of its functions and classes."""
        todo = list(self.tree.body)
        while todo:
            node = todo.pop()
            yield node
            if not isinstance(node, (*FUNCTIONS, ast.ClassDef)):
                todo += ast.iter_child_nodes(node)

    def used_functions(self):
        """All functions but the inner ones that no other one names. A condition in Python can come out twice, with its
        `lambda`, and then only the second one stays."""
        functions = self.functions
        while True:
            words = Counter(word for *_, code in functions for word in set(re.findall(r"\w+", code)))
            used = [function for function in functions if "<locals>" not in function[0] or words[function[1]] > 1]
            if len(used) == len(functions):
                return used
            functions = used

    def walk(self, body, owner, klass):
        for node in body:
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
                decorators = {ast.unparse(part).rpartition(".")[2] for part in node.decorator_list}
                end = next((f".{part}" for part in decorators if part in ("setter", "deleter")), "")
                name = f"{self.name}:{owner}{node.name}{end}"
                if "overload" not in decorators and not self.is_done(name) and name not in ONLY_WINDOWS:
                    self.function(node, name, klass, None)
                self.lambdas([*node.decorator_list, node.args], owner, klass)
            elif isinstance(node, ast.ClassDef):
                self.walk(node.body, f"{owner}{node.name}.", f"{owner}{node.name}")
                self.lambdas([*node.bases, *node.decorator_list], owner, klass)
            elif isinstance(node, (ast.If, ast.Try)):
                is_typing = isinstance(node, ast.If) and "TYPE_CHECKING" in ast.unparse(node.test)
                self.walk([] if is_typing else node.body, owner, klass)
                self.walk(node.orelse, owner, klass)
                for handler in getattr(node, "handlers", ()):
                    self.walk(handler.body, owner, klass)
            else:
                self.lambdas([node], owner, klass)

    def lambdas(self, nodes, owner, klass):
        """The functions without a name outside of all functions. They have the names of `snapshot.py`."""
        for node in nodes:
            for part in self.outer_lambdas(node):
                name = f"{self.name}:{owner}<lambda>{self.place(part)}"
                if not self.is_done(name):
                    self.function(part, name, klass, None)

    def place(self, node):
        """The end of the name of a `lambda`: its line, and which one it is there."""
        line = [other for other in ast.walk(self.tree) if isinstance(other, ast.Lambda) and other.lineno == node.lineno]
        place = sorted(line, key=lambda other: other.col_offset).index(node) + 1
        return f":{node.lineno}" + (f":{place}" if place > 1 else "")

    def outer_lambdas(self, node):
        if isinstance(node, ast.Lambda):
            return [node]
        return [found for part in ast.iter_child_nodes(node) for found in self.outer_lambdas(part)]

    def rust_name(self, name):
        """A name for the function that the file does not have yet."""
        path = name.split(":")[1].replace("<locals>.", "").replace("<lambda>", "lambda")
        name = re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", path).lower()
        name = re.sub(r"\W+", "_", name).strip("_")
        name = re.sub(r"_+", "_", name)
        if name in RUST_WORDS | OWN_WORDS or name[0].isdigit():
            name += "_"
        whole, number = name, 2
        while name in self.taken:
            name, number = f"{whole.rstrip('_')}_{number}", number + 1
        self.taken.add(name)
        return name

    def function(self, node, name, klass, around):
        if node in self.written:
            return self.written[node]
        rust = self.written[node] = self.rust_name(name)
        place = len(self.functions)
        self.functions.append(None)
        try:
            code = Function(self, node, name, klass, around).write(rust)
        except CannotWrite as error:
            sys.exit(f"{name} ({self.path}:{node.lineno}): {error}")
        self.functions[place] = (name, rust, code)
        return rust


class Function:
    """One function while it becomes Rust."""

    def __init__(self, module, node, name, klass, around):
        self.module, self.node, self.name, self.klass, self.around = module, node, name, klass, around
        self.names = Names(node)
        self.shared = set()
        for inner in self.names.inner:
            self.shared |= free_names(inner) & self.names.bound.keys()
        self.free = {name for name in free_names(node) if around and around.knows(name)}
        self.rust, self.count = {}, 0
        self.places = {}  # the names that a block makes, by the id of the block
        self.fresh = {}  # the names that the next line with `name =` makes, and whether they change later
        self.scopes = []  # the names of the comprehensions around
        self.errors = []  # the errors of the `except` blocks around
        self.in_block = False
        self.end = None  # the Rust code of `break`, or nothing when the loop is around the block that the code is in
        used = self.names.used.union(*map(free_names, self.names.inner))
        for word in (*self.names.bound, *sorted(self.free)):
            self.rust[word] = ("" if word in used else "_") + self.word(word, self.rust.values())

    def knows(self, name):
        return name in self.names.bound or name in self.free

    @staticmethod
    def word(name, taken):
        """The Rust name of a local name."""
        word = name.strip("_").lower() or "unused"
        word = re.sub(r"\W", lambda found: f"u{ord(found[0]):x}", word)
        word = re.sub(r"_+", "_", word)
        if word in RUST_WORDS | OWN_WORDS or word[0].isdigit():
            word = ("this" if word == "self" else word + "_") if not word[0].isdigit() else "n" + word
        whole, number = word, 2
        while word in taken:
            word, number = f"{whole.rstrip('_')}_{number}", number + 1
        return word

    def new(self, start):
        self.count += 1
        return f"{start}_{self.count}"

    def fail(self, node, text):
        raise CannotWrite(f"line {getattr(node, 'lineno', '?')}: {text}")

    # The function.

    def write(self, rust):
        lines = []
        for name in self.names.params:
            word = self.rust[name]
            if name in self.shared:
                lines.append(f"let {word} = locals.shared({rust_text(name)});")
            elif not word.startswith("_") or self.names.stores[name]:
                mut = "mut " if self.names.stores[name] else ""
                lines.append(f"let {mut}{word} = locals.take({rust_text(name)});")
        for name in sorted(self.free):
            lines.append(f"let {self.rust[name]} = locals.shared({rust_text(name)});")
        if isinstance(self.node, ast.Lambda):
            for name in self.names.bound.keys() - set(self.names.params):
                lines.append(f"let mut {self.rust[name]} = Val::None;")
            lines.append(f"Ok({self.value(self.node.body)})")
        else:
            self.places[id(self.node.body)] = [name for name in self.names.bound if name not in self.names.params]
            body, ends = self.body(self.node.body)
            lines += body
            if not ends:
                lines.append("Ok(Val::None)")
            elif isinstance(self.node.body[-1], ast.Return) and body[-1].startswith("return "):
                lines[-1] = body[-1][7:-1]
        body = "\n".join(lines)
        needs = "mut " if "locals.take" in body or "locals.shared" in body else ""
        world = "let world = &locals.world();\n" if re.search(r"\bworld\b", body) else ""
        locals_ = f"{needs}locals" if re.search(r"\blocals\b", body) or world else "_"
        return (f"/// `{self.name}`\nfn {rust}({locals_}: Locals) -> BoxFuture<'static, Result> {{\n"
                f"Box::pin(async move {{\n{world}{body}\n}})\n}}")

    def give(self, value):
        """`return` of a value."""
        if self.in_block:
            return f"return Ok(Flow::Return({value}));"
        if value.endswith(".await?") and not value.startswith("{"):
            return f"return {value[:-1]};"
        return f"return Ok({value});"

    def body(self, nodes):
        """The lines of a block, and whether the code after it cannot run."""
        lines = []
        names = self.places.pop(id(nodes), ())
        for place, node in enumerate(nodes):
            if names:
                here = Names.of(node).every()
                later = Names.of(*nodes[place + 1:])
                for name in names:
                    if name in here:
                        lines += self.make(name, node, later)
                names = [name for name in names if name not in here]
            code, ends = self.statement(node)
            lines += code
            if ends:
                return lines, True
        return lines, False

    def make(self, name, node, later):
        """Makes a local name at the smallest block that has all its uses. `later` are the names after this line."""
        is_shared, changes = name in self.shared, later.stores[name] > 0
        if name not in later.every():
            blocks = self.blocks(name, node)
            if blocks == "here":
                self.fresh[name] = Names.of(node).stores[name] > 1
                return []
            for block in blocks:
                self.places.setdefault(id(block), []).append(name)
            if blocks:
                return []
        if self.is_made_by(name, node):
            self.fresh[name] = changes
            return []
        if is_shared:
            return [f"let {self.rust[name]} = Shared::of(Val::None);"]
        return [f"let mut {self.rust[name]} = Val::None;"]

    @staticmethod
    def is_made_by(name, node):
        """Whether the line is `name = value`."""
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            return True
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            return node.name == name and name not in free_names(node)
        if not isinstance(node, (ast.Assign, ast.AnnAssign)) or not node.value or name in Names.of(node.value).every():
            return False
        targets = node.targets if isinstance(node, ast.Assign) else [node.target]
        names = Names.of(*targets)
        return names.stores[name] == 1 and name not in names.used

    def blocks(self, name, node):
        """The blocks in the line that can make the name, each for itself. `here` is a name of `for` or `with`."""
        has = lambda *nodes: name in Names.of(*filter(None, nodes)).every()
        if isinstance(node, ast.If):
            return [] if has(node.test) else [block for block in (node.body, node.orelse) if has(*block)]
        if isinstance(node, (ast.For, ast.AsyncFor, ast.While)):
            is_for = not isinstance(node, ast.While)
            if has(node.iter if is_for else node.test, *node.orelse) or name in self.shared:
                return []
            if is_for and has(node.target):
                return "here"
            first = next(place for place, line in enumerate(node.body) if has(line))
            return [node.body] if self.is_made_by(name, node.body[first]) else []
        if isinstance(node, (ast.With, ast.AsyncWith)):
            for item in node.items:
                if has(item.context_expr):
                    return []
                if has(item.optional_vars):
                    return "here"
            return [node.body]
        if isinstance(node, ast.Try):
            handlers = [handler for handler in node.handlers if has(handler)]
            rest = [block for block in (node.body, node.orelse, node.finalbody) if has(*block)]
            if len(rest) == 1 and not handlers:
                return rest
            if not rest and not has(*(handler.type for handler in handlers)):
                return [handler if handler.name == name else handler.body for handler in handlers]
        return []

    def nested(self, nodes):
        """The lines of a block that gives a `Flow`."""
        before, self.in_block = self.in_block, True
        lines, ends = self.body(nodes)
        self.in_block = before
        return "\n".join(lines) + ("" if ends else "\nOk(Flow::Next)")

    def follow(self, flow, nodes):
        """What the code around the block of these lines does after it."""
        ways = self.ways(nodes)
        if not ways:
            return [f"{flow};"]
        lines, others = [], ["Flow::Next"]
        if self.in_block:
            up = ["Flow::Return(_)"] if "return" in ways else []
            if self.end is None:
                up += [f"Flow::{way.title()}" for way in ("break", "continue") if way in ways]
            if up:
                pattern = " | ".join(up)
                lines.append(f"flow @ {f'({pattern})' if len(up) > 1 else pattern} => return Ok(flow),")
        elif "return" in ways:
            lines.append("Flow::Return(value) => return Ok(value),")
        if "return" not in ways:
            others.append("Flow::Return(_)")
        for way, code in (("break", self.end), ("continue", "continue")):
            if way not in ways:
                others.append(f"Flow::{way.title()}")
            elif self.end:
                lines.append(f"Flow::{way.title()} => {code},")
        return [f"match {flow} {{", *lines, f"{' | '.join(others)} => {{}}", "}"]

    # Statements.

    def statement(self, node):
        method = getattr(self, "do_" + type(node).__name__, None)
        if not method:
            self.fail(node, f"no way to write `{type(node).__name__}`")
        lines = method(node)
        ends = isinstance(node, (ast.Return, ast.Raise, ast.Break, ast.Continue))
        if isinstance(lines, tuple):
            return lines
        return lines, ends

    def do_Pass(self, node):
        return []

    do_Global = do_Nonlocal = do_Pass

    def do_Expr(self, node):
        if isinstance(node.value, ast.Constant):
            return []
        code = self.value(node.value)
        if code.endswith("?") and not code.startswith("{"):
            return [f"{code};"]
        return [f"drop({code});"]

    def do_Return(self, node):
        return [self.give(self.value(node.value) if node.value else "Val::None")]

    def do_Assign(self, node):
        if len(node.targets) == 1:
            return self.assign(node.targets[0], self.value(node.value))
        value = self.new("value")
        lines = [f"let {value} = {self.value(node.value)};"]
        for target in node.targets:
            lines += self.assign(target, f"{value}.clone()")
        return lines

    def do_AnnAssign(self, node):
        return self.assign(node.target, self.value(node.value)) if node.value else []

    def do_AugAssign(self, node):
        operator = OPERATORS[type(node.op)]
        target = node.target
        change = lambda old: f"change(world, Op::{operator}, {old}, {self.ref(node.value)}).await?"
        if isinstance(target, ast.Name):
            return self.assign(target, change(self.ref(ast.Name(target.id, ast.Load()))))
        own = self.new("own")
        lines = [f"let {own} = {self.value(target.value)};"]
        if isinstance(target, ast.Attribute):
            name = rust_text(self.field(target.attr))
            return lines + [f"let new = {change(f'&world.get(&{own}, {name}).await?')};",
                            f"world.set(&{own}, {name}, new).await?;"]
        index = self.new("index")
        return lines + [f"let {index} = {self.value(target.slice)};",
                        f"let new = {change(f'&item(world, &{own}, &{index}).await?')};",
                        f"put_item(world, &{own}, &{index}, new).await?;"]

    def assign(self, target, value):
        """The lines of `target = value`."""
        if isinstance(target, ast.Name):
            kind, word = self.find(target.id)
            if self.in_scope(target.id):
                return [f"let {word} = {value};" if kind == "local" else f"let {word} = Shared::of({value});"]
            if target.id in self.fresh:
                mut = "mut " if self.fresh.pop(target.id) and kind == "local" else ""
                return [f"let {mut}{word} = {value};" if kind == "local" else f"let {word} = Shared::of({value});"]
            if kind == "local":
                return [f"{word} = {value};"]
            if kind == "shared":
                return [f"{word}.set({value});"]
            return [f"put_global(world, {rust_text(self.module.name)}, {rust_text(target.id)}, {value}).await?;"]
        if isinstance(target, ast.Attribute):
            own = self.ref(target.value)
            if self.is_simple(target.value):
                return [f"world.set({own}, {rust_text(self.field(target.attr))}, {value}).await?;"]
            new = self.new("new")
            return [f"let {new} = {value};", f"world.set({own}, {rust_text(self.field(target.attr))}, {new}).await?;"]
        if isinstance(target, ast.Subscript):
            if self.is_simple(target.value) and self.is_simple(target.slice):
                return [f"put_item(world, {self.ref(target.value)}, {self.ref(target.slice)}, {value}).await?;"]
            new = self.new("new")
            return [f"let {new} = {value};",
                    f"put_item(world, {self.ref(target.value)}, {self.ref(target.slice)}, {new}).await?;"]
        if isinstance(target, (ast.Tuple, ast.List)):
            parts = [self.new("part") for _ in target.elts]
            stars = [place for place, part in enumerate(target.elts) if isinstance(part, ast.Starred)]
            given = "&" + value if not value.endswith(".clone()") else "&" + value.removesuffix(".clone()")
            unpack = f"unpack_rest(world, {given}, {stars[0]})" if stars else f"unpack(world, {given})"
            lines = [f"let [{', '.join(parts)}] = {unpack}.await?;"]
            for part, name in zip(target.elts, parts):
                lines += self.assign(part.value if isinstance(part, ast.Starred) else part, name)
            return lines
        self.fail(target, f"no way to write a value into `{type(target).__name__}`")

    def is_simple(self, node):
        """Whether it makes no difference if Python reads this before or after the value."""
        return isinstance(node, ast.Constant) or isinstance(node, ast.Name) and self.find(node.id)[0] == "local"

    def do_Delete(self, node):
        lines = []
        for target in node.targets:
            if isinstance(target, ast.Name):
                if not self.find(target.id)[1].startswith("_"):  # else no line reads the name
                    lines += self.assign(target, "Val::None")
            elif isinstance(target, ast.Attribute):
                lines.append(f"remove_field(world, {self.ref(target.value)}, {rust_text(self.field(target.attr))}).await?;")
            elif isinstance(target, ast.Subscript):
                lines.append(f"remove_item(world, {self.ref(target.value)}, {self.ref(target.slice)}).await?;")
            else:
                self.fail(node, "no way to write this `del`")
        return lines

    def do_If(self, node):
        body, ends = self.body(node.body)
        lines = [f"if {self.test(node.test)} {{", *body, "}"]
        if not node.orelse:
            return lines, False
        other, other_ends = self.body(node.orelse)
        if len(node.orelse) == 1 and isinstance(node.orelse[0], ast.If) and other and other[0].startswith("if "):
            lines[-1] = "} else " + other[0]
            lines += other[1:]
        else:
            lines += ["else {", *other, "}"]
        return lines, ends and other_ends

    def loop(self, head, node, start=(), is_endless=False):
        """A loop. `else` of a loop runs when no `break` ended it."""
        label = "'" + self.new("whole") if node.orelse else None
        before, self.end = self.end, "{}" if is_endless else f"break {label} false" if label else "break"
        body, _ = self.body(node.body)
        self.end = before
        lines = [f"{head} {{", *start, *body, "}"]
        if not node.orelse:
            return lines
        other, _ = self.body(node.orelse)
        ended = self.new("is_ended")
        return [f"let {ended} = {label}: {{", *lines, "true };", f"if {ended} {{", *other, "}"]

    def do_While(self, node):
        if isinstance(node.test, ast.Constant) and node.test.value:
            node.orelse = []
            return self.loop("loop", node), "break" not in self.ways(node.body)
        return self.loop(f"while {self.test(node.test)}", node)

    def ways(self, nodes, in_loop=False):
        """How these lines can leave their block: `return`, and `break` and `continue` of a loop around them."""
        found = set()
        for node in nodes:
            word = type(node).__name__.lower()
            if word == "return" or word in ("break", "continue") and not in_loop:
                found.add(word)
            is_loop = isinstance(node, (ast.For, ast.While, ast.AsyncFor))
            if isinstance(node, (*FUNCTIONS, ast.ClassDef)):
                continue
            found |= self.ways(getattr(node, "body", ()), in_loop or is_loop)
            for part in (getattr(node, "orelse", ()), getattr(node, "finalbody", ())):
                found |= self.ways(part, in_loop)
            for handler in getattr(node, "handlers", ()):
                found |= self.ways(handler.body, in_loop)
        return found

    def do_For(self, node):
        each, thing = self.new("each"), self.new("thing")
        start = self.assign(node.target, thing)
        return [f"let mut {each} = Each::of(world, {self.ref(node.iter)}).await?;",
                *self.loop(f"while let Some({thing}) = {each}.next(world).await?", node, start)]

    def do_AsyncFor(self, node):
        each, thing = self.new("each"), self.new("thing")
        start = self.assign(node.target, thing)
        return [f"let mut {each} = Each::of_async(world, {self.ref(node.iter)}).await?;",
                *self.loop(f"while let Some({thing}) = {each}.next(world).await?", node, start)]

    def do_Break(self, node):
        return [f"{self.end};" if self.end else "return Ok(Flow::Break);"]

    def do_Continue(self, node):
        return ["continue;" if self.end else "return Ok(Flow::Continue);"]

    def inner_block(self, nodes):
        before, self.end = self.end, None
        code = self.nested(nodes)
        self.end = before
        return code

    def do_With(self, node):
        return self.with_items(node.items, node, "")

    def do_AsyncWith(self, node):
        return self.with_items(node.items, node, "_async")

    def with_items(self, items, node, end):
        scope, done = self.new("scope"), self.new("done")
        item, rest = items[0], items[1:]
        lines = [f"let {scope} = {self.value(item.context_expr)};"]
        enter = f"enter{end}(world, &{scope}).await?"
        if item.optional_vars:
            entered = self.new("entered")
            lines.append(f"let {entered} = {enter};")
            start = self.assign(item.optional_vars, entered)
        else:
            lines.append(f"{enter};")
            start = []
        before = self.in_block, self.end
        self.in_block, self.end = True, None
        if rest:
            body, ends = self.with_items(rest, node, end), False
        else:
            body, ends = self.body(node.body)
        self.in_block, self.end = before
        body = "\n".join([*start, *body] + ([] if ends else ["Ok(Flow::Next)"]))
        lines += [f"let {done} = block(async {{\n{body}\n}}).await;"]
        return lines + self.follow(f"leave{end}(world, &{scope}, {done}).await?", node.body)

    def do_Try(self, node):
        done = self.new("done")
        lines = [f"let mut {done} = block(async {{\n{self.inner_block(node.body)}\n}}).await;"]
        if node.handlers:
            error = self.new("error")
            lines.append(f"if let Err({error}) = &{done} {{")
            lines.append(f"let {error} = {error}.clone();")
            parts = []
            for handler in node.handlers:
                if handler.type is None:
                    test = None
                else:
                    test = f"takes(world, &{error}, {self.ref(handler.type)}).await?"
                self.errors.append(error)
                if self.places.pop(id(handler), None):
                    self.fresh[handler.name] = Names.of(*handler.body).stores[handler.name] > 0
                start = self.assign(ast.Name(handler.name, ast.Store()), f"Val::from({error}.clone())") if handler.name else []
                code = "\n".join([*start, f"{done} = block(async {{\n{self.inner_block(handler.body)}\n}}).await;"])
                self.errors.pop()
                parts.append((test, code))
            text = ""
            for test, code in parts:
                text += (f"if {test} " if test else "") + f"{{\n{code}\n}}"
                text += " else " if test else ""
            lines.append(text.removesuffix(" else "))
            lines.append("}")
            if node.orelse:
                lines[-1] = f"}} else if matches!({done}, Ok(Flow::Next)) {{"
        elif node.orelse:
            lines.append(f"if matches!({done}, Ok(Flow::Next)) {{")
        if node.orelse:
            lines += [f"{done} = block(async {{\n{self.inner_block(node.orelse)}\n}}).await;", "}"]
        if node.finalbody:
            end = self.new("end")
            code = f"block(async {{\n{self.inner_block(node.finalbody)}\n}}).await?"
            lines.append(f"let {end} = {code};" if self.ways(node.finalbody) else f"{code};")
            lines += self.follow(end, node.finalbody) if self.ways(node.finalbody) else []
        if lines[0].startswith(f"let mut {done}") and not any(f"{done} = " in line for line in lines[1:]):
            lines[0] = lines[0].replace("let mut ", "let ", 1)
        return lines + self.follow(f"{done}?", [*node.body, *(line for part in node.handlers for line in part.body), *node.orelse])

    def do_Raise(self, node):
        if node.exc is None:
            if not self.errors:
                self.fail(node, "`raise` without an error outside of `except`")
            return [f"return Err({self.errors[-1]}.clone());"]
        if node.cause:
            return [f"return Err(raised_from(world, {self.ref(node.exc)}, {self.ref(node.cause)}).await);"]
        return [f"return Err(raised(world, {self.ref(node.exc)}).await);"]

    def do_Assert(self, node):
        text = f"&{self.value(node.msg)}" if node.msg else None
        args = f"Args::new([{self.value(node.msg)}])" if text else "Args::default()"
        return [f"if !{self.paren(self.test(node.test))} {{",
                f"return Err(raised(world, &call(world, \"builtins:AssertionError\", {args}).await?).await);", "}"]

    def do_Import(self, node):
        lines = []
        for name in node.names:
            module = name.name if name.asname else name.name.split(".")[0]
            lines += self.assign(ast.Name(name.asname or module, ast.Store()), f"world.look_up({rust_text(module)}).await?")
        return lines

    def do_ImportFrom(self, node):
        module = self.absolute(node)
        lines = []
        for name in node.names:
            thing = f"{module}:{name.name}"
            real = importlib.import_module(module)
            if not hasattr(real, name.name) or isinstance(getattr(real, name.name), types.ModuleType) and \
                    getattr(real, name.name).__name__ == f"{module}.{name.name}":
                thing = f"{module}.{name.name}"
            lines += self.assign(ast.Name(name.asname or name.name, ast.Store()), f"world.look_up({rust_text(thing)}).await?")
        return lines

    def absolute(self, node):
        if not node.level:
            return node.module
        parts = self.module.package.split(".")
        base = parts[:len(parts) - node.level + 1]
        return ".".join([*base, *([node.module] if node.module else [])])

    def do_FunctionDef(self, node):
        value = self.closure(node, node.name)
        for decorator in reversed(node.decorator_list):
            if self.is_scope(decorator):
                continue
            value = f"world.call({self.ref(decorator)}, \"__call__\", Args::new([{value}])).await?"
        return self.assign(ast.Name(node.name, ast.Store()), value)

    do_AsyncFunctionDef = do_FunctionDef

    @staticmethod
    def is_scope(decorator):
        return ast.unparse(decorator).rpartition(".")[2] in ("contextmanager", "asynccontextmanager")

    def closure(self, node, short):
        name = f"{self.name}.<locals>.{short}"
        kinds = []
        if is_generator(node):
            kinds.append("async steps" if isinstance(node, ast.AsyncFunctionDef) else "steps")
        elif isinstance(node, ast.AsyncFunctionDef):
            kinds.append("async")
        if any(map(self.is_scope, getattr(node, "decorator_list", ()))):
            kinds.append("scope")
        rust = self.module.function(node, name, self.klass, self)
        args, params = node.args, []
        plain = [*args.posonlyargs, *args.args]
        defaults = [None] * (len(plain) - len(args.defaults)) + args.defaults
        for place, (arg, default) in enumerate(zip(plain, defaults)):
            params.append((arg.arg, "/" if place < len(args.posonlyargs) else "", default))
        if args.vararg:
            params.append((args.vararg.arg, "*", None))
        for arg, default in zip(args.kwonlyargs, args.kw_defaults):
            params.append((arg.arg, "=", default))
        if args.kwarg:
            params.append((args.kwarg.arg, "**", None))
        write = lambda name, kind, default: (f"Param {{ name: {rust_text(name)}, kind: {rust_text(kind)}, default: "
                                             + (f"Some({self.value(default)})" if default else "None") + " }")
        params = ", ".join(write(*param) for param in params)
        free = [name for name in sorted(free_names(node)) if self.knows(name) or self.in_scope(name)]
        shared = ", ".join(f"({rust_text(name)}, &{self.find(name)[1]})" for name in free)
        kinds = ", ".join(map(rust_text, kinds))
        return f"world.closure({rust_text(name)}, &[{kinds}], {rust}, vec![{params}], &[{shared}])"

    # Names.

    def in_scope(self, name):
        return any(name in scope for scope in self.scopes)

    def find(self, name):
        """What a name is: `local`, `shared` or `global`, and its Rust name."""
        for scope in reversed(self.scopes):
            if name in scope:
                return scope[name]
        if name in self.names.bound:
            return "shared" if name in self.shared else "local", self.rust[name]
        if name in self.free:
            return "shared", self.rust[name]
        return "global", name

    def field(self, name):
        """`__name` in a class is `_Class__name`."""
        if name.startswith("__") and not name.endswith("__") and self.klass:
            return f"_{self.klass.rpartition('.')[2].lstrip('_')}{name}"
        return name

    def real(self, node):
        """The Python value of `a.b.c`, when `a` is a module of the Python library. The store has its names."""
        parts = []
        while isinstance(node, ast.Attribute):
            parts.insert(0, node.attr)
            node = node.value
        if not isinstance(node, ast.Name) or self.find(node.id)[0] != "global":
            return None
        value = getattr(self.module.real, node.id, None)
        if not isinstance(value, types.ModuleType) or value.__name__.split(".")[0] not in sys.stdlib_module_names:
            return None
        while parts:
            try:
                value, last = getattr(value, parts[0]), value
            except AttributeError:
                return None
            if not isinstance(value, types.ModuleType):
                return f"{last.__name__}:{'.'.join(parts)}"
            parts.pop(0)
        return value.__name__

    # Values.

    def value(self, node):
        method = getattr(self, "of_" + type(node).__name__, None)
        if not method:
            self.fail(node, f"no way to write `{type(node).__name__}`")
        return method(node)

    def ref(self, node):
        """The value for a parameter `&Val`."""
        if isinstance(node, ast.Name):
            kind, word = self.find(node.id)
            if kind == "local":
                return f"&{word}"
        return "&" + self.value(node)

    @staticmethod
    def paren(code):
        return code if re.fullmatch(r"[\w.()&?:!]+", code) or code.startswith("matches!") else f"({code})"

    def test(self, node):
        """The value as a Rust `bool`."""
        if isinstance(node, ast.Constant):
            return "true" if node.value else "false"
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.Not):
            inner = self.test(node.operand)
            return f"!{self.paren(inner)}"
        if isinstance(node, ast.BoolOp):
            sign = " && " if isinstance(node.op, ast.And) else " || "
            return sign.join(self.paren(self.test(part)) if isinstance(part, (ast.BoolOp, ast.Compare)) else self.test(part)
                             for part in node.values)
        if isinstance(node, ast.Compare):
            return self.compare(node)
        code = self.ref(node)
        if code.startswith("&Val::Bool(") and code.endswith(")"):
            return code.removeprefix("&Val::Bool(")[:-1]  # only one part of the script writes this
        return f"world.is_true({code}).await?"

    def compare(self, node):
        if len(node.ops) == 1:
            return self.one_compare(node.ops[0], node.left, node.comparators[0])
        parts, words = [], [self.new("side") for _ in node.comparators]
        first = self.new("side")
        code = f"let {first} = {self.value(node.left)};\n"
        left = first
        for place, (operator, right) in enumerate(zip(node.ops, node.comparators)):
            word = words[place]
            code += f"let {word} = {self.value(right)};\n"
            code += f"if !({self.compared(operator, '&' + left, '&' + word, right)}) {{ break 'compare false; }}\n"
            left = word
        return f"'compare: {{\n{code}true\n}}"

    def one_compare(self, operator, left, right):
        if isinstance(operator, (ast.Is, ast.IsNot)):
            sign = "!" if isinstance(operator, ast.IsNot) else ""
            if isinstance(right, ast.Constant) and right.value is None:
                is_local = isinstance(left, ast.Name) and self.find(left.id)[0] == "local"
                own = self.ref(left)[1:] if is_local else self.value(left)
                return f"{sign}{own}.is_none()"
            if isinstance(right, ast.Constant) and isinstance(right.value, bool):
                return f"{sign}matches!({self.value(left)}, Val::Bool({str(right.value).lower()}))"
        return self.compared(operator, self.ref(left), self.ref(right), right)

    def compared(self, operator, left, right, node):
        if isinstance(operator, (ast.Is, ast.IsNot)):
            return ("!" if isinstance(operator, ast.IsNot) else "") + f"is_same({left}, {right})"
        if isinstance(operator, (ast.Eq, ast.NotEq)):
            return ("!" if isinstance(operator, ast.NotEq) else "") + f"equal(world, {left}, {right}).await?"
        if isinstance(operator, (ast.In, ast.NotIn)):
            # Python looks at the left side first. It has no effect on the right side in Hermes.
            return ("!" if isinstance(operator, ast.NotIn) else "") + f"contains(world, {right}, {left}).await?"
        return f"ordered(world, {left}, {right}, std::cmp::Ordering::{ORDERS[type(operator)]}).await?"

    def of_Constant(self, node):
        value = node.value
        if value is None:
            return "Val::None"
        if value is Ellipsis:
            return 'world.look_up("builtins:Ellipsis").await?'
        if isinstance(value, bool):
            return f"Val::Bool({str(value).lower()})"
        if isinstance(value, int):
            return f"Val::Int({value:_})" if abs(value) > 9999 else f"Val::Int({value})"
        if isinstance(value, float):
            return "Val::Float(f64::INFINITY)" if value == float("inf") else f"Val::Float({value!r})"
        if isinstance(value, str):
            return f"text({rust_text(value)})"
        if isinstance(value, bytes):
            return f"Val::from(vec![{', '.join(map(str, value))}])" if value else "Val::from(Vec::new())"
        self.fail(node, f"no way to write {value!r}")

    def of_Name(self, node):
        kind, word = self.find(node.id)
        if kind == "local":
            return f"{word}.clone()"
        if kind == "shared":
            return f"{word}.get()"
        if hasattr(self.module.real, node.id) or node.id in ("__name__", "__file__"):
            value = getattr(self.module.real, node.id)
            if node.id == "__name__":
                return f"text({rust_text(self.module.name)})"
            if isinstance(value, types.ModuleType) and value.__name__.split(".")[0] in sys.stdlib_module_names:
                return f"world.look_up({rust_text(value.__name__)}).await?"
            return f"world.look_up({rust_text(f'{self.module.name}:{node.id}')}).await?"
        if hasattr(builtins, node.id):
            return f"world.name({rust_text(f'builtins:{node.id}')})?"
        if re.search(rf"(global {node.id}\b|^{node.id}\b)", self.module.path.read_text(), re.MULTILINE):
            return f"world.look_up({rust_text(f'{self.module.name}:{node.id}')}).await?"
        if any(isinstance(part, ast.Name) and part.id == node.id and isinstance(part.ctx, ast.Store) or
               isinstance(part, ast.alias) and (part.asname or part.name) == node.id for part in self.module.outside()):
            return f"unknown({rust_text(node.id)})?"  # only another system has it, such as `msvcrt`
        self.fail(node, f"nobody knows the name `{node.id}`")

    def of_Attribute(self, node):
        if name := self.real(node):
            return f"world.look_up({rust_text(name)}).await?"
        path, own = [self.field(node.attr)], node.value
        while isinstance(own, ast.Attribute) and not self.real(own):
            path.insert(0, self.field(own.attr))
            own = own.value
        return f"world.get({self.ref(own)}, {rust_text('.'.join(path))}).await?"

    def of_Subscript(self, node):
        return f"item(world, {self.ref(node.value)}, {self.ref(node.slice)}).await?"

    def of_Slice(self, node):
        parts = (self.value(part) if part else "Val::None" for part in (node.lower, node.upper, node.step))
        return f"slice(world, {', '.join(parts)}).await?"

    def of_NamedExpr(self, node):
        lines = "\n".join(self.assign(node.target, self.value(node.value)))
        return f"{{ {lines} {self.of_Name(ast.Name(node.target.id, ast.Load()))} }}"

    def of_Await(self, node):
        return f"world.wait({self.value(node.value)}).await?"

    def of_Yield(self, node):
        return f"locals.give({self.value(node.value) if node.value else 'Val::None'}).await?"

    def of_YieldFrom(self, node):
        each, thing = self.new("each"), self.new("thing")
        return (f"{{ let mut {each} = Each::of(world, {self.ref(node.value)}).await?;\n"
                f"while let Some({thing}) = {each}.next(world).await? {{ locals.give({thing}).await?; }} Val::None }}")

    def of_Lambda(self, node):
        return self.closure(node, "<lambda>")

    def of_IfExp(self, node):
        return f"if {self.test(node.test)} {{ {self.value(node.body)} }} else {{ {self.value(node.orelse)} }}"

    def of_BoolOp(self, node):
        if all(isinstance(part, ast.Compare) or isinstance(part, ast.UnaryOp) and isinstance(part.op, ast.Not)
               for part in node.values):
            return f"Val::Bool({self.test(node)})"
        code = self.value(node.values[-1])
        for part in reversed(node.values[:-1]):
            first = self.new("first")
            sides = (code, first) if isinstance(node.op, ast.And) else (first, code)
            code = (f"{{ let {first} = {self.value(part)};\n"
                    f"if world.is_true(&{first}).await? {{ {sides[0]} }} else {{ {sides[1]} }} }}")
        return code

    def of_Compare(self, node):
        return f"Val::Bool({self.compare(node)})"

    def of_UnaryOp(self, node):
        if isinstance(node.op, ast.Not):
            return f"Val::Bool({self.test(node)})"
        if isinstance(node.op, ast.USub):
            if isinstance(node.operand, ast.Constant):
                return self.of_Constant(ast.Constant(-node.operand.value))
            return f"negative(world, {self.ref(node.operand)}).await?"
        if isinstance(node.op, ast.Invert):
            return f"inverted({self.ref(node.operand)})?"
        return self.value(node.operand)

    def of_BinOp(self, node):
        return f"op(world, Op::{OPERATORS[type(node.op)]}, {self.ref(node.left)}, {self.ref(node.right)}).await?"

    def many(self, nodes):
        """A `Vec` with the values."""
        if not any(isinstance(node, ast.Starred) for node in nodes):
            return f"vec![{', '.join(map(self.value, nodes))}]"
        all_ = self.new("all")
        lines = [f"let mut {all_} = Vec::new();"]
        for node in nodes:
            if isinstance(node, ast.Starred):
                lines.append(f"{all_}.extend(world.items({self.ref(node.value)}).await?);")
            else:
                lines.append(f"{all_}.push({self.value(node)});")
        return "{ " + "\n".join(lines) + f"\n{all_} }}"

    def of_List(self, node):
        return f"list({self.many(node.elts)})"

    def of_Tuple(self, node):
        many = self.many(node.elts)
        return f"Val::tuple({many[4:] if many.startswith('vec![') else many})"

    def of_Set(self, node):
        return f"set(world, {self.many(node.elts)}).await?"

    def of_Dict(self, node):
        if not node.keys:
            return "NewDict::default().done()"
        new = self.new("new")
        lines = [f"let {new} = NewDict::default();"]
        for key, value in zip(node.keys, node.values):
            if key is None:
                lines.append(f"{new}.all({self.ref(value)}, world).await?;")
            else:
                lines.append(f"{new}.put({self.value(key)}, {self.value(value)});")
        return "{ " + "\n".join(lines) + f"\n{new}.done() }}"

    def of_JoinedStr(self, node):
        parts = self.new("shown")
        lines = [f"let mut {parts} = String::new();"]
        for part in node.values:
            if isinstance(part, ast.Constant):
                lines.append(f"{parts}.push_str({rust_text(part.value)});")
                continue
            form = {-1: " ", 115: "s", 114: "r", 97: "a"}[part.conversion]
            if part.format_spec is None:
                rule = '""'
            elif all(isinstance(piece, ast.Constant) for piece in part.format_spec.values):
                rule = rust_text("".join(piece.value for piece in part.format_spec.values))
            else:
                rule = f"&{self.of_JoinedStr(part.format_spec)}.to_text()"
            lines.append(f"{parts} += &shown(world, {self.ref(part.value)}, '{form}', {rule}).await?;")
        if len(lines) == 1:
            return 'text("")'
        return "{ " + "\n".join(lines) + f"\nVal::from({parts}) }}"

    # Comprehensions.

    def loops(self, loops, inside, node):
        """The nested loops of a comprehension around the lines that `inside` gives."""
        loop, rest = loops[0], loops[1:]
        if loop.is_async:
            self.fail(node, "`async for` in a list")
        each, thing = self.new("each"), self.new("thing")
        first = f"let mut {each} = Each::of(world, {self.ref(loop.iter)}).await?;"
        own = {}
        for name in ast.walk(loop.target):
            if isinstance(name, ast.Name):
                word = self.word(name.id, [*self.rust.values(), *(word for scope in self.scopes for _, word in scope.values())])
                parts = [*loop.ifs, *(part for other in rest for part in (other.iter, *other.ifs)), node]
                inner = [part for tree in parts for part in ast.walk(tree) if isinstance(part, FUNCTIONS)]
                is_shared = any(name.id in free_names(part) for part in inner)
                used = Names.of(*(line for line in parts if not isinstance(line, ast.Tuple)), *getattr(node, "elts", ())).every()
                own[name.id] = ("shared" if is_shared else "local", word if name.id in used else "_" + word)
        self.scopes.append(own)
        lines = self.assign(loop.target, thing)
        for test in loop.ifs:
            lines += [f"if !{self.paren(self.test(test))} {{ continue; }}"]
        lines += self.loops(rest, inside, node) if rest else inside()
        self.scopes.pop()
        return [first, f"while let Some({thing}) = {each}.next(world).await? {{", *lines, "}"]

    def collect(self, node):
        """A `Vec` with the values of a comprehension."""
        all_ = self.new("all")
        inside = lambda: [f"{all_}.push({self.value(node.elt)});"]
        lines = self.comprehend(node.generators, inside, node.elt)
        return "{ " + "\n".join([f"let mut {all_} = Vec::new();", *lines, all_]) + " }"

    def comprehend(self, loops, inside, node):
        return self.loops(loops, inside, node)

    def of_ListComp(self, node):
        return f"list({self.collect(node)})"

    def of_SetComp(self, node):
        return f"set(world, {self.collect(node)}).await?"

    def of_GeneratorExp(self, node):
        return f"world.iterator(&list({self.collect(node)})).await?"

    def of_DictComp(self, node):
        new = self.new("new")
        inside = lambda: [f"{new}.put({self.value(node.key)}, {self.value(node.value)});"]
        lines = self.comprehend(node.generators, inside, ast.Tuple([node.key, node.value]))
        return "{ " + "\n".join([f"let {new} = NewDict::default();", *lines, f"{new}.done()"]) + " }"

    def short(self, node, name):
        """`any`, `all` and `next` of a comprehension stop at the first value that decides."""
        found, comprehension = self.new("found"), node.args[0]
        label = "'" + self.new("search")
        if name == "next":
            inside = lambda: [f"{found} = Some({self.value(comprehension.elt)});", f"break {label};"]
            start = f"let mut {found} = None;"
            if len(node.args) == 2:
                end = f"match {found} {{ Some({found}) => {found}, None => {self.value(node.args[1])} }}"
            else:
                end = f"match {found} {{ Some({found}) => {found}, None => return Err(Error::with_args(\"builtins:StopIteration\", Vec::new())) }}"
        else:
            is_any = name == "any"
            test = lambda: self.test(comprehension.elt) if is_any else "!" + self.paren(self.test(comprehension.elt))
            inside = lambda: [f"if {test()} {{", f"{found} = {str(is_any).lower()};",
                              f"break {label};", "}"]
            start, end = f"let mut {found} = {str(not is_any).lower()};", found
        lines = self.comprehend(comprehension.generators, inside, comprehension.elt)
        lines = [lines[0], f"{label}: {lines[1]}", *lines[2:]]
        return "{ " + "\n".join([start, *lines, end]) + " }"

    # Calls.

    def of_Call(self, node):
        function = node.func
        if isinstance(function, ast.Name) and self.find(function.id)[0] == "global" \
                and not hasattr(self.module.real, function.id):
            if function.id == "super" and not node.args:
                first = self.names.params[0]
                own = f"world.class_value({rust_text(f'{self.module.name}:{self.klass}')})"
                return f"call(world, \"builtins:super\", Args::new([{own}, {self.of_Name(ast.Name(first, ast.Load()))}])).await?"
            is_lazy = node.args and isinstance(node.args[0], ast.GeneratorExp)
            if function.id in ("any", "all") and is_lazy:
                return f"Val::Bool({self.short(node, function.id)})"
            if function.id == "next" and is_lazy:
                return self.short(node, "next")
            if function.id == "isinstance":
                return f"Val::Bool({self.is_instance(node)})"
            if function.id == "locals" and self.is_first(node):
                new = self.new("new")
                lines = [f"{new}.put(text({rust_text(name)}), {self.of_Name(ast.Name(name, ast.Load()))});" for name in self.names.params]
                return "{ " + "\n".join([f"let {new} = NewDict::default();", *lines, f"{new}.done()"]) + " }"
            if function.id == "globals":
                return f"world.get(&world.name({rust_text(self.module.name)})?, \"__dict__\").await?"
            if function.id in ("locals", "eval", "exec", "vars") and not node.args:
                self.fail(node, f"`{function.id}()`")
            return f"call(world, {rust_text(f'builtins:{function.id}')}, {self.args(node)}).await?"
        if isinstance(function, ast.Attribute):
            if ast.unparse(function.value) == "object" and self.find("object")[0] == "global":
                return f"call(world, {rust_text(f'builtins:object.{function.attr}')}, {self.args(node)}).await?"
            if name := self.real(function):
                return f"call(world, {rust_text(name)}, {self.args(node)}).await?"
            if function.attr == "maketrans":  # a function of the class, and each text has it too
                return f"call(world, \"builtins:str.maketrans\", {self.args(node)}).await?"
            return f"world.call({self.ref(function.value)}, {rust_text(self.field(function.attr))}, {self.args(node)}).await?"
        if isinstance(function, ast.Name) and self.find(function.id)[0] == "global":
            return f"call(world, {rust_text(f'{self.module.name}:{function.id}')}, {self.args(node)}).await?"
        return f"world.call({self.ref(function)}, \"__call__\", {self.args(node)}).await?"

    def is_first(self, node):
        """Whether it is in the first line of the function, where the parameters are all names that have a value."""
        body = self.node.body
        is_text = isinstance(body[0], ast.Expr) and isinstance(body[0].value, ast.Constant)
        return any(part is node for part in ast.walk(body[1 if is_text else 0]))

    def is_instance(self, node):
        return f"world.is_instance({self.ref(node.args[0])}, {self.ref(node.args[1])}).await?"

    def args(self, node):
        if not node.args and not node.keywords:
            return "Args::default()"
        eager = [self.eager(arg) for arg in node.args]
        stars = [place for place, arg in enumerate(node.args) if isinstance(arg, ast.Starred)]
        first = stars[0] if stars else len(eager)
        code = f"Args::new([{', '.join(eager[:first])}])" if first else "Args::default()"
        for arg, value in zip(node.args[first:], eager[first:]):
            code += f".all({self.ref(arg.value)}, world).await?" if isinstance(arg, ast.Starred) else f".and({value})"
        is_log = isinstance(node.func, ast.Attribute) and self.errors
        for keyword in node.keywords:
            if keyword.arg is None:
                code += f".all_named({self.ref(keyword.value)}, world).await?"
            elif is_log and keyword.arg == "exc_info" and isinstance(keyword.value, ast.Constant) and keyword.value.value:
                code += f".with(\"exc_info\", {self.errors[-1]}.clone())"
            else:
                code += f".with({rust_text(keyword.arg)}, {self.value(keyword.value)})"
        if is_log and node.func.attr == "exception" and not any(word.arg == "exc_info" for word in node.keywords):
            code += f".with(\"exc_info\", {self.errors[-1]}.clone())"
        return code

    def eager(self, node):
        if isinstance(node, ast.Starred):
            return ""
        return f"list({self.collect(node)})" if isinstance(node, ast.GeneratorExp) else self.value(node)


def file_name(module):
    return re.sub(r"_+", "_", module.replace(".", "_")).strip("_")


def modules(names):
    """The modules, with those inside of `name.*`."""
    for name in names:
        if not name.endswith(".*"):
            yield name
            continue
        for path in sorted((HERMES / name[:-2].replace(".", "/")).rglob("*.py")):
            yield path.relative_to(HERMES).as_posix().removesuffix(".py").removesuffix("/__init__").replace("/", ".")


def find(name):
    """The object with this name, such as `cron.jobs:load_jobs`, or `None`."""
    module, _, path = name.partition(":")
    try:
        return functools.reduce(getattr, path.split("."), importlib.import_module(module))
    except (AttributeError, ImportError, ValueError):
        return None


def real_name(name):
    """The name of a function in the module that has its code. Other modules can import it."""
    thing, (module, _, path) = find(name), name.partition(":")
    return name if thing is None else f"{getattr(thing, '__module__', module)}:{getattr(thing, '__qualname__', path)}"


def leave_out(modules, folder):
    """Leaves out the functions that nobody asks for. All methods of a class stay when somebody names the class, because a
    call does not say the class of its object."""
    texts = [path.read_text() for part in ("crates", "src") for path in (KIT.parent / part).rglob("*.rs")
             if folder.resolve() not in path.parents]
    words = set(re.findall(r'"([\w.]+(?::[\w.<>]+)?)"', "\n".join(texts)))
    # The Rust code of a function has the names of the functions that it calls.
    codes, classes = {}, {}
    for module in modules:
        for name, _, code in module.functions:
            owner = name.split(".<locals>")[0]
            if owner not in codes and "." in owner.split(":")[1] and "<lambda>" not in owner:
                classes.setdefault(owner.rpartition(".")[0], []).append(owner)
            codes.setdefault(owner, []).append(code)
    outside = {f"{module.name}:{node.id}" for module in modules for node in module.outside() if isinstance(node, ast.Name)}
    todo = {name for name in codes if "<lambda>" in name or name.split(":")[1] in words}
    todo |= {real_name(name) for name in words | outside if ":" in name and name.split(":")[1]}
    kept = set()
    while todo:
        name = todo.pop()
        if name in kept:
            continue
        kept.add(name)
        for code in codes.get(name, ()):
            names = re.findall(r'"([\w.]+:[\w.]+)"', code)
            todo |= {real_name(text) for text in names}
            # A name can also be a module, such as `_inbox` in `_inbox.is_inbox_token(part)`.
            called = [thing for thing in map(find, names) if isinstance(thing, types.ModuleType)]
            words_of_code = re.findall(r'"(\w+)"', code) if called else ()
            todo |= {real_name(f"{module.__name__}:{word}") for module in called for word in words_of_code if hasattr(module, word)}
        module, path = name.split(":", 1)
        thing = getattr(sys.modules.get(module), path, None)
        if isinstance(thing, type):
            todo.update(classes.get(name, ()), (f"{base.__module__}:{base.__qualname__}" for base in thing.__mro__))
    for module in modules:
        module.functions = [part for part in module.functions if part[0].split(".<locals>")[0] in kept]


def write(folder, names, done):
    folder.mkdir(parents=True, exist_ok=True)
    files = {}
    wanted, is_done = [name for name in names if name != ASKED], done.__contains__
    if BEHIND in names:
        behind = {line for name in names if name != BEHIND for line in (KIT / f"lists/{name}.txt").read_text().split()}
        wanted, is_done = sorted({name.partition(":")[0] for name in behind}), lambda name: name not in behind
    all_modules = [Module(name, is_done).read() for name in modules(wanted)]
    if ASKED in names:
        leave_out(all_modules, folder)
    short = Counter(file_name(module.name.split(".", 1)[-1]) for module in all_modules)
    for module in all_modules:
        file = file_name(module.name.split(".", 1)[-1])
        # Two modules can have the same last part, such as `hermes_cli.config` and `terminal_backends.config`, or the same
        # name without `_`, such as `authority.runtime` and `authority._runtime`.
        file = file if short[file] == 1 else file_name(module.name)
        while file in files:
            file += "_too"
        if module.functions:
            files[file] = module.write()
    for path in folder.glob("*.rs"):
        if path.stem not in files:
            path.unlink()
    for file, code in files.items():
        (folder / f"{file}.rs").write_text(code)
    known = sorted(files)
    lines = ["//! Functions of Hermes that `test-kit/port.py` wrote. Change the script and not these files.", "//!", FROM + " ".join(names)]
    lines += ["", "#![allow(", *(f"    {name}," for name in ALLOWED), '    reason = "a script writes these files, line by line from Python"', ")]", ""]
    lines += [f"mod {file};" for file in known]
    lines += ["", "use ferrmes_objects::Names;", "", "/// All names of this folder.",
              f"pub static NAMES: &[Names] = &[{', '.join(f'{file}::NAMES' for file in known)}];", ""]
    (folder / "mod.rs").write_text("\n".join(lines))
    subprocess.run(["rustfmt", "--edition", "2024", str(folder / "mod.rs")], check=True)


def main():
    folders = [Path(name).resolve() for name in sys.argv[1:] if "/" in name]
    names = [name for name in sys.argv[1:] if "/" not in name]
    if not folders or names and len(folders) > 1:
        sys.exit(__doc__)
    sys.path.insert(0, str(HERMES))
    done = pieces.in_rust(without=folders)
    for folder in folders:
        known = names or re.search(rf"^{re.escape(FROM)}(.*)", (folder / "mod.rs").read_text(), re.MULTILINE)[1].split()
        write(folder, known, done)


if __name__ == "__main__":
    main()
