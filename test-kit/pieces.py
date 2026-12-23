#!/usr/bin/env python3
"""Counts which functions of the Hermes gateway are in Rust, and writes the table into PORTING.md.

usage: pieces.py [--write] [--files PIECE]

`lists/pieces.tsv` gives each Hermes module to one piece: the first pattern that fits counts. The Rust functions are
the entries of the rule lists in `src/gateway/`, and those that a comment names: `gateway.chat_mute:is_muted` of Hermes.
That is a function that only other Rust code calls, so it has no entry. In a module of `lists/whole_modules.txt` all
functions count. `--files` prints the modules of one piece, with their lines and the
number of their functions.
"""
import argparse
import ast
import collections
import fnmatch
import re
import sys
from pathlib import Path

KIT = Path(__file__).resolve().parent
HERMES, PORTING = KIT / "hermes", KIT.parent / "PORTING.md"
BEGIN, END = "<!-- test-kit/pieces.py writes this table -->\n", "<!-- end of the table -->\n"


def functions(path):
    """The functions and methods of a module. A function in a function is a part of the outer one."""
    todo, count = list(ast.parse(path.read_text()).body), 0
    while todo:
        node = todo.pop()
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            count += 1
        elif isinstance(node, (ast.ClassDef, ast.If, ast.Try)):
            todo += node.body
    return count


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--files", metavar="PIECE")
    options = parser.parse_args()
    lines = (KIT / "lists" / "pieces.tsv").read_text().splitlines()
    patterns = [line.split("\t") for line in lines if line and not line.startswith("#")]
    pieces = {piece: [] for _, piece in patterns}
    for folder in ("gateway", "tui_gateway", "plugins/platforms"):
        for path in sorted((HERMES / folder).rglob("*.py")):
            name = path.relative_to(HERMES).as_posix()
            piece = next((piece for pattern, piece in patterns if fnmatch.fnmatchcase(name, pattern)), None)
            if piece is None:
                sys.exit(f"{name} has no piece in lists/pieces.tsv")
            pieces[piece].append((name, len(path.read_text().splitlines()), functions(path)))
    if options.files:
        for name, size, count in pieces[options.files]:
            print(f"{size:6} lines {count:4} functions  {name}")
        return
    names = set()
    for path in (KIT.parent / "src" / "gateway").rglob("*.rs"):
        code = path.read_text()
        names |= set(re.findall(r"(?:Rule::plain|Rule::flow|method!|command!|function!)\(\s*\"([\w.]+:[\w.]+)\"", code))
        names |= set(re.findall(r"`([\w.]+:[\w.]+)` of Hermes", code))
        # A macro of the file can write the name of the module, and then the list has only the names of the functions.
        if module := re.search(r"concat!\(\"([\w.]+):\", \$name\)", code):
            names |= {f"{module[1]}:{name}" for name in re.findall(r"^    \w+!\(\s*\"([\w.]+)\"", code, re.MULTILINE)}
    whole = set((KIT / "lists" / "whole_modules.txt").read_text().split())
    rust = collections.Counter(name.partition(":")[0].replace(".", "/") for name in names)
    table = "| Piece | Hermes files | Lines | Functions | In Rust |\n| --- | ---: | ---: | ---: | ---: |\n"
    for piece, modules in pieces.items():
        done = sum(count if name in whole else rust[name.removesuffix(".py").removesuffix("/__init__")]
                   for name, _, count in modules)
        table += f"| {piece} | {len(modules)} | {sum(m[1] for m in modules):,} | {sum(m[2] for m in modules):,} | {done} |\n"
    print(table, end="")
    if options.write:
        before, _, rest = PORTING.read_text().partition(BEGIN)
        PORTING.write_text(before + BEGIN + table + END + rest.partition(END)[2])


if __name__ == "__main__":
    main()
