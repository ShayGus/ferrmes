# Import classification follows Hermes Agent v1.0.8, hermes_cli/plugin_validate_private_imports.py.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""Read plugin source without importing it, or asking Python to resolve its imports."""

import ast
import builtins
import sys
from contextlib import suppress
from dataclasses import dataclass
from functools import cache
from importlib.util import resolve_name
from pathlib import Path
from typing import NamedTuple

from ferrmes_library import MissingName, name_list, names_of
from hermes_agent.compat.finder import _child_names, current_name

_TEST_DIRS = {"tests", "test"}
_NEVER_OF_THE_PLUGIN = {"node_modules", "__pycache__", "venv", "site-packages"}
_CONTEXT = "hermes_cli.plugins_context.PluginContext"
# What a plugin can use in Hermes and not here. Its error says so. An AttributeError would look like a fault of the plugin.
MISSING_CONTEXT = frozenset("""
    _MCP_RESULT_CHAR_CAP _fork_tool_names _gateway_injection_allowed _granted_in_own_home _llm _manager _mcp_allowlist
    _mcp_envelope _own_tool_names _refuse _register_entry _register_scoped_provider _staged _tool_override_allowed _track
    _track_callback _track_mapping_entry _track_replacement _wrong_type
    active_clients apost_card apost_message ask_choice call_mcp cron_agent_scheduling_allowed cron_delivery_platforms
    current_cron_execution delegation_backends dispatch_tool emit emit_to_session fork_origin fork_session
    in_delegated_child inject_message llm media platform_actions post_card post_message redact_text
    register_approval_transport register_automation_blueprint register_auxiliary_task register_browser_page_backend
    register_browser_provider register_cli_command register_command register_context_engine register_context_reference
    register_dashboard_auth_provider register_delegation_provider register_idle_task register_image_gen_provider
    register_locale register_locale_dir register_login_backend register_memory_provider register_platform
    register_platform_handler register_redaction_patterns register_rpc register_secret_source register_session_env
    register_skill register_slack_action_handler register_subagent_observer register_system_prompt_section
    register_telegram_handler register_terminal_environment_provider register_tool register_transcription_provider
    register_tts_provider register_video_gen_provider register_web_search_provider request_client session_cwd
    session_source session_surface session_viewers side_question spawn_task state subagent_lifecycle subscribe
    turn_client turn_origin webhook_delivery_platforms
""".split())
# The source inventory does not list attributes that Python puts on a module object.
_PYTHON_NAMES = {"__builtins__", "__cached__", "__dict__", "__dir__", "__doc__", "__file__", "__getattr__",
                 "__loader__", "__name__", "__package__", "__path__", "__spec__"}


class Finding(NamedTuple):
    file: Path
    line: int
    name: str | None
    message: str

    @property
    def place(self):
        return f"{self.file.as_posix().encode('utf-8', 'backslashreplace').decode()}:{self.line}"


# What a name in the code of a plugin can stand for, as far as the check has to know it.
@dataclass(frozen=True, slots=True)
class Module:
    """A module by its full name, of Hermes or of anybody else, but not of the plugin."""
    name: str


@dataclass(frozen=True, slots=True)
class Member:
    module: str
    name: str


@dataclass(frozen=True, slots=True)
class OwnFile:
    file: Path


@dataclass(frozen=True, slots=True)
class Function:
    node: ast.AST
    bound: int = 0  # How many positional arguments it already has (self/cls, or functools.partial).


@dataclass(frozen=True, slots=True)
class Property:
    node: ast.AST


@dataclass(frozen=True, slots=True)
class Generator:
    node: ast.AST


@dataclass(frozen=True, slots=True)
class ContextManager:
    node: ast.AST
    bound: int = 0


@dataclass(frozen=True, slots=True)
class Class:
    node: ast.ClassDef


@dataclass(frozen=True, slots=True)
class PartialClass:
    node: ast.ClassDef
    bound: int = 0


@dataclass(frozen=True, slots=True)
class Object:
    node: ast.ClassDef


@dataclass(frozen=True, slots=True)
class RecordType:
    key: object
    fields: tuple[str, ...]
    bound: int = 0
    cls: ast.ClassDef | None = None


@dataclass(frozen=True, slots=True)
class Record:
    key: object
    fields: tuple[str, ...]
    cls: ast.ClassDef | None = None


@dataclass(frozen=True, slots=True)
class Sequence:
    key: object


@dataclass(frozen=True, slots=True)
class DictVal:
    key: object


@dataclass(frozen=True, slots=True)
class BoundMethod:
    owner: object
    name: str


@dataclass(frozen=True, slots=True)
class AttrGetter:
    paths: tuple[tuple[str, ...], ...]


@dataclass(frozen=True, slots=True)
class Context:
    """The object that the loader gives to `register`."""


_NOTHING = frozenset()
_FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef, ast.Lambda)
_COMPREHENSIONS = (ast.ListComp, ast.SetComp, ast.DictComp, ast.GeneratorExp)
_JUMPS = (ast.Return, ast.Raise, ast.Break, ast.Continue)


@cache
def _inventory():
    inventory = name_list()
    modules, moves = inventory["modules"], inventory["moved"]
    roots = {name.partition(".")[0] for name in (*modules, *moves)} - sys.stdlib_module_names
    return modules, moves, _child_names(moves), roots


def _current(module):
    modules, moves, children, _ = _inventory()
    return current_name(module, moves) or (module if module in modules else children.get(module, module))


def _parameters(arguments):
    return [arg.arg for arg in (*arguments.posonlyargs, *arguments.args)]


def _all_parameters(arguments):
    more = filter(None, (arguments.vararg, *arguments.kwonlyargs, arguments.kwarg))
    return {*_parameters(arguments), *(arg.arg for arg in more)}


def _decorators(node):
    return {one.id for one in getattr(node, "decorator_list", ()) if isinstance(one, ast.Name)}


def _merged(ends):
    """The names after a branch, from the names at the end of each way through it."""
    return {name: _NOTHING.union(*(end.get(name, _NOTHING) for end in ends)) for end in ends for name in end}


def _string_list(node):
    """The constant string items of a list/tuple/set expression, or None if not statically known."""
    match node:
        case ast.List() | ast.Tuple() | ast.Set():
            if all(isinstance(elt, ast.Constant) and isinstance(elt.value, str) for elt in node.elts):
                return [elt.value for elt in node.elts]
        case ast.BinOp(op=ast.Add()):
            left, right = _string_list(node.left), _string_list(node.right)
            if left is not None and right is not None:
                return left + right
    return None


def _int_constant(node):
    match node:
        case ast.Constant(value=int(value)) if not isinstance(value, bool):
            return value
        case ast.UnaryOp(op=ast.USub(), operand=ast.Constant(value=int(value))) if not isinstance(value, bool):
            return -value
        case ast.UnaryOp(op=ast.UAdd(), operand=ast.Constant(value=int(value))) if not isinstance(value, bool):
            return value
    return None


def _field_names_arg(node):
    """Field names passed to `collections.namedtuple(name, fields)`."""
    if isinstance(node, ast.Constant) and isinstance(node.value, str):
        return tuple(part for part in node.value.replace(",", " ").split() if part)
    items = _string_list(node)
    return tuple(items) if items is not None else None


def _typing_namedtuple_fields(node):
    """Field names passed to functional `typing.NamedTuple(name, fields)`."""
    if len(node.args) >= 2 and isinstance(node.args[1], (ast.List, ast.Tuple)):
        fields = []
        for elt in node.args[1].elts:
            if isinstance(elt, (ast.Tuple, ast.List)) and elt.elts and isinstance(elt.elts[0], ast.Constant) and isinstance(elt.elts[0].value, str):
                fields.append(elt.elts[0].value)
            else:
                return None
        return tuple(fields)
    if len(node.args) == 1 and node.keywords and all(kw.arg is not None for kw in node.keywords):
        return tuple(kw.arg for kw in node.keywords)
    return None


def _star_exports(tree):
    """Static `__all__` names of a module, or None when `__all__` is absent or not statically readable."""
    exports = None
    for stmt in tree.body:
        match stmt:
            case ast.Assign(targets=[ast.Name(id="__all__")], value=value) | ast.AnnAssign(target=ast.Name(id="__all__"), value=value) if value is not None:
                items = _string_list(value)
                exports = list(items) if items is not None else None
            case ast.AugAssign(target=ast.Name(id="__all__"), op=ast.Add(), value=value) if exports is not None:
                items = _string_list(value)
                if items is not None:
                    exports.extend(items)
            case ast.Expr(value=ast.Call(func=ast.Attribute(value=ast.Name(id="__all__"), attr="append"), args=[ast.Constant(value=str(name))])) if exports is not None:
                exports.append(name)
            case ast.Expr(value=ast.Call(func=ast.Attribute(value=ast.Name(id="__all__"), attr="extend"), args=[arg])) if exports is not None:
                items = _string_list(arg)
                if items is not None:
                    exports.extend(items)
    return exports


def _own_nodes(statements):
    """The nodes of one block of code, without the blocks in it. Those have names of their own."""
    pending = list(statements)
    while pending:
        node = pending.pop()
        yield node
        if isinstance(node, _FUNCTIONS):
            pending += [*node.args.defaults, *filter(None, node.args.kw_defaults), *getattr(node, "decorator_list", ())]
        elif isinstance(node, ast.ClassDef):
            pending += [*node.decorator_list, *node.bases, *node.keywords]
        elif isinstance(node, _COMPREHENSIONS):
            pending += [child.target for child in ast.walk(node) if isinstance(child, ast.NamedExpr)]
        else:
            pending += ast.iter_child_nodes(node)


def _bound_names(statements):
    """The names that belong to this block, because it gives them a value somewhere."""
    names, elsewhere = set(), set()
    for node in _own_nodes(statements):
        match node:
            case ast.Name(ctx=ast.Store() | ast.Del()):
                names.add(node.id)
            case ast.Import():
                names.update(alias.asname or alias.name.partition(".")[0] for alias in node.names)
            case ast.ImportFrom():
                names.update(alias.asname or alias.name for alias in node.names)
            case ast.MatchMapping():
                names.add(node.rest)
            case ast.FunctionDef() | ast.AsyncFunctionDef() | ast.ClassDef() | ast.ExceptHandler() | ast.MatchAs() | ast.MatchStar():
                names.add(node.name)
            case ast.Global() | ast.Nonlocal():
                elsewhere.update(node.names)
    return names - elsewhere - {None}


def _leaves(statements, how=(ast.Return, ast.Raise, ast.Break, ast.Continue)):
    """Whether the block always leaves in one of these ways."""
    for node in statements:
        if isinstance(node, how):
            return True
        if isinstance(node, ast.If) and node.orelse and _leaves(node.body, how) and _leaves(node.orelse, how):
            return True
        if any(isinstance(inner, _JUMPS) and not isinstance(inner, how) for inner in _own_nodes([node])):
            return False
    return False


def _raised_name(node, handler_name=None):
    raised = node.exc
    if isinstance(raised, ast.Call):
        raised = raised.func
    match raised:
        case ast.Name() if raised.id != handler_name:
            return raised.id
        case ast.Attribute():
            return raised.attr
    return ""


def _is_irrefutable(pattern):
    match pattern:
        case ast.MatchAs(pattern=None):
            return True
        case ast.MatchAs(pattern=inner):
            return _is_irrefutable(inner)
        case ast.MatchOr(patterns=patterns):
            return any(_is_irrefutable(one) for one in patterns)
    return False


def _types_of(error):
    """The names in an `except` that catch this error."""
    if error == "_exit":
        return set()
    if error == "MissingName":
        return {"MissingName", "ImportError", "Exception", "BaseException"}
    known = getattr(builtins, error, None)
    if isinstance(known, type):
        return {base.__name__ for base in known.__mro__}
    return {error, "Exception", "BaseException"}


def _first_text(node):
    """The start of a text that the code puts together, or None. `__package__` and `__name__` count as a relative name."""
    match node:
        case ast.Constant(value=str()):
            return node.value
        case ast.Name(id="__package__" | "__name__"):
            return "."
        case ast.JoinedStr(values=[first, *_]):
            return _first_text(first)
        case ast.FormattedValue():
            return _first_text(node.value)
        case ast.BinOp(op=ast.Add()):
            return _first_text(node.left)
        case ast.BinOp(op=ast.Mod()):
            return (_first_text(node.left) or "").partition("%")[0]
        case ast.Call(func=ast.Attribute(attr="format")):
            return (_first_text(node.func.value) or "").partition("{")[0]
    return None


class _Scope:
    """A block of code with its names. A class is no `outer` for the functions in it."""

    def __init__(self, own_names, outer=None, is_class=False):
        self.own_names, self.outer, self.is_class = own_names, outer, is_class
        self.names = {}  # at this point of the code, and after the block: at its end
        self.from_inside = {}  # what `global` and `nonlocal` put here

    def lookup(self, name):
        scope = self
        while scope is not None:
            if name in scope.names or name in scope.from_inside:
                return scope.names.get(name, _NOTHING) | scope.from_inside.get(name, _NOTHING)
            if name in scope.own_names and not scope.is_class:
                return _NOTHING
            scope = scope.outer
        return {Member("builtins", name)}

    def owner_of(self, name):
        scope = self
        while scope.outer is not None and name not in scope.own_names:
            scope = scope.outer
        return scope


class _Files:
    """The Python files of a plugin, and which of them an import can mean."""

    def __init__(self, source):
        # `checked` grows when one of these files imports a test file.
        self.root, self.entry, self.checked, tests = source, Path("__init__.py"), [], []
        if source.suffix == ".py" and source.is_file():
            self.root, self.entry = source.parent, Path(source.name)
            self.checked.append(self.entry)
        else:
            for folder, dirs, files in source.walk():
                dirs[:] = [name for name in dirs if not name.startswith(".") and name not in _NEVER_OF_THE_PLUGIN]
                for path in (folder / name for name in files if name.endswith(".py")):
                    if path.is_file():
                        file = path.relative_to(source)
                        (tests if _is_test(file) else self.checked).append(file)
        self.by_parts = {}
        for file in sorted([*self.checked, *tests], key=lambda file: file.name != "__init__.py"):
            parts = file.with_suffix("").parts
            self.by_parts.setdefault(parts[:-1] if parts[-1] == "__init__" else parts, file)
        self.trees, self.exports = {}, {}
        # How code names the whole plugin. A folder of a plugin is not where Python looks, so there `cron` and
        # `plugins` mean Hermes.
        self.places = {(self.root.name,)} - {(name,) for name in _inventory()[3]}
        nodes = [(file, node) for file in self.checked for node in ast.walk(self.tree(file))]
        self.changes_the_path = any(isinstance(node, ast.Attribute) and node.attr == "path" and
                                    isinstance(node.value, ast.Name) and node.value.id == "sys" for _, node in nodes)
        self.folders_of_programs = {file.parent for file, node in nodes if isinstance(node, ast.If) and
                                    any(isinstance(name, ast.Name) and name.id == "__name__" for name in ast.walk(node.test))}

    def tree(self, file):
        if file not in self.trees:
            try:
                # Parse bytes so Python honors the same encoding declaration as on import.
                self.trees[file] = ast.parse((self.root / file).read_bytes(), filename=file.as_posix())
            except (OSError, SyntaxError, ValueError, RecursionError):
                self.trees[file] = ast.Module([], [])
        return self.trees[file]

    def star_exports(self, file):
        if file not in self.exports:
            self.exports[file] = _star_exports(self.tree(file))
        return self.exports[file]

    def relative(self, file, level, module):
        """The parts of what `from ..module import` means in this file, or None for a place outside the plugin."""
        folder = file.parent.parts
        if level > len(folder) + 1:
            return None
        return (*folder[:len(folder) + 1 - level], *filter(None, (module or "").split(".")))

    def by_place(self, parts):
        """The parts below the plugin, when a full name such as `plugins.memory.sample.store` starts with its place."""
        return next((parts[len(place):] for place in self.places
                     if parts[:len(place)] == place and parts[len(place):] in self.by_parts), None)

    def in_the_path(self, file, parts):
        """The parts of an own file that Python finds before the module of Hermes with the same name, or None."""
        # Python looks first in the folder of the file that it runs as a program. A folder that is no package has such files.
        folder = file.parent.parts
        if file.parent in self.folders_of_programs or self.by_parts.get(folder, file).name != "__init__.py":
            if (*folder, *parts) in self.by_parts:
                return (*folder, *parts)
        if self.changes_the_path:
            return next((own for own in self.by_parts if own[-len(parts):] == parts), None)
        return None

    def has_name(self, parts, name):
        """Whether `from parts import name` can work with this own file."""
        if name in ("", "*") or (*parts, name) in self.by_parts:
            return True
        names = _bound_names(self.tree(self.by_parts[parts]).body)
        return not names.isdisjoint({name, "*", "__getattr__"})

    def looks_own(self, module, name):
        """Whether a name that Hermes does not have can be one of the plugin, found in a way that the check cannot see."""
        def is_part(parts):
            return any(own[start:start + len(parts)] == parts for own in self.by_parts for start in range(len(own)))

        parts = tuple(module.split("."))
        if is_part(parts) or name and is_part((*parts, name)):
            return True
        if name and parts[0] == "plugins":
            parts = (*parts, name)
        elif _current(module) in _inventory()[0]:
            return False
        # A local package can fall back to its install path, e.g. plugins.memory.openltm._db.
        return any(is_part(parts[start:]) or parts[start:start + 1] == (self.root.name,) and
                   parts[start + 1:] in {(), *self.by_parts} for start in range(1, len(parts)))


def _is_test(file):
    return (not _TEST_DIRS.isdisjoint(file.parts[:-1]) or file.name.startswith("test_") or
            file.name.endswith("_test.py") or file.name == "conftest.py")


class _Check(ast.NodeVisitor):
    """Follows what the names in the code of the plugin can be, without running it.

    Each `visit` of an expression returns the values that it can have. A block of code runs from its start to its end, and
    after a branch a name has the values of both ways. A function runs after the code around it, and again when a call
    gives it another value. Every value comes from the text of the plugin, so there is a last round with nothing new.
    """

    def __init__(self, files, entry, function):
        self.files, self.entry, self.function = files, entry, function
        self.found, self.written, self.seen = {}, set(), {}
        self.scopes, self.given, self.returned, self.members, self.bases = {}, {}, {}, {}, {}
        self.slots, self.seq_len, self.elements = {}, {}, {}
        self.entries, self.dict_keys, self.dict_values = {}, {}, {}
        self.yielded, self.is_generator, self.func_decorators = {}, set(), {}
        self.record_fields, self.always_raises = {}, {}
        self.file = self.node = self.scope = None
        self.catches = ()
        self.loop_breaks, self.loop_continues = [], []

    def run(self):
        self.changed = True
        rounds = 0
        while self.changed and rounds < 64:
            rounds += 1
            self.changed = False
            self.found = {}
            self.functions = []
            for file in self.files.checked:  # it can grow
                self._run(file, self.files.tree(file), None)
            for value in self._called_by_the_loader():
                self._call_value(None, value, [{Context()}], {}, _NOTHING, _NOTHING)
            for file, node, outer in self.functions:  # it grows too
                self._run(file, node, outer)
        return [finding for finding, use in self.found.items() if use not in self.written]

    def _called_by_the_loader(self):
        """The function that an entry point names, or the `register` of the module or the object that it names."""
        values = {OwnFile(self.entry)}
        for name in filter(None, self.function.split(".")):
            values = {value for value in self._attribute(None, values, name) if not isinstance(value, Module)}
        return values | self._attribute(None, values, "register")

    def _run(self, file, node, outer):
        """Runs a file or a function."""
        scope = self.scopes.get(node)
        if scope is None:
            body = node.body if isinstance(node.body, list) else [node.body]
            parameters = _all_parameters(node.args) if isinstance(node, _FUNCTIONS) else set()
            scope = self.scopes[node] = _Scope(_bound_names(body) | parameters)
        scope.outer = outer
        scope.names = dict(self.given.setdefault(node, {}))
        self.file, self.node, self.scope, self.catches = file, node, scope, ()
        self.loop_breaks, self.loop_continues = [], []
        try:
            if isinstance(node, ast.Lambda):
                self._add(self.returned, node, self.visit(node.body))
            else:
                self._visit_all(node.body)
        except RecursionError:
            # A diagnostic must not refuse source that the normal loader can handle.
            pass
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            if node in self.is_generator:
                if node in self.always_raises:
                    del self.always_raises[node]
                    self.changed = True
            else:
                outcome = self._block_raises(node.body)
                if outcome is not None:
                    if self.always_raises.get(node) != outcome:
                        self.always_raises[node] = outcome
                        self.changed = True
                elif node in self.always_raises:
                    del self.always_raises[node]
                    self.changed = True
        for name, values in scope.names.items():
            self._add(self.seen, (node, name), values)

    def _add(self, table, key, values):
        if not values <= table.get(key, _NOTHING):
            table[key] = table.get(key, _NOTHING) | values
            self.changed = True

    def _add_entry(self, key, name, values):
        if values:
            self.dict_keys.setdefault(key, set()).add(name)
            self._add(self.entries, (key, name), frozenset(values))

    def _record_seq_len(self, key, length):
        if key not in self.seq_len:
            self.seq_len[key] = length
            self.changed = True
        elif self.seq_len[key] is not None and self.seq_len[key] != length:
            self.seq_len[key] = None
            self.changed = True

    def _fn_decs(self, node):
        return self.func_decorators.get(node, _NOTHING) | _decorators(node)

    def _give(self, function, values, named, extra_pos=_NOTHING, extra_kw=_NOTHING):
        arguments, given = function.node.args, self.given.setdefault(function.node, {})
        pos_params = _parameters(arguments)
        start = function.bound
        for index, value in enumerate(values):
            slot = start + index
            if slot < len(pos_params):
                self._add(given, pos_params[slot], frozenset(value))
            elif arguments.vararg is not None:
                vkey = ("vararg", function.node)
                self._add(given, arguments.vararg.arg, frozenset({Sequence(vkey)}))
                self._add(self.slots, (vkey, slot - len(pos_params)), frozenset(value))
                self._add(self.elements, vkey, frozenset(value))
        if arguments.vararg is not None:
            vkey = ("vararg", function.node)
            self._add(given, arguments.vararg.arg, frozenset({Sequence(vkey)}))
            if extra_pos:
                self._add(self.elements, vkey, frozenset(extra_pos))
                for name in pos_params[start + len(values):]:
                    self._add(given, name, frozenset(extra_pos))
                self._record_seq_len(vkey, None)
            else:
                self._record_seq_len(vkey, max(0, start + len(values) - len(pos_params)))
        elif extra_pos:
            for name in pos_params[start + len(values):]:
                self._add(given, name, frozenset(extra_pos))
        kw_names = {arg.arg for arg in (*arguments.args, *arguments.kwonlyargs)}
        for name, value in named.items():
            if name in kw_names:
                self._add(given, name, frozenset(value))
            elif arguments.kwarg is not None:
                kkey = ("kwarg", function.node)
                self._add(given, arguments.kwarg.arg, frozenset({DictVal(kkey)}))
                self._add_entry(kkey, name, value)
                self._add(self.dict_values, kkey, frozenset(value))
        if arguments.kwarg is not None:
            kkey = ("kwarg", function.node)
            self._add(given, arguments.kwarg.arg, frozenset({DictVal(kkey)}))
            if extra_kw:
                self._add(self.dict_values, kkey, frozenset(extra_kw))

    def _member_of_file(self, file, name):
        parts = file.with_suffix("").parts
        parts = parts[:-1] if parts[-1] == "__init__" else parts
        scope = self.scopes.get(self.files.tree(file))
        if scope is not None and (name in scope.names or name in scope.from_inside):
            return scope.lookup(name)
        return self._own_file((*parts, name))

    def _own_file(self, parts):
        file = self.files.by_parts.get(parts)
        if file is None:
            return _NOTHING
        # The plugin imports it, so it is no test. Python runs the packages around it too.
        for end in range(len(parts) + 1):
            needed = self.files.by_parts.get(parts[:end])
            if needed is not None and needed not in self.files.checked:
                self.files.checked.append(needed)
                self.changed = True
        return frozenset({OwnFile(file)})

    def _ancestors(self, node):
        """The class and the classes that it gets its methods from."""
        found = [node]
        for one in found:  # it grows
            found += [base.node for base in self.bases.get(one, ()) if isinstance(base, Class) and base.node not in found]
        return found

    def _member_of_class(self, node, name):
        return next((self.members[one, name] for one in self._ancestors(node) if (one, name) in self.members), _NOTHING)

    def _attribute(self, node, values, name, error="AttributeError"):
        """The values of `x.name`, when `x` has these `values`. For `error` see `_check`."""
        found = set()
        for value in values:
            match value:
                case Context() if name in MISSING_CONTEXT:
                    self._missing(node, f"{_CONTEXT}.{name}", (value, name))
                case Module():
                    self._check(node, value.name, name, error, (value, name))
                    found |= self._imported(value.name, name)
                case OwnFile():
                    found |= self._member_of_file(value.file, name)
                case Object():
                    for member in self._member_of_class(value.node, name):
                        found |= self.returned.get(member.node, _NOTHING) if isinstance(member, Property) else {member}
                case Record(key=rkey, cls=cls):
                    found |= self.entries.get((rkey, name), _NOTHING)
                    if cls is not None:
                        for member in self._member_of_class(cls, name):
                            found |= self.returned.get(member.node, _NOTHING) if isinstance(member, Property) else {member}
                case Class():
                    for member in self._member_of_class(value.node, name):
                        if isinstance(member, Function):
                            found.add(Function(member.node, int("classmethod" in self._fn_decs(member.node))))
                        elif isinstance(member, ContextManager):
                            found.add(ContextManager(member.node, int("classmethod" in self._fn_decs(member.node))))
                        else:
                            found.add(member)
                case DictVal():
                    if name in ("get", "pop", "values", "items"):
                        found.add(BoundMethod(value, name))
        return found

    def _imported(self, module, name=""):
        """What an import of a full name gives."""
        parts = tuple(module.split("."))
        own = self.files.by_place(parts) if self.files.by_place(parts) is not None else self.files.in_the_path(self.file, parts)
        if own is not None and self.files.has_name(own, name):
            values = self._own_file(own)
            return self._attribute(None, values, name) if name else values
        modules, _, _, roots = _inventory()
        target = f"{module}.{name}" if name else module
        is_module = _current(target) in modules if parts[0] in roots else not name
        return {Module(target) if is_module else Member(module, name)}

    def _warn(self, node, name, reason, error, use=None):
        effect = ("A try block can catch this failure; the plugin can load with reduced features." if self._is_caught(error)
                  else "If this runs while loading and the error escapes, the plugin will not load.")
        self.found[Finding(self.file, node.lineno, name, f"{reason} {effect}")] = use

    def _is_caught(self, error):
        for handlers in reversed(self.catches):
            for types, outcome in handlers:
                if types & _types_of(error):
                    if outcome is None:
                        return True
                    error = outcome or error
                    break
        return False

    def _missing(self, node, name, use=None):
        self._warn(node, name, str(MissingName(name)), "MissingName", use)

    def _check(self, node, module, name="", error="ImportError", use=None):
        """`error` is what Python raises for a name that Hermes does not have. It is empty when the code only asks for it."""
        modules, _, _, roots = _inventory()
        parts = tuple(module.split("."))
        if parts[0] not in roots or self.files.by_place(parts) is not None or name and self.files.by_place((*parts, name)) is not None:
            return
        own = self.files.in_the_path(self.file, parts)
        if own is not None and self.files.has_name(own, name):
            return
        current = _current(module)
        missing = names_of(current, "missing")
        if name in missing or name == "*" and ("__all__" in missing or any(not other.startswith("_") for other in missing)):
            return self._missing(node, f"{current}.{name}", use)
        if self.files.looks_own(module, name):
            return
        if current not in modules:
            return self._warn(node, module, f"Hermes v1.0.8 does not have the module {module} either.", "ModuleNotFoundError")
        # Even a module with no copied code can be imported. Its missing names only fail when Python asks for them.
        if name in ("", "*", *_PYTHON_NAMES) or any(name in names_of(current, kind) for kind in ("copied", "own", "submodules")):
            return
        target = f"{module}.{name}"
        if error and _current(target) not in modules and _current(f"{current}.{name}") not in modules:
            self._warn(node, target, f"Hermes v1.0.8 does not have the name {target} either.", error, use)

    def _resolve_expr(self, expr, local_env=None):
        """Read-only value resolution without emitting findings, used for exception types and handler analysis."""
        match expr:
            case ast.Name():
                if local_env is not None and expr.id in local_env:
                    return local_env[expr.id]
                return self.scope.lookup(expr.id)
            case ast.Attribute():
                owners = self._resolve_expr(expr.value, local_env)
                found = set()
                for owner in owners:
                    match owner:
                        case Module():
                            found |= self._imported(owner.name, expr.attr)
                        case OwnFile():
                            found |= self._member_of_file(owner.file, expr.attr)
                        case Object() | Class():
                            found |= self._member_of_class(owner.node, expr.attr)
                return found
        return _NOTHING

    def _error_types_from_values(self, values):
        types = set()
        for value in values:
            match value:
                case Member(_, name):
                    types.add(name)
                case Class(node=cls_node):
                    types.add(cls_node.name)
                case Sequence(key=key):
                    types |= self._error_types_from_values(self.elements.get(key, _NOTHING))
        return types

    def _error_types(self, node):
        match node:
            case None:
                return {"BaseException"}
            case ast.Tuple():
                return set().union(*(self._error_types(one) for one in node.elts))
            case ast.Starred():
                return self._error_types(node.value)
            case _:
                resolved = self._error_types_from_values(self._resolve_expr(node))
                if resolved:
                    return resolved
                match node:
                    case ast.Name():
                        return {node.id}
                    case ast.Attribute():
                        return {node.attr}
                return set()

    def _static_truth(self, test):
        match test:
            case ast.Constant():
                return bool(test.value)
            case ast.UnaryOp(op=ast.Not()):
                inner = self._static_truth(test.operand)
                return None if inner is None else not inner
            case ast.BoolOp():
                vals = [self._static_truth(v) for v in test.values]
                if isinstance(test.op, ast.And):
                    if False in vals:
                        return False
                    if all(v is True for v in vals):
                        return True
                elif isinstance(test.op, ast.Or):
                    if True in vals:
                        return True
                    if all(v is False for v in vals):
                        return False
        return self._type_checking(test)

    def _is_suppress_with(self, with_node, local_env=None):
        for item in with_node.items:
            if isinstance(item.context_expr, ast.Call):
                if Member("contextlib", "suppress") in self._resolve_expr(item.context_expr.func, local_env):
                    return True
        return False

    def _call_raises(self, call_node, local_env=None):
        called = self._resolve_expr(call_node.func, local_env)
        if not called:
            return None
        if {Member("os", "_exit")} & called:
            return "_exit"
        if {Member("sys", "exit"), Member("builtins", "exit"), Member("builtins", "quit")} & called:
            return "SystemExit"
        outcomes = set()
        for value in called:
            if isinstance(value, Function) and value.node in self.always_raises:
                outcomes.add(self.always_raises[value.node])
            else:
                return None
        if not outcomes:
            return None
        if len(outcomes) == 1:
            return next(iter(outcomes))
        return "_exit" if outcomes == {"_exit"} else "Exception"

    def _block_raises(self, statements, handler_name=None, local_env=None):
        """If every path through `statements` raises or exits, return the error name ('' for re-raise). Else None."""
        env = {} if local_env is None else dict(local_env)
        for node in statements:
            match node:
                case ast.Raise():
                    return _raised_name(node, handler_name)
                case ast.Return() | ast.Break() | ast.Continue():
                    return None
                case ast.Import():
                    for alias in node.names:
                        if alias.asname is None:
                            name = alias.name.partition(".")[0]
                            env[name] = {Module(name)}
                        else:
                            env[alias.asname] = {Module(alias.name)}
                case ast.ImportFrom() if node.level == 0 and node.module:
                    for alias in node.names:
                        if alias.name != "*":
                            env[alias.asname or alias.name] = self._imported(node.module, alias.name)
                case ast.Expr(value=ast.Call() as call) | ast.Assign(value=ast.Call() as call) | ast.AnnAssign(value=ast.Call() as call):
                    if (outcome := self._call_raises(call, env)) is not None:
                        return outcome
                case ast.If():
                    truth = self._static_truth(node.test)
                    if truth is True:
                        if (outcome := self._block_raises(node.body, handler_name, env)) is not None:
                            return outcome
                    elif truth is False:
                        if (outcome := self._block_raises(node.orelse, handler_name, env)) is not None:
                            return outcome
                    elif node.orelse:
                        left = self._block_raises(node.body, handler_name, env)
                        right = self._block_raises(node.orelse, handler_name, env)
                        if left is not None and right is not None:
                            return left if left == right else (left or right)
                case ast.With() | ast.AsyncWith():
                    if not self._is_suppress_with(node, env):
                        if (outcome := self._block_raises(node.body, handler_name, env)) is not None:
                            return outcome
                case ast.Try() | ast.TryStar():
                    if (outcome := self._block_raises(node.finalbody, handler_name, env)) is not None:
                        return outcome
                    body_out = self._block_raises(node.body, handler_name, env)
                    if body_out is not None and not node.handlers:
                        return body_out
                    if body_out is not None and node.handlers:
                        handler_outs = [self._block_raises(h.body, h.name, env) for h in node.handlers]
                        if all(o is not None for o in handler_outs):
                            return body_out
            if any(isinstance(inner, (ast.Return, ast.Break, ast.Continue)) for inner in _own_nodes([node])):
                return None
        return None

    def _visit_all(self, nodes):
        for node in nodes:
            self.visit(node)

    def _branches(self, *branches):
        """Runs each branch from here. After them, a name has the values of all branches that reach their end."""
        before, ends = self.scope.names, []
        for branch in branches:
            self.scope.names = dict(before)
            self._visit_all(branch)
            if not _leaves(branch):
                ends.append(self.scope.names)
        self.scope.names = _merged(ends)

    def _set(self, name, values):
        owner = self.scope.owner_of(name)
        if owner is self.scope:
            owner.names[name] = frozenset(values)
        else:
            self._add(owner.from_inside, name, frozenset(values))

    def _iter_values(self, values):
        result = set()
        for value in values:
            match value:
                case Sequence(key=key) | Record(key=key):
                    result |= self.elements.get(key, _NOTHING)
                case Generator(node=fn):
                    result |= self.yielded.get(fn, _NOTHING)
        return result

    def _unpack(self, targets, values):
        star_idx = next((i for i, part in enumerate(targets) if isinstance(part, ast.Starred)), None)
        part_vals = [set() for _ in targets]
        for value in values:
            match value:
                case Sequence(key=key) | Record(key=key):
                    length = len(value.fields) if isinstance(value, Record) else self.seq_len.get(key)
                    if star_idx is None:
                        for i in range(len(targets)):
                            if (key, i) in self.slots:
                                part_vals[i] |= self.slots[(key, i)]
                            elif length is None:
                                part_vals[i] |= self.elements.get(key, _NOTHING)
                    else:
                        for i in range(star_idx):
                            if (key, i) in self.slots:
                                part_vals[i] |= self.slots[(key, i)]
                            elif length is None:
                                part_vals[i] |= self.elements.get(key, _NOTHING)
                        for i in range(star_idx + 1, len(targets)):
                            from_end = len(targets) - i
                            if length is not None and length >= from_end and (key, length - from_end) in self.slots:
                                part_vals[i] |= self.slots[(key, length - from_end)]
                            else:
                                part_vals[i] |= self.elements.get(key, _NOTHING)
                        elems = self.elements.get(key, _NOTHING)
                        if elems:
                            skey = ("star_unpack", targets[star_idx])
                            self._add(self.elements, skey, elems)
                            self._record_seq_len(skey, None)
                            part_vals[star_idx].add(Sequence(skey))
                case Generator(node=fn):
                    yielded = self.yielded.get(fn, _NOTHING)
                    for i in range(len(targets)):
                        if i == star_idx:
                            if yielded:
                                skey = ("star_unpack", targets[star_idx])
                                self._add(self.elements, skey, yielded)
                                self._record_seq_len(skey, None)
                                part_vals[i].add(Sequence(skey))
                        else:
                            part_vals[i] |= yielded
        for part, vals in zip(targets, part_vals):
            self._assign(part, frozenset(vals))

    def _assign(self, target, values=_NOTHING):
        match target:
            case ast.Name():
                self._set(target.id, values)
            case ast.Tuple() | ast.List():
                self._unpack(target.elts, values)
            case ast.Starred():
                self._assign(target.value, values)
            case ast.Attribute():
                for owner in self.visit(target.value):
                    self.written.add((owner, target.attr))
                    if isinstance(owner, (Object, Class)):
                        self._add(self.members, (owner.node, target.attr), frozenset(values))
                    elif isinstance(owner, OwnFile) and (scope := self.scopes.get(self.files.tree(owner.file))) is not None:
                        self._add(scope.from_inside, target.attr, frozenset(values))
            case ast.Subscript():
                owners = self.visit(target.value)
                self.visit(target.slice)
                for owner in owners:
                    if isinstance(owner, DictVal):
                        if isinstance(target.slice, ast.Constant) and isinstance(target.slice.value, str):
                            self._add_entry(owner.key, target.slice.value, values)
                        self._add(self.dict_values, owner.key, frozenset(values))
                    elif isinstance(owner, Sequence):
                        idx = _int_constant(target.slice)
                        if idx is not None and idx >= 0:
                            self._add(self.slots, (owner.key, idx), frozenset(values))
                        self._add(self.elements, owner.key, frozenset(values))
            case _:
                self.visit(target)

    def _assign_each(self, target, values):
        """Gives the variable of a loop each value of an iterable."""
        if isinstance(values, (ast.Tuple, ast.List)):
            self._assign(target, _NOTHING.union(*map(self.visit, values.elts)))
        else:
            self._assign(target, self._iter_values(self.visit(values)))

    def visit_Assign(self, node):
        match node:
            case ast.Assign(targets=[ast.Tuple() | ast.List() as target], value=ast.Tuple() | ast.List() as value) if (
                    len(target.elts) == len(value.elts) and not any(isinstance(one, ast.Starred) for one in (*target.elts, *value.elts))):
                pairs = list(zip(target.elts, map(self.visit, value.elts)))
            case _:
                values = self.visit(node.value)
                pairs = [(target, values) for target in node.targets]
        for target, values in pairs:
            self._assign(target, values)

    def visit_AnnAssign(self, node):  # Python does not run the annotation.
        if node.value is not None:
            self._assign(node.target, self.visit(node.value))

    def visit_AugAssign(self, node):
        self.visit(node.value)
        self._assign(node.target)

    def visit_Delete(self, node):
        for target in node.targets:
            self._assign(target)

    def visit_Return(self, node):
        if node.value is not None:
            self._add(self.returned, self.node, frozenset(self.visit(node.value)))

    def visit_Yield(self, node):
        if self.node not in self.is_generator:
            self.is_generator.add(self.node)
            self.changed = True
        if node.value is not None:
            self._add(self.yielded, self.node, frozenset(self.visit(node.value)))
        return _NOTHING

    def visit_YieldFrom(self, node):
        if self.node not in self.is_generator:
            self.is_generator.add(self.node)
            self.changed = True
        self._add(self.yielded, self.node, frozenset(self._iter_values(self.visit(node.value))))
        return _NOTHING

    def visit_Import(self, node):
        for alias in node.names:
            self._check(alias, alias.name)
            values = self._imported(alias.name)  # also without a name for it, because it can be a file of the plugin
            if alias.asname is None:
                name = alias.name.partition(".")[0]
                self._set(name, self._imported(name) if "." in alias.name else values)
            else:
                self._set(alias.asname, values)

    def visit_ImportFrom(self, node):
        for alias in node.names:
            if alias.name == "*":
                self._import_all(node, alias)
                continue
            if node.level:
                parts = self.files.relative(self.file, node.level, node.module)
                values = self._own_file(parts) if parts is not None else _NOTHING
                values = self._attribute(alias, values, alias.name) or self._own_file((*(parts or ()), alias.name))
            else:
                self._check(alias, node.module, alias.name)
                values = self._imported(node.module, alias.name)
            self._set(alias.asname or alias.name, values)

    def _import_all(self, node, alias):
        if node.level:
            parts = self.files.relative(self.file, node.level, node.module)
            values = self._own_file(parts) if parts is not None else _NOTHING
        else:
            self._check(alias, node.module, "*")
            values = self._imported(node.module)
        for value in values:
            if isinstance(value, OwnFile) and (scope := self.scopes.get(self.files.tree(value.file))) is not None:
                exports = self.files.star_exports(value.file)
                if exports is not None:
                    for name in exports:
                        self._set(name, self._member_of_file(value.file, name))
                else:
                    for name in dict.fromkeys(name for name in (*scope.names, *scope.from_inside) if not name.startswith("_")):
                        self._set(name, scope.lookup(name))

    def _type_checking(self, node):
        match node:
            case ast.Name() | ast.Attribute():
                values = self._resolve_expr(node)
                if {Member("typing", "TYPE_CHECKING"), Member("typing_extensions", "TYPE_CHECKING")} & values:
                    return False
            case ast.UnaryOp(op=ast.Not()):
                value = self._type_checking(node.operand)
                return None if value is None else not value
            case ast.BoolOp():
                values = [self._type_checking(value) for value in node.values]
                decides = isinstance(node.op, ast.Or)
                if decides in values:
                    return decides
        return None

    def visit_If(self, node):
        self.visit(node.test)
        runtime = self._type_checking(node.test)
        self._branches(*[body for body, never in ((node.body, False), (node.orelse, True)) if runtime is not never])

    def _visit_loop(self, body, orelse):
        before = dict(self.scope.names)
        breaks, continues = [], []
        self.loop_breaks.append(breaks)
        self.loop_continues.append(continues)
        self.scope.names = dict(before)
        self._visit_all(body)
        body_end = None if _leaves(body) else dict(self.scope.names)
        self.loop_breaks.pop()
        self.loop_continues.pop()
        to_else = [before, *continues] + ([body_end] if body_end is not None else [])
        self.scope.names = _merged(to_else)
        self._visit_all(orelse)
        ends = list(breaks)
        if not _leaves(orelse):
            ends.append(self.scope.names)
        self.scope.names = _merged(ends) if ends else before

    def visit_Break(self, node):
        if self.loop_breaks:
            self.loop_breaks[-1].append(dict(self.scope.names))

    def visit_Continue(self, node):
        if self.loop_continues:
            self.loop_continues[-1].append(dict(self.scope.names))

    def visit_While(self, node):
        self.visit(node.test)
        self._visit_loop(node.body, node.orelse)

    def visit_For(self, node):
        self._assign_each(node.target, node.iter)
        self._visit_loop(node.body, node.orelse)

    visit_AsyncFor = visit_For

    def visit_With(self, node):
        around = self.catches
        for item in node.items:
            cm_values = self.visit(item.context_expr)
            if isinstance(item.context_expr, ast.Call) and Member("contextlib", "suppress") in self._resolve_expr(item.context_expr.func):
                self.catches += ([(set().union(*(self._error_types(arg) for arg in item.context_expr.args)), None)],)
            if item.optional_vars is not None:
                entered = set()
                enter_name = "__aenter__" if isinstance(node, ast.AsyncWith) else "__enter__"
                for cm in cm_values:
                    match cm:
                        case ContextManager(node=fn_node):
                            entered |= self.yielded.get(fn_node, _NOTHING)
                        case Object():
                            for enter in self._attribute(None, {cm}, enter_name):
                                if isinstance(enter, Function):
                                    entered |= self.returned.get(enter.node, _NOTHING)
                self._assign(item.optional_vars, entered)
        self._visit_all(node.body)
        self.catches = around

    visit_AsyncWith = visit_With

    def visit_Try(self, node):
        around, before = self.catches, dict(self.scope.names)
        self.catches += ([(self._error_types(handler.type), self._block_raises(handler.body, handler.name))
                          for handler in node.handlers],)
        self._visit_all(node.body)
        self.catches = around
        self._visit_all(node.orelse)
        # A module that is there gives its names in the body. A handler only adds the names that the body does not have.
        body = [*node.body, *node.orelse]
        done, bound = {} if _leaves(body) else self.scope.names, _bound_names(body)
        for handler in node.handlers:
            self.scope.names = {**before, **({handler.name: _NOTHING} if handler.name else {})}
            self._visit_all(handler.body)
            if not _leaves(handler.body) and self._block_raises(handler.body, handler.name) is None:
                kept = {name: values for name, values in done.items() if name in bound}
                done = {**_merged([done, self.scope.names]), **kept}
        self.scope.names = done or before  # `finally` also runs when each way leaves
        self._visit_all(node.finalbody)

    visit_TryStar = visit_Try

    def _bind_pattern(self, pattern, subject):
        match pattern:
            case ast.MatchAs(pattern=None, name=name):
                if name is not None:
                    self._set(name, subject)
            case ast.MatchAs(pattern=inner, name=name):
                self._bind_pattern(inner, subject)
                if name is not None:
                    self._set(name, subject)
            case ast.MatchOr(patterns=patterns):
                before, ends = dict(self.scope.names), []
                for one in patterns:
                    self.scope.names = dict(before)
                    self._bind_pattern(one, subject)
                    ends.append(self.scope.names)
                self.scope.names = _merged(ends)
            case ast.MatchSequence(patterns=patterns):
                star_idx = next((i for i, p in enumerate(patterns) if isinstance(p, ast.MatchStar)), None)
                part_vals = [set() for _ in patterns]
                for value in subject:
                    if isinstance(value, (Sequence, Record)):
                        key = value.key
                        length = len(value.fields) if isinstance(value, Record) else self.seq_len.get(key)
                        if star_idx is None:
                            for i in range(len(patterns)):
                                if (key, i) in self.slots:
                                    part_vals[i] |= self.slots[(key, i)]
                                elif length is None:
                                    part_vals[i] |= self.elements.get(key, _NOTHING)
                        else:
                            for i in range(star_idx):
                                if (key, i) in self.slots:
                                    part_vals[i] |= self.slots[(key, i)]
                                elif length is None:
                                    part_vals[i] |= self.elements.get(key, _NOTHING)
                            for i in range(star_idx + 1, len(patterns)):
                                from_end = len(patterns) - i
                                if length is not None and length >= from_end and (key, length - from_end) in self.slots:
                                    part_vals[i] |= self.slots[(key, length - from_end)]
                                else:
                                    part_vals[i] |= self.elements.get(key, _NOTHING)
                            star_pat = patterns[star_idx]
                            if star_pat.name is not None:
                                elems = self.elements.get(key, _NOTHING)
                                if elems:
                                    skey = ("match_star", star_pat)
                                    self._add(self.elements, skey, elems)
                                    self._record_seq_len(skey, None)
                                    part_vals[star_idx].add(Sequence(skey))
                for pat, vals in zip(patterns, part_vals):
                    if isinstance(pat, ast.MatchStar):
                        if pat.name is not None:
                            self._set(pat.name, vals)
                    else:
                        self._bind_pattern(pat, frozenset(vals))
            case ast.MatchMapping(keys=keys, patterns=patterns, rest=rest):
                for key_node, pat in zip(keys, patterns):
                    self.visit(key_node)
                    str_key = key_node.value if isinstance(key_node, ast.Constant) and isinstance(key_node.value, str) else None
                    vals = set()
                    for value in subject:
                        if isinstance(value, DictVal):
                            if str_key is not None:
                                vals |= self.entries.get((value.key, str_key), _NOTHING)
                            else:
                                vals |= self.dict_values.get(value.key, _NOTHING)
                    self._bind_pattern(pat, frozenset(vals))
                if rest is not None:
                    rest_vals = set()
                    for value in subject:
                        if isinstance(value, DictVal):
                            rest_vals |= self.dict_values.get(value.key, _NOTHING)
                    if rest_vals:
                        rkey = ("match_rest", pattern)
                        self._add(self.dict_values, rkey, frozenset(rest_vals))
                        self._set(rest, {DictVal(rkey)})
                    else:
                        self._set(rest, _NOTHING)
            case ast.MatchClass(cls=cls_node, patterns=pos_pats, kwd_attrs=kwd_attrs, kwd_patterns=kwd_pats):
                self.visit(cls_node)
                for i, pat in enumerate(pos_pats):
                    vals = set()
                    for value in subject:
                        if isinstance(value, Record):
                            vals |= self.slots.get((value.key, i), _NOTHING)
                    self._bind_pattern(pat, frozenset(vals))
                for attr, pat in zip(kwd_attrs, kwd_pats):
                    self._bind_pattern(pat, frozenset(self._attribute(None, subject, attr)))
            case ast.MatchValue(value=val_node):
                self.visit(val_node)
            case ast.MatchSingleton():
                pass

    def visit_Match(self, node):
        subject = frozenset(self.visit(node.subject))
        before = dict(self.scope.names)
        exhaustive = any(case.guard is None and _is_irrefutable(case.pattern) for case in node.cases)
        ends = [] if exhaustive else [before]
        for case in node.cases:
            self.scope.names = dict(before)
            self._bind_pattern(case.pattern, subject)
            if case.guard is not None:
                self.visit(case.guard)
            self._visit_all(case.body)
            if not _leaves(case.body):
                ends.append(self.scope.names)
        self.scope.names = _merged(ends) if ends else before

    def _decorator_kinds(self, node):
        kinds = set()
        for dec in getattr(node, "decorator_list", ()):
            vals = self.visit(dec)
            if {Member("builtins", "property"), Member("functools", "cached_property")} & vals:
                kinds.add("property")
            if {Member("contextlib", "contextmanager"), Member("contextlib", "asynccontextmanager")} & vals:
                kinds.add("contextmanager")
            if Member("builtins", "staticmethod") in vals:
                kinds.add("staticmethod")
            if Member("builtins", "classmethod") in vals:
                kinds.add("classmethod")
            if isinstance(dec, ast.Attribute) and dec.attr in ("setter", "deleter"):
                kinds.add("accessor")
        return frozenset(kinds)

    def _function(self, node):
        kinds = self._decorator_kinds(node)
        if kinds:
            self._add(self.func_decorators, node, kinds)
        self._visit_all([*node.args.defaults, *filter(None, node.args.kw_defaults)])
        outer = self.scope
        while outer.is_class:
            outer = outer.outer
        self.functions.append((self.file, node, outer))
        all_kinds = self.func_decorators.get(node, _NOTHING)
        if "property" in all_kinds:
            return frozenset({Property(node)})
        if "contextmanager" in all_kinds:
            return frozenset({ContextManager(node)})
        return frozenset({Function(node)})

    def visit_FunctionDef(self, node):
        values = self._function(node)
        if "accessor" in self.func_decorators.get(node, _NOTHING):
            existing = self.scope.names.get(node.name, _NOTHING)
            if any(isinstance(v, Property) for v in existing):
                return
        self._set(node.name, values)

    visit_AsyncFunctionDef = visit_FunctionDef
    visit_Lambda = _function

    def visit_ClassDef(self, node):
        self._visit_all([*node.decorator_list, *node.keywords])
        base_values = _NOTHING.union(*map(self.visit, node.bases))
        self._add(self.bases, node, base_values)
        if {Member("typing", "NamedTuple"), Member("typing_extensions", "NamedTuple")} & base_values:
            fields = tuple(
                stmt.target.id
                for stmt in node.body
                if isinstance(stmt, ast.AnnAssign) and isinstance(stmt.target, ast.Name)
            )
            if self.record_fields.get(node) != fields:
                self.record_fields[node] = fields
                self.changed = True
        around, self.scope = self.scope, _Scope(_bound_names(node.body), self.scope, is_class=True)
        self._visit_all(node.body)
        members, self.scope = self.scope.names, around
        for name, values in members.items():
            for value in values:
                if isinstance(value, Function) and value.bound == 0:
                    value = Function(value.node, int("staticmethod" not in self._fn_decs(value.node)))
                elif isinstance(value, ContextManager) and value.bound == 0:
                    value = ContextManager(value.node, int("staticmethod" not in self._fn_decs(value.node)))
                self._add(self.members, (node, name), frozenset({value}))
        for method in [method for one in self._ancestors(node) for method in one.body if isinstance(method, _FUNCTIONS)]:
            decs = self._fn_decs(method)
            if "staticmethod" not in decs:
                self._give(Function(method), [{Class(node) if "classmethod" in decs else Object(node)}], {})
        self._set(node.name, {Class(node)})

    def generic_visit(self, node):
        super().generic_visit(node)
        return _NOTHING

    def visit_Name(self, node):
        return self.scope.lookup(node.id)

    def visit_Attribute(self, node):
        return self._attribute(node, self.visit(node.value), node.attr)

    def visit_NamedExpr(self, node):
        values = self.visit(node.value)
        self._assign(node.target, values)
        return values

    def visit_Await(self, node):
        return self.visit(node.value)

    def visit_IfExp(self, node):
        self.visit(node.test)
        return self.visit(node.body) | self.visit(node.orelse)

    def visit_BoolOp(self, node):
        return _NOTHING.union(*map(self.visit, node.values))

    def _visit_sequence(self, node):
        pos_idx, exact = 0, True
        for elt in node.elts:
            if isinstance(elt, ast.Starred):
                svals = self.visit(elt.value)
                lengths = {
                    len(v.fields) if isinstance(v, Record) else self.seq_len.get(v.key)
                    for v in svals if isinstance(v, (Sequence, Record))
                }
                if exact and svals and all(isinstance(v, (Sequence, Record)) for v in svals) and len(lengths) == 1 and None not in lengths:
                    length = next(iter(lengths))
                    for i in range(length):
                        vals = _NOTHING.union(*(self.slots.get((v.key, i), _NOTHING) for v in svals))
                        self._add(self.slots, (node, pos_idx), vals)
                        self._add(self.elements, node, vals)
                        pos_idx += 1
                else:
                    exact = False
                    self._add(self.elements, node, frozenset(self._iter_values(svals)))
            else:
                vals = frozenset(self.visit(elt))
                if exact:
                    self._add(self.slots, (node, pos_idx), vals)
                    pos_idx += 1
                self._add(self.elements, node, vals)
        if not self.elements.get(node):
            return _NOTHING
        self._record_seq_len(node, pos_idx if exact else None)
        return frozenset({Sequence(node)})

    visit_Tuple = visit_List = _visit_sequence

    def visit_Dict(self, node):
        for key_node, val_node in zip(node.keys, node.values):
            if key_node is None:
                for other in self.visit(val_node):
                    if isinstance(other, DictVal):
                        for kname in list(self.dict_keys.get(other.key, ())):
                            self._add_entry(node, kname, self.entries.get((other.key, kname), _NOTHING))
                        self._add(self.dict_values, node, self.dict_values.get(other.key, _NOTHING))
            else:
                self.visit(key_node)
                vals = frozenset(self.visit(val_node))
                if isinstance(key_node, ast.Constant) and isinstance(key_node.value, str):
                    self._add_entry(node, key_node.value, vals)
                self._add(self.dict_values, node, vals)
        return frozenset({DictVal(node)}) if self.dict_values.get(node) else _NOTHING

    def visit_Subscript(self, node):
        owners = self.visit(node.value)
        if isinstance(node.slice, ast.Slice):
            for part in (node.slice.lower, node.slice.upper, node.slice.step):
                if part is not None:
                    self.visit(part)
            elems = set()
            for owner in owners:
                if isinstance(owner, (Sequence, Record)):
                    elems |= self.elements.get(owner.key, _NOTHING)
            if elems:
                self._add(self.elements, node, frozenset(elems))
                self._record_seq_len(node, None)
                return frozenset({Sequence(node)})
            return _NOTHING
        self.visit(node.slice)
        idx = _int_constant(node.slice)
        str_key = node.slice.value if isinstance(node.slice, ast.Constant) and isinstance(node.slice.value, str) else None
        result = set()
        for owner in owners:
            match owner:
                case Sequence(key=key) | Record(key=key):
                    if idx is not None:
                        length = len(owner.fields) if isinstance(owner, Record) else self.seq_len.get(key)
                        actual = idx if idx >= 0 else (length + idx if length is not None else None)
                        if actual is not None and (key, actual) in self.slots:
                            result |= self.slots[(key, actual)]
                        elif length is None:
                            result |= self.elements.get(key, _NOTHING)
                    else:
                        result |= self.elements.get(key, _NOTHING)
                case DictVal(key=key):
                    if str_key is not None:
                        result |= self.entries.get((key, str_key), _NOTHING)
                    else:
                        result |= self.dict_values.get(key, _NOTHING)
        return result

    def _comprehension(self, node):
        around = self.scope
        self.scope = _Scope(_bound_names(one.target for one in node.generators), around)
        for one in node.generators:
            self._assign_each(one.target, one.iter)
            self._visit_all(one.ifs)
        if isinstance(node, ast.DictComp):
            self.visit(node.key)
            vals = frozenset(self.visit(node.value))
            self.scope = around
            if vals:
                self._add(self.dict_values, node, vals)
                return frozenset({DictVal(node)})
            return _NOTHING
        vals = frozenset(self.visit(node.elt))
        self.scope = around
        if vals:
            self._add(self.elements, node, vals)
            self._record_seq_len(node, None)
            return frozenset({Sequence(node)})
        return _NOTHING

    visit_ListComp = visit_SetComp = visit_DictComp = visit_GeneratorExp = _comprehension

    def _expand_call_args(self, node):
        pos_vals, extra_pos, exact = [], set(), True
        for arg in node.args:
            if isinstance(arg, ast.Starred):
                svals = self.visit(arg.value)
                lengths = {
                    len(v.fields) if isinstance(v, Record) else self.seq_len.get(v.key)
                    for v in svals if isinstance(v, (Sequence, Record))
                }
                if exact and svals and all(isinstance(v, (Sequence, Record)) for v in svals) and len(lengths) == 1 and None not in lengths:
                    length = next(iter(lengths))
                    for i in range(length):
                        pos_vals.append(_NOTHING.union(*(self.slots.get((v.key, i), _NOTHING) for v in svals)))
                else:
                    exact = False
                    extra_pos |= self._iter_values(svals)
            else:
                vals = self.visit(arg)
                if exact:
                    pos_vals.append(vals)
                else:
                    extra_pos |= vals
        named, extra_kw = {}, set()
        for kw in node.keywords:
            if kw.arg is None:
                for mapping in self.visit(kw.value):
                    if isinstance(mapping, DictVal):
                        for kname in list(self.dict_keys.get(mapping.key, ())):
                            named[kname] = named.get(kname, _NOTHING) | self.entries.get((mapping.key, kname), _NOTHING)
                        extra_kw |= self.dict_values.get(mapping.key, _NOTHING)
            else:
                named[kw.arg] = named.get(kw.arg, _NOTHING) | frozenset(self.visit(kw.value))
        return pos_vals, named, frozenset(extra_pos), frozenset(extra_kw)

    def _fill_record(self, rkey, fields, start, pos_vals, named, extra_pos):
        for index, val in enumerate(pos_vals):
            slot = start + index
            if slot < len(fields):
                self._add(self.slots, (rkey, slot), frozenset(val))
                self._add_entry(rkey, fields[slot], val)
                self._add(self.elements, rkey, frozenset(val))
        if extra_pos:
            for slot in range(start + len(pos_vals), len(fields)):
                self._add(self.slots, (rkey, slot), frozenset(extra_pos))
                self._add_entry(rkey, fields[slot], extra_pos)
            self._add(self.elements, rkey, frozenset(extra_pos))
        for fname, val in named.items():
            if fname in fields:
                slot = fields.index(fname)
                self._add(self.slots, (rkey, slot), frozenset(val))
                self._add_entry(rkey, fname, val)
                self._add(self.elements, rkey, frozenset(val))
        self._record_seq_len(rkey, len(fields))

    def _copy_record(self, src_key, dst_key, fields):
        for i, fname in enumerate(fields):
            vals = self.slots.get((src_key, i), _NOTHING) | self.entries.get((src_key, fname), _NOTHING)
            if vals:
                self._add(self.slots, (dst_key, i), vals)
                self._add_entry(dst_key, fname, vals)
                self._add(self.elements, dst_key, vals)

    def _follow_path(self, node, target, path):
        current = target
        for part in path:
            current = self._attribute(node, current, part)
        return current

    def _call_value(self, node, value, pos_vals, named, extra_pos, extra_kw):
        result = set()
        match value:
            case Function():
                self._give(value, pos_vals, named, extra_pos, extra_kw)
                if value.node in self.is_generator:
                    result.add(Generator(value.node))
                else:
                    result |= self.returned.get(value.node, _NOTHING)
            case ContextManager():
                self._give(Function(value.node, value.bound), pos_vals, named, extra_pos, extra_kw)
                result.add(value)
            case Class():
                if value.node in self.record_fields:
                    fields = self.record_fields[value.node]
                    rkey = ("record", node or value.node)
                    self._fill_record(rkey, fields, 0, pos_vals, named, extra_pos)
                    result.add(Record(rkey, fields, cls=value.node))
                else:
                    for start in self._attribute(node, {Object(value.node)}, "__init__"):
                        if isinstance(start, Function):
                            self._give(start, pos_vals, named, extra_pos, extra_kw)
                    result.add(Object(value.node))
            case PartialClass(node=cls_node, bound=bound):
                for start in self._attribute(node, {Object(cls_node)}, "__init__"):
                    if isinstance(start, Function):
                        self._give(Function(start.node, start.bound + bound), pos_vals, named, extra_pos, extra_kw)
                result.add(Object(cls_node))
            case RecordType(key=src_key, fields=fields, bound=bound, cls=cls):
                rkey = ("record", node or src_key)
                self._copy_record(src_key, rkey, fields)
                self._fill_record(rkey, fields, bound, pos_vals, named, extra_pos)
                result.add(Record(rkey, fields, cls=cls))
            case AttrGetter(paths=paths) if pos_vals:
                target = pos_vals[0]
                if len(paths) == 1:
                    result |= self._follow_path(node, target, paths[0])
                else:
                    skey = ("attrgetter", node)
                    for i, path in enumerate(paths):
                        vals = frozenset(self._follow_path(node, target, path))
                        self._add(self.slots, (skey, i), vals)
                        self._add(self.elements, skey, vals)
                    if self.elements.get(skey):
                        self._record_seq_len(skey, len(paths))
                        result.add(Sequence(skey))
            case BoundMethod(owner=DictVal(key=dkey), name="get" | "pop"):
                key_node = node.args[0] if node is not None and node.args and not isinstance(node.args[0], ast.Starred) else None
                if isinstance(key_node, ast.Constant) and isinstance(key_node.value, str):
                    result |= self.entries.get((dkey, key_node.value), _NOTHING)
                else:
                    result |= self.dict_values.get(dkey, _NOTHING)
                if len(pos_vals) >= 2:
                    result |= pos_vals[1]
                elif "default" in named:
                    result |= named["default"]
            case BoundMethod(owner=DictVal(key=dkey), name="values"):
                vals = self.dict_values.get(dkey, _NOTHING)
                if vals:
                    skey = ("dict_values", dkey)
                    self._add(self.elements, skey, vals)
                    self._record_seq_len(skey, None)
                    result.add(Sequence(skey))
            case BoundMethod(owner=DictVal(key=dkey), name="items"):
                vals = self.dict_values.get(dkey, _NOTHING)
                if vals:
                    ikey = ("dict_item", dkey)
                    self._add(self.slots, (ikey, 1), vals)
                    self._add(self.elements, ikey, vals)
                    self._record_seq_len(ikey, 2)
                    skey = ("dict_items", dkey)
                    self._add(self.elements, skey, frozenset({Sequence(ikey)}))
                    self._record_seq_len(skey, None)
                    result.add(Sequence(skey))
        return result

    def visit_Call(self, node):
        called = self.visit(node.func)
        pos_vals, named, extra_pos, extra_kw = self._expand_call_args(node)
        result = set()
        for value in called:
            match value:
                case Function() | ContextManager() | Class() | PartialClass() | RecordType() | AttrGetter() | BoundMethod():
                    result |= self._call_value(node, value, pos_vals, named, extra_pos, extra_kw)
                case Member("builtins", "super") if isinstance(self.node, _FUNCTIONS):
                    for name in _parameters(self.node.args)[:1]:
                        result |= {type(owner)(one) for owner in self.given[self.node].get(name, ())
                                   if isinstance(owner, (Object, Class)) for one in self._ancestors(owner.node)[1:]}
                case Member("functools", "partial") if pos_vals:
                    bound_pos = pos_vals[1:]
                    step = len(bound_pos)
                    for target in pos_vals[0]:
                        match target:
                            case Function(node=fn_node, bound=bound):
                                self._give(target, bound_pos, named, extra_pos, extra_kw)
                                cap = len(_parameters(fn_node.args)) + 8
                                result.add(Function(fn_node, min(bound + step, cap)))
                            case ContextManager(node=fn_node, bound=bound):
                                self._give(Function(fn_node, bound), bound_pos, named, extra_pos, extra_kw)
                                cap = len(_parameters(fn_node.args)) + 8
                                result.add(ContextManager(fn_node, min(bound + step, cap)))
                            case Class(node=cls_node):
                                if cls_node in self.record_fields:
                                    fields = self.record_fields[cls_node]
                                    pkey = ("partial_rec", node)
                                    self._fill_record(pkey, fields, 0, bound_pos, named, extra_pos)
                                    result.add(RecordType(pkey, fields, min(step, len(fields)), cls=cls_node))
                                else:
                                    for start in self._attribute(node, {Object(cls_node)}, "__init__"):
                                        if isinstance(start, Function):
                                            self._give(start, bound_pos, named, extra_pos, extra_kw)
                                    result.add(PartialClass(cls_node, min(step, 16)))
                            case PartialClass(node=cls_node, bound=bound):
                                for start in self._attribute(node, {Object(cls_node)}, "__init__"):
                                    if isinstance(start, Function):
                                        self._give(Function(start.node, start.bound + bound), bound_pos, named, extra_pos, extra_kw)
                                result.add(PartialClass(cls_node, min(bound + step, 16)))
                            case RecordType(key=rkey, fields=fields, bound=bound, cls=cls):
                                pkey = ("partial_rec", node)
                                self._copy_record(rkey, pkey, fields)
                                self._fill_record(pkey, fields, bound, bound_pos, named, extra_pos)
                                result.add(RecordType(pkey, fields, min(bound + step, len(fields)), cls=cls))
                            case _:
                                result.add(target)
                case Member("typing", "cast") | Member("typing_extensions", "cast"):
                    if len(pos_vals) >= 2:
                        result |= pos_vals[1]
                    elif "val" in named:
                        result |= named["val"]
                case Member("builtins", "next") if pos_vals:
                    result |= self._iter_values(pos_vals[0])
                    if len(pos_vals) >= 2:
                        result |= pos_vals[1]
                case Member("builtins", "iter") if len(pos_vals) == 1:
                    result |= pos_vals[0]
                case Member("builtins", "tuple" | "list") if len(pos_vals) == 1:
                    elems = frozenset(self._iter_values(pos_vals[0]))
                    if elems:
                        self._add(self.elements, node, elems)
                        self._record_seq_len(node, None)
                        result.add(Sequence(node))
                case Member("collections", "namedtuple") if len(node.args) >= 2 and not any(isinstance(a, ast.Starred) for a in node.args[:2]):
                    fields = _field_names_arg(node.args[1])
                    if fields:
                        result.add(RecordType(("namedtuple", node), fields))
                case Member("typing", "NamedTuple") | Member("typing_extensions", "NamedTuple"):
                    fields = _typing_namedtuple_fields(node)
                    if fields:
                        result.add(RecordType(("namedtuple", node), fields))
                case Member("operator", "attrgetter") if node.args and all(isinstance(a, ast.Constant) and isinstance(a.value, str) for a in node.args):
                    paths = tuple(tuple(a.value.split(".")) for a in node.args)
                    result.add(AttrGetter(paths))
                case Member("builtins", "getattr" | "hasattr") if len(pos_vals) > 1 and len(node.args) > 1 and not isinstance(node.args[0], ast.Starred) and not isinstance(node.args[1], ast.Starred):
                    match node.args[1]:
                        case ast.Constant(value=str(name)):
                            result |= self._attribute(node, pos_vals[0], name, "")
                case Member("importlib", "import_module") | Member("builtins", "__import__"):
                    result |= self._import_by_name(node, value.name == "__import__")
        return result

    def _import_by_name(self, node, is_low_level):
        given = dict(zip(("name", "globals", "locals", "fromlist", "level") if is_low_level else ("name", "package"), node.args))
        given |= {keyword.arg: keyword.value for keyword in node.keywords}
        name, level, package = map(given.get, ("name", "level", "package"))
        if name is None or level is not None and not (isinstance(level, ast.Constant) and level.value == 0):
            return _NOTHING
        text = _first_text(name)
        match name, package:
            case ast.Constant(value=str()), ast.Constant(value=str()):
                with suppress(ImportError):
                    text = resolve_name(text, package.value)
        if text is not None and text.startswith("."):
            if not isinstance(name, ast.Constant):
                return _NOTHING
            parts = self.files.relative(self.file, len(text) - len(text.lstrip(".")), text.lstrip("."))
            return self._own_file(parts) if parts is not None else _NOTHING
        if not isinstance(name, ast.Constant):
            root, dot, _ = (text or "").partition(".")
            if not dot or root in _inventory()[3]:
                self.found[Finding(self.file, node.lineno, None, "Module name is computed; ferrmes cannot check it.")] = None
            return _NOTHING
        if text is None:
            return _NOTHING
        self._check(node, text)
        names = given.get("fromlist")
        if isinstance(names, (ast.List, ast.Tuple)):
            for one in names.elts:
                if isinstance(one, ast.Constant) and isinstance(one.value, str):
                    self._check(node, text, one.value, "")
        return self._imported(text if names is not None or not is_low_level else text.partition(".")[0])


def check_missing_names(source: Path, entry: Path | None = None, function: str = "") -> list[Finding]:
    """`source` is the folder of a plugin or one source file. The loader gives ctx to `register` in its file `entry`, or to
    the `function` that an entry point names there."""
    files = _Files(source)
    found = _Check(files, entry or files.entry, function).run()
    return sorted(found, key=lambda finding: (finding.file, finding.line, finding.name or ""))


def missing_names(source: Path, entry: Path | None = None, function: str = "") -> list[str]:
    """One line for each message, with all places in the code that it is about."""
    places = {}
    for finding in check_missing_names(source, entry, function):
        places.setdefault(finding.message, []).append(finding.place)
    return [f"{', '.join(where)}: {message}" for message, where in places.items()]
