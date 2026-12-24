#!/usr/bin/env python3
"""Finds the functions of the gateway that Python does not run any more, because a larger Rust function does their work.

usage: inside.py [--write] [--way FUNCTION]

Rust often does the work of a function and of its small helpers in one function. Then only the large one is in the
rule lists. This looks at the Python code that is left when the functions with a rule are taken out. A helper counts
only if that code cannot reach it, and the whole code of Hermes can. A function is reached if reached code has its
name, as a word or as a text, and Rust reaches each name in its texts. A method also needs the name of its class. So a
helper with a common name, such as `close`, does not count when anything still uses its class.

The tests of Hermes that call such a helper alone still check the Python code. The tests of the larger function check
the Rust code.

`--write` writes `lists/inside.tsv`, which `pieces.py` reads. `--way` prints what still reaches a function.
"""
import argparse
import ast
import collections
import re

from pieces import HERMES, KIT, functions, in_rust, method

LIST = KIT / "lists" / "inside.tsv"
FOLDERS = ("gateway/", "tui_gateway/", "plugins/platforms/")
# Tests of Hermes, the tools of its authors, and the program for code editors, which is a client of a gateway.
OTHERS = ("tests/", "scripts/", "evals/", "apps/", "acp_adapter/")
FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef)


def words(nodes):
    """The names and the short texts in the code. An import alone uses nothing."""
    found, todo, other = set(), list(nodes), {}
    while todo:
        node = todo.pop()
        if isinstance(node, ast.Name):
            found.add(node.id)
        elif isinstance(node, ast.Attribute):
            found.add(node.attr)
        elif isinstance(node, (ast.Import, ast.ImportFrom)):
            other |= {name.asname: name.name for name in node.names if name.asname and name.asname != name.name}
        elif isinstance(node, ast.Constant) and isinstance(node.value, str) and re.fullmatch(r"[\w.:]+", node.value):
            found |= set(re.split(r"[.:]", node.value))
        if isinstance(node, ast.Assign) and ast.unparse(node.targets[0]) == "__all__":
            continue
        todo += ast.iter_child_nodes(node)
    return found, other


def rust_words(names):
    """The words in the texts of the Rust code, without the names of the rules."""
    found = set()
    for path in (KIT.parent / "src" / "gateway").rglob("*"):
        if path.suffix not in (".rs", ".py"):
            continue
        code = re.sub(r"^\s*//.*", "", path.read_text(), flags=re.MULTILINE)
        if path.name == "often.rs":
            continue
        for start, text in re.findall(r'((?:Rule::\w+|\w+!)\(\s*)?"((?:[^"\\]|\\.)*)"', code):
            if not (start and any(name == text or name.endswith((f":{text}", f".{text}")) for name in names)):
                found |= set(re.findall(r"\w+", text))
    return found


def read(names):
    """The functions of the gateway by their short name, with the words in their code, and the words of all other code."""
    parts, free = collections.defaultdict(list), set()
    for path in sorted(HERMES.rglob("*.py")):
        name = path.relative_to(HERMES).as_posix()
        if name.startswith(OTHERS):
            continue
        tree = ast.parse(path.read_text())
        _, other = words([tree])
        renamed = lambda found: found | {other[word] for word in found if word in other}
        if not name.startswith(FOLDERS):
            free |= renamed(words([tree])[0])
            continue
        module = name.removesuffix(".py").removesuffix("/__init__").replace("/", ".")
        todo, code = [("", node) for node in tree.body], []
        while todo:
            owner, node = todo.pop()
            if isinstance(node, FUNCTIONS):
                code += node.decorator_list
                short = node.name if node.name != "_" else method(node)
                needs = {owner.split(".")[-2]} if owner else set()
                # Python calls a method such as `__init__` when something uses the class.
                needs |= set() if owner and short.startswith("__") else {short}
                part = (f"{module}:{owner}{short}", needs, renamed(words([node])[0] - {node.name}))
                for word in needs:
                    parts[word].append(part)
                if short.startswith("_."):
                    free.add(short)
            elif isinstance(node, (ast.ClassDef, ast.If, ast.Try)):
                owner += f"{node.name}." if isinstance(node, ast.ClassDef) else ""
                todo += [(owner, part) for part in node.body]
                code += [part for part in ast.iter_child_nodes(node) if part not in node.body]
            else:
                code.append(node)
        free |= renamed(words(code)[0])
    return parts, free


def reached(parts, free, rust=frozenset()):
    """Each word that Python can reach, with the function that has it in its code."""
    ways, todo = dict.fromkeys(free, ""), collections.deque(free)
    while todo:
        for name, needs, found in parts.get(todo.popleft(), ()):
            if name not in rust and needs <= ways.keys():
                for word in found - ways.keys():
                    ways[word] = name
                    todo.append(word)
    return ways


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--way", nargs="*", default=(), metavar="FUNCTION")
    options = parser.parse_args()
    rust = in_rust()
    parts, free = read(rust)
    before, after = reached(parts, free), reached(parts, free | rust_words(rust), rust)
    every = {name: needs for found in parts.values() for name, needs, _ in found}
    inside = sorted(name for name, needs in every.items() if name not in rust and needs <= before.keys() and not needs <= after.keys())
    for name in options.way:
        word, way = name.split(":")[-1].split(".")[-1], []
        while word in after and len(way) < 20:
            way.append(f"{word} in {after[word] or 'code outside of the functions of the gateway'}")
            if not after[word]:
                break
            word = after[word].split(":")[-1].split(".")[-1]
        print(name, *way or ["no way"], sep="\n  ")
    print(f"{len(inside)} functions")
    if options.write:
        LIST.write_text("# test-kit/inside.py writes this list: functions whose work a larger Rust function does.\n" + "".join(f"{name}\n" for name in inside))


if __name__ == "__main__":
    main()
