#!/usr/bin/env python3
"""Counts which functions of the Hermes gateway are in Rust, and writes the table into PORTING.md.

`--write` also writes `src/gateway/program/hermes.tsv`, which has a check sum for each module of the gateway. ferrmes gives
a module to Rust only if the installed Hermes has the same one.

usage: pieces.py [--write] [--files PIECE]

`lists/pieces.tsv` gives each Hermes module to one piece: the first pattern that fits counts. The Rust functions are
the entries of the rule lists in `crates/`, and those that a comment names: `gateway.chat_mute:is_muted` of Hermes.
That is a function that only other Rust code calls, so it has no entry. In a module of `lists/whole_modules.txt` all
functions count. A gateway cannot reach the functions of `lists/not_reached.tsv`, and it never runs a function whose
body is only `...`: they are in the first number, but not in the second one. `--files` prints the modules of one piece, with their lines and the number of their functions.
"""
import argparse
import ast
import collections
import fnmatch
import hashlib
import re
import sys
from pathlib import Path

KIT = Path(__file__).resolve().parent
HERMES, PORTING = KIT / "hermes", KIT.parent / "PORTING.md"
SUMS = KIT.parent / "src/gateway/program/hermes.tsv"
BEGIN, END = "<!-- test-kit/pieces.py writes this table -->\n", "<!-- end of the table -->\n"
BEGIN_LIST, END_LIST = "<!-- test-kit/pieces.py writes this list -->\n", "<!-- end of the list -->\n"


def functions(path):
    """The names of the functions and methods of a module. A function in a function is a part of the outer one, and those
    under `if TYPE_CHECKING:` do not exist while a program runs."""
    todo, names = [("", node) for node in ast.parse(path.read_text()).body], []
    while todo:
        owner, node = todo.pop()
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            names.append(owner + (node.name if node.name != "_" else method(node)))
        elif isinstance(node, ast.If) and ast.unparse(node.test).endswith("TYPE_CHECKING"):
            continue
        elif isinstance(node, (ast.ClassDef, ast.If, ast.Try)):
            owner += f"{node.name}." if isinstance(node, ast.ClassDef) else ""
            todo += [(owner, part) for part in node.body]
    return names


def stubs(path):
    """The names of the functions without code: `...` as the only line, with or without a text about it."""
    empty = set()
    for node in ast.walk(ast.parse(path.read_text())):
        if isinstance(node, ast.ClassDef):
            for part in node.body:
                lines = [line for line in getattr(part, "body", []) if isinstance(part, (ast.FunctionDef, ast.AsyncFunctionDef))]
                texts = [line.value.value for line in lines if isinstance(line, ast.Expr) and isinstance(line.value, ast.Constant)]
                if lines and len(texts) == len(lines) and texts[-1] is ...:
                    empty.add(f"{node.name}.{part.name}")
    return empty


def between(text, begin, end, new):
    before, _, rest = text.partition(begin)
    return before + begin + new + end + rest.partition(end)[2]


def method(node):
    """The name of a function `_` of the terminal server: with the method that it answers, as in a rule."""
    calls = (line.args[0] for line in node.decorator_list if isinstance(line, ast.Call) and line.args)
    names = [name.value for name in calls if isinstance(name, ast.Constant) and isinstance(name.value, str)]
    # This decorator has only the last part of the name.
    first = "mcp.servers." if any(ast.unparse(line).startswith("_mcp_rpc(") for line in node.decorator_list) else ""
    return ".".join(["_", *(first + name for name in names[:1])])


def macros(path):
    """The macros that write the first part of a name, such as `concat!("gateway.run:", $name)`."""
    first = r"macro_rules! (\w+) \{\s*\(\$name:literal\) => \{\s*concat!\(([^$]+)\$name"
    return {macro: "".join(re.findall(r"[\w.:]+", parts)) for macro, parts in re.findall(first, path.read_text())} if path.exists() else {}


def writers(path):
    """The macros that write a whole entry of a list, with the first part of the names that they write."""
    parts = re.findall(r"macro_rules! (\w+) \{(.*?)^\}", path.read_text(), re.DOTALL | re.MULTILINE) if path.exists() else []
    firsts = {macro: re.search(r"concat!\(\s*\"([\w.]+:[\w.]*)\",\s*\$name\s*\)", body) for macro, body in parts}
    return {macro: first[1] for macro, first in firsts.items() if first}


def in_rust(without=(), comments_in=()):
    """The functions that Rust has, as `module:Class.function`. The files in the folders `without` do not count. A function that
    only a comment names has no name in the store. So with `comments_in` such a comment counts only in these folders."""
    names = set()
    for path in (KIT.parent / "crates").rglob("*.rs"):
        if any(folder in path.parents for folder in without):
            continue
        code = path.read_text()
        names |= set(re.findall(r"(?:Rule::\w+|\w+!)\(\s*\"([\w.]+:[\w.]+)\"", code))
        if not comments_in or any(folder in path.parents for folder in comments_in):
            names |= set(re.findall(r"`([\w.]+:[\w.]+)` of Hermes", code))
        # A line of the list of a library, such as `("shlex:quote", quick!(quote))`.
        names |= set(re.findall(r"^\s*\(\s*\"([\w.]+:[\w.]+)\",\s*(?:calls|quick)!\(", code, re.MULTILINE))
        constants = dict(re.findall(r"^const (\w+): &str = \"([\w.]+:[\w.]+)\";", code, re.MULTILINE))
        names |= {constants.get(name, "") for name in re.findall(r"(?:Rule::\w+|\w+!)\(\s*([A-Z_]+),", code)}
        # A macro of the file or of its folder can write the first part of all names, and then the list has only their ends.
        first = re.search(r"concat!\(\s*\"([\w.]+:[\w.]*)\",\s*\$name\s*\)", code)
        of_file = writers(path.parent / "mod.rs") | writers(path)
        for macro, name in re.findall(r"^    (\w+)!\(\s*\"([\w.]+)\"", code, re.MULTILINE):
            if macro in of_file or first:
                names.add(of_file.get(macro, first[1] if first else "") + name)
        # A macro of the file or of its folder can also write the first part of one name.
        firsts = macros(path.parent / "mod.rs") | macros(path)
        firsts["concat"] = ""
        for macro, parts in re.findall(r"(?:Rule::\w+|\w+!)\(\s*(\w+)!\(([\s\w.:\",]+)\)", code):
            names.add(firsts.get(macro, "") + "".join(re.findall(r"[\w.:]+", parts)))
        # A name that the file needs more than once is a constant.
        for name, macro, text in re.findall(r"const (\w+): &str =\s*(?:(\w+)!\()?\s*\"([\w.:]+)\"", code):
            if re.search(rf"(?:Rule::\w+|\w+!)\(\s*{name}\b", code):
                names.add(firsts.get(macro, "") + text)
    return names - {""}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--files", metavar="PIECE")
    options = parser.parse_args()
    lines = (KIT / "lists" / "pieces.tsv").read_text().splitlines()
    patterns = [line.split("\t") for line in lines if line and not line.startswith("#")]
    pieces, sums = {piece: [] for _, piece in patterns}, ""
    for folder in ("gateway", "tui_gateway", "plugins/platforms"):
        for path in sorted((HERMES / folder).rglob("*.py")):
            name = path.relative_to(HERMES).as_posix()
            piece = next((piece for pattern, piece in patterns if fnmatch.fnmatchcase(name, pattern)), None)
            if piece is None:
                sys.exit(f"{name} has no piece in lists/pieces.tsv")
            pieces[piece].append((name, len(path.read_text().splitlines()), functions(path)))
            module = name.removesuffix(".py").removesuffix("/__init__").replace("/", ".")
            sums += f"{module}\t{hashlib.sha256(path.read_bytes()).hexdigest()[:16]}\n"
    if options.files:
        for name, size, functions_of_it in pieces[options.files]:
            print(f"{size:6} lines {len(functions_of_it):4} functions  {name}")
        return
    names = in_rust()
    whole = set((KIT / "lists" / "whole_modules.txt").read_text().split())
    rust = collections.defaultdict(set)
    for name in names:
        module, _, function = name.partition(":")
        rust[module.replace(".", "/")].add(function)
    reasons = [line.split("\t") for line in (KIT / "lists" / "not_reached.tsv").read_text().splitlines()[1:]]
    left_out = {name for name, _ in reasons}
    table = "| Piece | Hermes files | Lines | Functions | In Rust | A gateway can reach | In Rust |\n"
    table += "| --- | ---: | ---: | ---: | ---: | ---: | ---: |\n"
    sums_of_all = [0] * 6
    for piece, modules in pieces.items():
        numbers = [len(modules), sum(m[1] for m in modules), 0, 0, 0, 0]
        for name, _, functions_of_it in modules:
            module = name.removesuffix(".py").removesuffix("/__init__")
            empty = stubs(HERMES / name)
            for function in functions_of_it:
                is_reached = function not in empty and f"{module.replace('/', '.')}:{function}" not in left_out
                is_rust = name in whole or function in rust[module]
                for index, yes in enumerate((True, is_rust, is_reached, is_reached and is_rust), 2):
                    numbers[index] += yes
        sums_of_all = [a + b for a, b in zip(sums_of_all, numbers)]
        table += f"| {piece} | " + " | ".join(f"{number:,}" for number in numbers) + " |\n"
    table += "| **All** | " + " | ".join(f"{number:,}" for number in sums_of_all) + " |\n"
    print(table, end="")
    if options.write:
        kinds = collections.defaultdict(lambda: collections.defaultdict(list))
        for name, reason in reasons:
            module, _, function = name.partition(":")
            kind = "Only the older server alone answers the request." if " alone answers " in reason else reason
            kinds[kind][module].append(function)
        text = ""
        for kind, modules in kinds.items():
            text += f"\n**{kind}**\n\n"
            text += "".join(f"- `{module}`: {', '.join(names)}\n" for module, names in modules.items())
        porting = between(PORTING.read_text(), BEGIN, END, table)
        PORTING.write_text(between(porting, BEGIN_LIST, END_LIST, text + "\n"))
        SUMS.write_text(sums)


if __name__ == "__main__":
    main()
