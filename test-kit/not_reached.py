#!/usr/bin/env python3
"""Finds the functions of the older terminal server (`tui_gateway`) that a running gateway on Linux cannot reach.

usage: not_reached.py [--write] [--way FUNCTION]

The older server has two lives. In its own program it answers one terminal alone. In a gateway it answers only the
requests that the gateway itself does not know. Hermes has a list that says which ones these are, and a Hermes test
compares it with the code: `tests/hermes_cli/serve_handler_ledger.json`.

This starts from those requests and from all other Hermes files that name `tui_gateway`. A function is reached if
reached code has its name, as a word or as a text. So a function with a common name counts as reached although nothing
calls it, and a rare path, an error or a client of another kind never hides one. These facts make it narrower:

- A word that is a variable of the function, or that comes from another place by an import, is not that function. In a
  file outside of `tui_gateway` a word counts only with an import, as a field of something or as a text.
- An import alone runs nothing in the imported function, and a table such as `{"model": _set_model}` runs nothing
  until something reads the table.
- In a gateway the older server has no open chat: `_sessions` is empty. All that can open one are requests that the
  gateway refuses, and the script stops if this is no longer so. So the code after "there is no such chat" and the work
  for each open chat do not run.
- For the same reason a function with the parameter `session: dict` and no default does not run, for example
  `_run_prompt_submit`, which runs a turn. Where a function also takes no chat, Hermes writes `session: dict | None`.
  A call with a new dictionary, such as `f(sid, {"agent": None})` or `f(session or {})`, needs no chat, and neither
  does a call from outside of `tui_gateway`. The word for such a call is `f({})`.
- A gateway has an owner of its chats before it starts its group chats and its website (`gateway/run_runtime.py`). So
  the ways to start these without an owner (`NO_GATEWAY`) do not run.
- `tui_gateway/entry.py` and `tui_gateway/slash_worker.py` are programs of their own (`PROGRAMS`). The rest of Hermes has
  their names only in a list of processes that it does not stop.
- Two classes use a request whose name they get while they run, and this does not follow them. `HostedRoomServerRPC` is
  for the group chats of the older server, and a gateway has its own (`gateway/session_hosted_rpc.py`). `ComputeHost` is
  a helper program for the turns of an open chat of the older server.

The list also has functions of the gateway itself, see `OF_THE_GATEWAY`.

`--write` writes `lists/not_reached.tsv`, which `pieces.py` reads. `--way` prints how a gateway reaches a function.
"""
import argparse
import ast
import collections
import copy
import dataclasses
import json
import re

from pieces import HERMES, KIT, functions as functions_of, method

LIST = KIT / "lists" / "not_reached.tsv"
FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef)
LEDGER = HERMES / "tests/hermes_cli/serve_handler_ledger.json"
# Tests of Hermes, the tools of its authors, and the program for code editors, which is a client of a gateway.
OTHERS = ("tests/", "scripts/", "evals/", "apps/", "acp_adapter/")
NO_GATEWAY = {"_start_hosted_room_worker_sync", "standalone_lifespan"}
NO_CHAT = "It needs an open chat of the older server, and a gateway has none there"
NOT_FOLLOWED = {
    "ComputeHost": NO_CHAT,
    "HostedRoomServerRPC": "It is for the group chats of the older server, and a gateway has its own",
}
# Each of these is a program of its own: its `main` runs only with `python -m`.
PROGRAMS = {
    "tui_gateway.entry": "It is the program of the older server alone, and Hermes starts it only in tests",
    "tui_gateway.slash_worker": NO_CHAT,
}
# Parts of the gateway itself. This does not follow them. A person read the ways to them in Hermes v1.0.8.
WINDOWS = "It is for Windows only"
BY_SYSTEMD = "It is a program of its own, and systemd starts it when the gateway ends"
OF_THE_GATEWAY = {
    "gateway.cgroup_cleanup": (BY_SYSTEMD, "main reap_cgroup reap_foreground_scopes _live_gateway_among "
                               "_parent_is_systemd _read_cgroup_pids"),
    "gateway.control_socket": (WINDOWS, "windows_pipe_name _query_windows_pipe _query_windows_pipe_with_status "
                               "GatewayControlServer._start_windows _PipeControlProtocol.__init__ "
                               "_PipeControlProtocol.connection_made _PipeControlProtocol.data_received"),
    "gateway.restart_launch": (WINDOWS, "spawn_windows_restart_watcher windows_restart_plan"),
    "gateway.run_shutdown": (WINDOWS, "GatewayShutdownMixin._spawn_windows_restart_watcher"),
    "gateway.runtime_bootstrap_windows": (WINDOWS, None),
    "gateway.runtime_contract": ("Only tests of Hermes call it", "next_start_action"),
    "gateway.status_taskkill": (WINDOWS, None),
    "gateway.systemd_stop_mark": (BY_SYSTEMD, None),
    "gateway.windows_proactor_accept": (WINDOWS, "dropped_peer GuardedAccept.__init__ GuardedAccept.__call__ "
                                        "GuardedAccept._issue_accept"),
    "plugins.platforms.google_chat.oauth": ("It is a program of its own, for a person at a terminal", "main"),
    "plugins.platforms.matrix.adapter_html": (
        "Only _sanitize_matrix_html calls it, and in Rust that function does the whole work with html5gum",
        " ".join(f"_MatrixHtmlSanitizer.{name}" for name in (
            "__init__", "_safe_url", "_safe_attrs", "handle_starttag", "handle_endtag", "_emit", "handle_data",
            "handle_entityref", "handle_charref", "get_html"))),
}
OF_THE_SETUP = "Only the command `hermes gateway setup` calls it, and that is no gateway"
# Only code for a turn or for an open chat uses these: the agent for the tests of Hermes, the computer of the person that
# an open chat uses, the program for `/` commands, and the requests about the apps of an open chat.
FOR_A_CHAT = {
    "synthetic_turn", "user_device_sidecar", "slash_worker", "methods_connectors:_session_connector_rpc",
    "methods_connectors:_session_connector_gate", "methods_connectors:_connector_owner_matches",
}
# The older server fills these tables only for a chat that is open or was open.
CHAT_TABLES = {"_sessions", "_deferred_active_session_leases", "_deferred_active_session_lease_ages"}
# These answer a list of open chats.
LIST_CHATS = {"_detach_transport_from_sessions", "_cache_expiry_candidates", "_reaper_session_snapshot"}
# These answer `session, error`, and the error is always there without an open chat.
ASK_FOR_CHAT = {"_sess", "_sess_nowait", "_sess_building"}
# Here `session` is a row of the list of stored chats, and `_sessions` has the logins of tool servers.
WITH_STORED_CHATS = {"project_tree", "project_tree_paging"}
OTHER_SESSIONS = {"mcp_oauth_sessions"}
OPENS_CHAT = "opens a chat"
HEAD = """# test-kit/not_reached.py writes this list: functions that a gateway on Linux does not run, with the reason.
"""


class NoChat:
    """Takes the parts out of the code that need an open chat. `empty` has the variables that are `None` or empty."""

    def __init__(self):
        self.empty = set()

    @staticmethod
    def is_chats(node):
        """Whether this is the empty table of the open chats, or a list of what is in it."""
        if isinstance(node, ast.Call):
            if isinstance(node.func, ast.Name) and node.func.id in LIST_CHATS:
                return True
            if isinstance(node.func, ast.Name) and node.func.id in ("list", "sorted", "tuple", "dict", "set") and node.args:
                return NoChat.is_chats(node.args[0])
            return isinstance(node.func, ast.Attribute) and node.func.attr in ("items", "values", "keys", "copy") \
                and NoChat.is_chats(node.func.value)
        return isinstance(node, ast.Name) and node.id in CHAT_TABLES \
            or isinstance(node, ast.Attribute) and node.attr == "_sessions"

    def is_none(self, node):
        if isinstance(node, ast.NamedExpr):
            return self.is_none(node.value)
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute) and self.is_chats(node.func.value):
            return node.func.attr in ("get", "pop") and (len(node.args) == 1 or ast.unparse(node.args[1]) == "None")
        return isinstance(node, ast.Name) and node.id in self.empty

    def is_empty(self, node):
        whole = isinstance(node, (ast.ListComp, ast.SetComp, ast.DictComp, ast.GeneratorExp))
        return self.is_none(node) or self.is_chats(node) or whole and self.is_empty(node.generators[0].iter)

    def truth(self, node):
        """Whether the condition is true, or None if this does not say it."""
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.Not):
            return None if (known := self.truth(node.operand)) is None else not known
        if isinstance(node, ast.BoolOp):
            known, stops = [self.truth(part) for part in node.values], isinstance(node.op, ast.Or)
            return stops if stops in known else None if None in known else not stops
        if isinstance(node, ast.Compare) and len(node.ops) == 1:
            kind, other = node.ops[0], node.comparators[0]
            if isinstance(other, ast.Constant) and other.value is None and self.is_none(node.left):
                return isinstance(kind, (ast.Is, ast.Eq))
            if isinstance(kind, (ast.In, ast.NotIn)) and self.is_empty(other):
                return isinstance(kind, ast.NotIn)
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id in ("any", "all") and node.args:
            return node.func.id == "all" if self.is_empty(node.args[0]) else None
        return False if self.is_empty(node) else None

    def inside(self, node):
        """Trims an expression in its place."""
        for name, value in ast.iter_fields(node):
            parts = value if isinstance(value, list) else [value]
            for place, part in enumerate(parts):
                if isinstance(part, ast.expr):
                    parts[place] = self.expression(part)
                elif isinstance(part, ast.AST):
                    self.inside(part)
            if not isinstance(value, list):
                setattr(node, name, parts[0])
        return node

    def expression(self, node):
        if isinstance(node, ast.BoolOp):
            stops, kept = isinstance(node.op, ast.Or), []
            for part in node.values:
                kept.append(self.expression(part))
                if self.truth(part) is stops:
                    break
            return ast.BoolOp(node.op, kept)
        if isinstance(node, ast.IfExp) and (known := self.truth(node.test)) is not None:
            return ast.Tuple([self.expression(node.test), self.expression(node.body if known else node.orelse)])
        if isinstance(node, (ast.ListComp, ast.SetComp, ast.DictComp, ast.GeneratorExp)):
            first = node.generators[0]
            if self.is_empty(first.iter):
                return self.expression(first.iter)
        return self.inside(node)

    def assign(self, targets, value):
        for target in targets:
            for part in ast.walk(target):
                if isinstance(part, ast.Name) and isinstance(part.ctx, ast.Store):
                    self.empty.discard(part.id)
            asks = isinstance(value, ast.Call) and isinstance(value.func, ast.Name) and value.func.id in ASK_FOR_CHAT
            if asks and isinstance(target, ast.Tuple):
                self.empty.add(target.elts[0].id)
                self.refused.add(target.elts[1].id)
            elif isinstance(target, ast.Name) and self.is_empty(value):
                self.empty.add(target.id)

    refused = frozenset()

    def block(self, lines):
        """The lines that run, and whether nothing after them runs."""
        kept = []
        for line in lines:
            new, ends = self.line(line)
            kept += new
            if ends:
                return kept, True
        return kept, False

    def branch(self, lines):
        before = set(self.empty)
        kept, ends = self.block(lines)
        after, self.empty = self.empty, before
        return kept, ends, after

    def line(self, line):
        if isinstance(line, FUNCTIONS):
            other = NoChat()
            line.body = other.function(line.body)
            return [line], False
        if isinstance(line, ast.If):
            named = [part for part in ast.walk(line.test) if isinstance(part, ast.NamedExpr)]
            for part in named:
                self.assign([part.target], part.value)
            known, test = self.truth(line.test), ast.Expr(self.expression(copy.deepcopy(line.test)))
            if isinstance(line.test, ast.Name) and line.test.id in self.refused:
                known = True
            if known is not None:
                kept, ends = self.block(line.body if known else line.orelse)
                return [test, *kept], ends
            yes, yes_ends, after_yes = self.branch(line.body)
            no, no_ends, after_no = self.branch(line.orelse)
            self.empty = after_no if yes_ends else after_yes if no_ends else after_yes & after_no
            return [test, *yes, *no], yes_ends and no_ends
        if isinstance(line, (ast.For, ast.AsyncFor, ast.While)):
            head = line.test if isinstance(line, ast.While) else line.iter
            if not isinstance(line, ast.While) and self.is_empty(head):
                kept, ends = self.block(line.orelse)
                return [ast.Expr(head), *kept], ends
            for part in ast.walk(line):  # the second time, a variable can have the value of the first time
                if isinstance(part, ast.Name) and isinstance(part.ctx, ast.Store):
                    self.empty.discard(part.id)
            yes, _, after = self.branch(line.body)
            self.empty &= after
            no, _, _ = self.branch(line.orelse)
            return [ast.Expr(self.expression(head)), *yes, *no], False
        if isinstance(line, (ast.With, ast.AsyncWith)):
            heads = [ast.Expr(self.expression(item.context_expr)) for item in line.items]
            kept, ends = self.block(line.body)
            return [*heads, *kept], ends
        if isinstance(line, (ast.Try, ast.TryStar)):
            kept, ends, after = self.branch([*line.body, *line.orelse])
            for handler in line.handlers:
                also, also_ends, after_also = self.branch(handler.body)
                kept += [ast.Expr(handler.type)] if handler.type else []
                kept += also
                ends, after = ends and also_ends, after if also_ends else after_also if ends else after & after_also
            self.empty = after
            last, last_ends = self.block(line.finalbody)
            return kept + last, ends or last_ends
        if isinstance(line, ast.Assign):
            value = self.expression(copy.deepcopy(line.value))
            self.assign(line.targets, line.value)
            return [ast.Assign(line.targets, value)], False
        if isinstance(line, (ast.AnnAssign, ast.AugAssign)):
            self.assign([line.target], line.value)
        if isinstance(line, ast.ClassDef):
            return [line], False
        return [self.inside(copy.deepcopy(line))], isinstance(line, (ast.Return, ast.Raise, ast.Continue, ast.Break))

    def function(self, lines):
        self.refused = set()
        return self.block(lines)[0]


def trimmed(node):
    node = copy.deepcopy(node)
    node.body = NoChat().function(node.body)
    return node


def is_new(value):
    """Whether this can be a new dictionary: `{...}` or `x or {...}`."""
    return isinstance(value, ast.Dict) or isinstance(value, ast.BoolOp) and any(map(is_new, value.values))


def imports(nodes):
    """The words that come from an import: `module:name` of the older server, or None for another place."""
    found = {}
    for node in nodes:
        module = getattr(node, "module", "") or ""
        for name in node.names if isinstance(node, (ast.Import, ast.ImportFrom)) else ():
            ours = f"{module}:{name.name}" if module.startswith("tui_gateway.") else None
            found[name.asname or name.name.partition(".")[0]] = name.name if module == "tui_gateway" else ours
    return found


def words(nodes, known, is_ours=True, new=()):
    """The names and the short texts in the code. `known` says what the words of the module mean, and `new` has
    variables with a new dictionary."""
    found, todo = set(), list(nodes)
    known = {**known, **imports(part for node in nodes for part in ast.walk(node))}
    classes = {part.name for node in nodes for part in ast.walk(node) if isinstance(part, ast.ClassDef)}
    new = {*new} | {target.id for node in nodes for part in ast.walk(node) if isinstance(part, ast.Assign) and is_new(part.value)
           for target in part.targets if isinstance(target, ast.Name)}
    while todo:
        node = todo.pop()
        if isinstance(node, ast.Call):
            args = [*node.args, *(part.value for part in node.keywords)]
            if any(is_new(part) or isinstance(part, ast.Name) and part.id in new for part in args):
                name = re.split(r"\W", ast.unparse(node.func))[-1]
                found.add((known.get(name) or name) + "({})")
        if isinstance(node, ast.Name):
            found.add(known.get(node.id, node.id if is_ours else None))
        elif isinstance(node, ast.Attribute):
            of_itself = isinstance(node.value, ast.Name) and node.value.id in ("self", "cls", *classes)
            found.add(None if of_itself and known.get(node.attr, 0) is None else node.attr)
        elif isinstance(node, (ast.Import, ast.ImportFrom)):
            module = getattr(node, "module", "") or ""
            found |= {word for name in node.names for word in [module, *([name.name] if module == "tui_gateway" or not is_ours
                                                                          or not module else ())]}
        elif isinstance(node, ast.Constant) and isinstance(node.value, str) and re.fullmatch(r"[\w.:]+", node.value):
            found |= {*re.split(r"[.:]", node.value), f"{node.value}.__main__"}
        elif isinstance(node, (ast.Subscript, ast.Call)):
            # One request can use another one of the same server.
            found |= {f"-> {name}" for name in re.findall(r"^_methods(?:\.get\(|\[)'([\w.]+)'", ast.unparse(node))}
        parts = list(ast.iter_child_nodes(node))
        if isinstance(node, (*FUNCTIONS, ast.ClassDef, ast.Module)) and node.body:
            first = node.body[0]
            is_note = isinstance(first, ast.Expr) and isinstance(first.value, ast.Constant)
            parts = [part for part in parts if not (is_note and part is first)]
        todo += [part for part in parts if getattr(part, "name", "") not in NO_GATEWAY]
    return found - {None}


@dataclasses.dataclass
class Part:
    """A function, a class, a table or the code of a module. `names` are its functions as `pieces.py` counts them."""

    names: list
    words: set
    with_chat: set
    stops: str = ""  # why a gateway cannot call it, although its name is there

    def can_run(self, with_chat):
        return not self.stops or with_chat and self.stops == NO_CHAT


def takes_chat(node):
    """The name of the parameter for an open chat, and whether nobody can call the function without one."""
    every = [*node.args.posonlyargs, *node.args.args]
    chat = [part.arg for part in (*every, *node.args.kwonlyargs) if part.arg in ("session", "sess")]
    needed = every[: len(every) - len(node.args.defaults)]
    needed += [part for part, default in zip(node.args.kwonlyargs, node.args.kw_defaults) if default is None]
    return chat, any(part.arg in chat and part.annotation and ast.unparse(part.annotation) == "dict" for part in needed)


def opens_chat(node):
    """Whether the code puts something into the table of the open chats."""
    return any(isinstance(part, ast.Subscript) and isinstance(part.ctx, ast.Store) and NoChat.is_chats(part.value)
               or isinstance(part, ast.Attribute) and part.attr in ("setdefault", "update") and NoChat.is_chats(part.value)
               for part in ast.walk(node))


def is_table(node):
    """Whether this is `NAME = {...}` or a list, and Python runs nothing for it."""
    value = getattr(node, "value", None) if isinstance(node, (ast.Assign, ast.AnnAssign)) else None
    target = node.targets[0] if isinstance(node, ast.Assign) else getattr(node, "target", None)
    return isinstance(value, (ast.Dict, ast.List, ast.Tuple, ast.Set)) and isinstance(target, ast.Name) and target.id


def variables(node):
    """The variables of a function. A word with this name is not a function of the module."""
    if not isinstance(node, FUNCTIONS):
        return {}
    args, todo, found, not_own = node.args, list(node.body), set(), set()
    found |= {part.arg for part in (*args.posonlyargs, *args.args, *args.kwonlyargs, args.vararg, args.kwarg) if part}
    while todo:
        part = todo.pop()
        if isinstance(part, (ast.Global, ast.Nonlocal)):
            not_own |= set(part.names)
        elif isinstance(part, (*FUNCTIONS, ast.ClassDef)):
            found.add(part.name)
        elif not isinstance(part, ast.Lambda):
            if isinstance(part, ast.Name) and isinstance(part.ctx, ast.Store):
                found.add(part.id)
            todo += ast.iter_child_nodes(part)
    return dict.fromkeys(found - not_own)


def read(path, parts, requests):
    """Puts the code of a module, of its functions, classes and tables in `parts`, by their names."""
    module = path.relative_to(HERMES).with_suffix("").as_posix().removesuffix("/__init__").replace("/", ".")
    last, tree = module.rpartition(".")[2], ast.parse(path.read_text())
    package = module if path.stem == "__init__" else module.rpartition(".")[0]
    for node in ast.walk(tree):
        if isinstance(node, ast.ImportFrom) and node.level:
            place = package.split(".")[: len(package.split(".")) - node.level + 1]
            node.module, node.level = ".".join([*place, node.module or ""]).strip("."), 0
    todo, code, own = list(tree.body), [], []
    while todo:
        node = todo.pop()
        if isinstance(node, ast.If) and ast.unparse(node.test) == "__name__ == '__main__'":
            found = words(node.body, {"main": f"{module}:main"})
            parts[f"{module}.__main__"].append(Part([], found, found, PROGRAMS.get(module, "")))
        elif isinstance(node, (*FUNCTIONS, ast.ClassDef)):
            own.append(node)
            code += node.decorator_list
        elif isinstance(node, (ast.If, ast.Try)):
            todo += [part for part in ast.iter_child_nodes(node) if isinstance(part, ast.stmt)]
            code += [node.test] if isinstance(node, ast.If) else []
        elif name := is_table(node):
            own.append(node)
        else:
            code.append(node)
    if last not in OTHER_SESSIONS:
        for node in filter(opens_chat, own):
            parts[OPENS_CHAT].append(f"{module}:{node.name}")
    known = imports(code)
    known |= {node.name: f"{module}:{node.name}" for node in own if hasattr(node, "name") and node.name != "_"}
    known |= {is_table(node): f"{module}:{is_table(node)}" for node in own if is_table(node)}

    def add(names, part):
        for name in names:
            parts[name].append(part)

    found = words(code, known)
    add([module, last], Part([], found, found))
    # Another module can use the word that `import f as word` makes here, because it works with the names of the server.
    for name in (name for node in code if isinstance(node, ast.ImportFrom) for name in node.names if name.asname):
        if ours := known.get(name.asname):
            add([name.asname], Part([], {ours}, {ours}))
            add([f"{name.asname}({{}})"], Part([], {f"{ours}({{}})"}, {f"{ours}({{}})"}))
    for node in own:
        if name := is_table(node):
            found = words([node.value], known)
            add([name, f"{module}:{name}"], Part([], found, found))
            continue
        # A program can make the name of a method while it runs, so a class is one thing.
        meaning = {**known, **variables(node)}
        whole = words([node], meaning)
        if isinstance(node, ast.ClassDef):
            loads = words([part for part in node.body if not isinstance(part, FUNCTIONS)], known)
            # What the class itself calls runs when Python loads the module.
            stops = NO_CHAT if last in FOR_A_CHAT else NOT_FOLLOWED.get(node.name, "")
            names = [part.name for part in node.body if isinstance(part, FUNCTIONS) and (stops or part.name not in loads)]
            names = [f"{module}:{node.name}.{name}" for name in names]
            add([node.name, f"{module}:{node.name}"], Part(names, whole, whole, stops))
            continue
        runs = whole if last in OTHER_SESSIONS else words([trimmed(node)], meaning)
        if request := method(node).partition("_.")[2]:
            request = request if request in requests else None
            if request is None and node.name == "_":
                raise ValueError(f"{module} answers a request that Hermes does not list: {method(node)}")
            name = method(node) if node.name == "_" else node.name
            add([f"-> {request}"] * bool(request) + [node.name, f"{module}:{node.name}"] * (node.name != "_"),
                Part([f"{module}:{name}"], runs, whole))
            continue
        chat, needs = takes_chat(node)
        short, stops = [node.name, f"{module}:{node.name}"], NO_CHAT if needs and last not in WITH_STORED_CHATS else ""
        stops = PROGRAMS.get(module, stops) if node.name == "main" else stops
        stops = NO_CHAT if {last, f"{last}:{node.name}"} & FOR_A_CHAT else stops
        add(short, Part([f"{module}:{node.name}"], runs, whole, stops))
        if chat:
            runs = words([trimmed(node)], meaning, new=chat)
            add([f"{name}({{}})" for name in short], Part([f"{module}:{node.name}"], runs, whole))


def reached(parts, start, with_chat=False):
    """What the code with these words can reach: each word, with the one that has it in its code."""
    ways, todo = dict.fromkeys(start), collections.deque(sorted(start))
    while todo:
        word = todo.popleft()
        for part in parts.get(word, ()):
            if part.can_run(with_chat):
                for name in sorted((part.with_chat if with_chat else part.words) - set(ways)):
                    ways[name] = word
                    todo.append(name)
    return ways


def functions(parts, ways, with_chat=False):
    return {name for word in ways for part in parts.get(word, ()) if part.can_run(with_chat) for name in part.names}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--way", nargs="*", default=(), metavar="FUNCTION")
    options = parser.parse_args()
    parts = collections.defaultdict(list)
    rows = [row for row in json.loads(LEDGER.read_text())["handlers"] if row["kind"] == "rpc"]
    for path in sorted((HERMES / "tui_gateway").rglob("*.py")):
        read(path, parts, [row["handler"] for row in rows])
    start = {f"-> {row['handler']}": "a request" for row in rows if "legacy fallback" in row["current_path"]}
    refused = {f"-> {row['handler']}" for row in rows} & set(parts) - set(start)
    for path in HERMES.rglob("*.py"):
        name = path.relative_to(HERMES).as_posix()
        if name.startswith((*OTHERS, "tui_gateway/")) or "tui_gateway" not in (text := path.read_text()):
            continue
        if "tui_gateway" in ast.unparse(tree := ast.parse(text)):  # it is not only in a comment
            own = {node.name: None for node in ast.walk(tree) if isinstance(node, FUNCTIONS)}
            start |= dict.fromkeys(words([tree], own, is_ours=False), name)
    start |= {f"{word}({{}})": name for word, name in start.items() if f"{word}({{}})" in parts}
    openers = parts.pop(OPENS_CHAT)
    ways = reached(parts, start)
    alive = functions(parts, ways)
    if openers := [name for name in openers if any(f"{part}.".startswith(f"{name}.") for part in alive)]:
        raise SystemExit(f"a gateway can open a chat of the older server with {', '.join(openers)}")
    for name in options.way:
        way = [name]
        while ways.get(way[-1]):
            way.append(ways[way[-1]])
        print(" <- ".join([*way, start[way[-1]]]) if name in ways else f"{name}: no way")
    every = {name: part for found in parts.values() for part in found for name in part.names}
    of_requests = {word: functions(parts, reached(parts, [word], True), with_chat=True) for word in sorted(refused)}
    with_chat = functions(parts, reached(parts, start, True), with_chat=True)
    lines = []
    for name in sorted(set(every) - alive):
        by = [word.removeprefix("-> ") for word, names in of_requests.items() if name in names]
        if every[name].stops or name in with_chat:
            reason = every[name].stops or NO_CHAT
        elif by:
            reason = "Only the older server alone answers " + ", ".join(by[:2]) + (" and more" if by[2:] else "")
        else:
            reason = "Only tests of Hermes call it, or a program that is no gateway"
        lines.append(f"{name}\t{reason}.\n")
    for module, (reason, names) in OF_THE_GATEWAY.items():
        every = functions_of(HERMES / f"{module.replace('.', '/')}.py")
        names = names.split() if names else every
        if gone := set(names) - set(every):
            raise SystemExit(f"{module} has no {', '.join(sorted(gone))}")
        lines += [f"{module}:{name}\t{reason}.\n" for name in sorted(names)]
    for path in sorted((HERMES / "plugins/platforms").rglob("*.py")):
        module = ".".join(path.relative_to(HERMES).with_suffix("").parts).removesuffix(".__init__")
        lines += [f"{module}:{name}\t{OF_THE_SETUP}.\n" for name in functions_of(path) if name.lstrip("_") == "interactive_setup"]
    print(f"{len(lines)} functions")
    if options.write:
        LIST.write_text(HEAD + "".join(lines))


if __name__ == "__main__":
    main()
