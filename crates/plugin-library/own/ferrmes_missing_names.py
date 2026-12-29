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
    is_bound: bool = False  # It already has its first argument, the object or the class.


@dataclass(frozen=True, slots=True)
class Class:
    node: ast.ClassDef


@dataclass(frozen=True, slots=True)
class Object:
    node: ast.ClassDef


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


def _leaves(statements, how=(ast.Return, ast.Raise)):
    """Whether the block always leaves the function in one of these ways. `break` keeps the names for after the loop."""
    for node in statements:
        if isinstance(node, how):
            return True
        if isinstance(node, ast.If) and node.orelse and _leaves(node.body, how) and _leaves(node.orelse, how):
            return True
        if any(isinstance(inner, _JUMPS) and not isinstance(inner, how) for inner in _own_nodes([node])):
            return False
    return False


def _error_types(node):
    match node:
        case None:
            return {"BaseException"}
        case ast.Tuple():
            return set().union(*map(_error_types, node.elts))
        case ast.Name():
            return {node.id}
        case ast.Attribute(value=ast.Name(id="builtins")):
            return {node.attr}
    return set()


def _outcome(handler):
    """What the handler makes of the error: None for the end of it, "" for the same error, or the type of another one."""
    if not _leaves(handler.body, ast.Raise):
        return None
    raised = next(node.exc for node in _own_nodes(handler.body) if isinstance(node, ast.Raise))
    if isinstance(raised, ast.Call):
        raised = raised.func
    match raised:
        case ast.Name() if raised.id != handler.name:
            return raised.id
        case ast.Attribute():
            return raised.attr
    return ""


def _types_of(error):
    """The names in an `except` that catch this error."""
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
        self.trees = {}
        # How code names the whole plugin. A folder of a plugin is not where Python looks, so there `cron` means Hermes.
        self.places = {(self.root.name,)} - {(name,) for name in _inventory()[3]}
        for depth in (2, 3):
            parts = self.root.parts[-depth:]
            if len(parts) == depth and parts[0] == "plugins":
                # A bundled plugin's absolute spelling can also exist in the Hermes inventory.
                self.places.add(parts)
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
        self.file = self.node = self.scope = None
        self.catches = ()

    def run(self):
        self.changed = True
        while self.changed:
            self.changed = False
            self.functions = []
            for file in self.files.checked:  # it can grow
                self._run(file, self.files.tree(file), None)
            for value in self._called_by_the_loader():
                if isinstance(value, Function):
                    self._give(value, [{Context()}], {})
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
        try:
            if isinstance(node, ast.Lambda):
                self._add(self.returned, node, self.visit(node.body))
            else:
                self._visit_all(node.body)
        except RecursionError:
            # A diagnostic must not refuse source that the normal loader can handle.
            pass
        for name, values in scope.names.items():
            self._add(self.seen, (node, name), values)

    def _add(self, table, key, values):
        if not values <= table.get(key, _NOTHING):
            table[key] = table.get(key, _NOTHING) | values
            self.changed = True

    def _give(self, function, values, named):
        arguments, given = function.node.args, self.given.setdefault(function.node, {})
        for name, value in (*zip(_parameters(arguments)[function.is_bound:], values), *named.items()):
            if name in _all_parameters(arguments):
                self._add(given, name, frozenset(value))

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
                    found |= self._member_of_class(value.node, name)
                case Class():
                    found |= {Function(member.node, "classmethod" in _decorators(member.node))
                              if isinstance(member, Function) else member for member in self._member_of_class(value.node, name)}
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
        self._warn(node, name, str(MissingName(name)), "ImportError", use)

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

    def _assign(self, target, values=_NOTHING):
        match target:
            case ast.Name():
                self._set(target.id, values)
            case ast.Tuple() | ast.List():
                for part in target.elts:
                    self._assign(part)
            case ast.Starred():
                self._assign(target.value)
            case ast.Attribute():
                for owner in self.visit(target.value):
                    self.written.add((owner, target.attr))
                    if isinstance(owner, (Object, Class)):
                        self._add(self.members, (owner.node, target.attr), frozenset(values))
                    elif isinstance(owner, OwnFile) and (scope := self.scopes.get(self.files.tree(owner.file))) is not None:
                        self._add(scope.from_inside, target.attr, frozenset(values))
            case _:
                self.visit(target)

    def _assign_each(self, target, values):
        """Gives the variable of a loop each value of a list that stands in the loop itself."""
        if isinstance(values, (ast.Tuple, ast.List)):
            self._assign(target, _NOTHING.union(*map(self.visit, values.elts)))
        else:
            self.visit(values)
            self._assign(target)

    def visit_Assign(self, node):
        match node:
            case ast.Assign(targets=[ast.Tuple() as target], value=ast.Tuple() as value) if (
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
                for name in [name for name in scope.names if not name.startswith("_")]:
                    self._set(name, scope.lookup(name))

    def _type_checking(self, node):
        match node:
            case ast.Name() | ast.Attribute():
                values = self.visit(node)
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

    def visit_While(self, node):
        self.visit(node.test)
        self._branches(node.body, ())
        self._visit_all(node.orelse)

    def visit_For(self, node):
        self._assign_each(node.target, node.iter)
        self._branches(node.body, ())
        self._visit_all(node.orelse)

    visit_AsyncFor = visit_For

    def visit_With(self, node):
        around = self.catches
        for item in node.items:
            self.visit(item.context_expr)
            if isinstance(item.context_expr, ast.Call) and Member("contextlib", "suppress") in self.visit(item.context_expr.func):
                self.catches += ([(set().union(*map(_error_types, item.context_expr.args)), None)],)
            if item.optional_vars is not None:
                self._assign(item.optional_vars)
        self._visit_all(node.body)
        self.catches = around

    visit_AsyncWith = visit_With

    def visit_Try(self, node):
        around, before = self.catches, dict(self.scope.names)
        self.catches += ([(_error_types(handler.type), _outcome(handler)) for handler in node.handlers],)
        self._visit_all(node.body)
        self.catches = around
        self._visit_all(node.orelse)
        # A module that is there gives its names in the body. A handler only adds the names that the body does not have.
        body = [*node.body, *node.orelse]
        done, bound = {} if _leaves(body) else self.scope.names, _bound_names(body)
        for handler in node.handlers:
            self.scope.names = {**before, **({handler.name: _NOTHING} if handler.name else {})}
            self._visit_all(handler.body)
            if not _leaves(handler.body):
                kept = {name: values for name, values in done.items() if name in bound}
                done = {**_merged([done, self.scope.names]), **kept}
        self.scope.names = done or before  # `finally` also runs when each way leaves
        self._visit_all(node.finalbody)

    visit_TryStar = visit_Try

    def visit_Match(self, node):
        self.visit(node.subject)
        before = dict(self.scope.names)
        ends = [before]
        for case in node.cases:
            self.scope.names = dict(before)
            for name in _bound_names([case.pattern]):
                self._set(name, _NOTHING)
            if case.guard is not None:
                self.visit(case.guard)
            self._visit_all(case.body)
            if not _leaves(case.body):
                ends.append(self.scope.names)
        self.scope.names = _merged(ends)

    def _function(self, node):
        self._visit_all([*getattr(node, "decorator_list", ()), *node.args.defaults, *filter(None, node.args.kw_defaults)])
        outer = self.scope
        while outer.is_class:
            outer = outer.outer
        self.functions.append((self.file, node, outer))
        return frozenset({Function(node)})

    def visit_FunctionDef(self, node):
        self._set(node.name, self._function(node))

    visit_AsyncFunctionDef = visit_FunctionDef
    visit_Lambda = _function

    def visit_ClassDef(self, node):
        self._visit_all([*node.decorator_list, *node.keywords])
        self._add(self.bases, node, _NOTHING.union(*map(self.visit, node.bases)))
        around, self.scope = self.scope, _Scope(_bound_names(node.body), self.scope, is_class=True)
        self._visit_all(node.body)
        members, self.scope = self.scope.names, around
        for name, values in members.items():
            for value in values:
                if isinstance(value, Function):
                    value = Function(value.node, "staticmethod" not in _decorators(value.node))
                self._add(self.members, (node, name), frozenset({value}))
        for method in [method for one in self._ancestors(node) for method in one.body if isinstance(method, _FUNCTIONS)]:
            if "staticmethod" not in _decorators(method):
                self._give(Function(method), [{Class(node) if "classmethod" in _decorators(method) else Object(node)}], {})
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

    def _comprehension(self, node):
        around = self.scope
        self.scope = _Scope(_bound_names(one.target for one in node.generators), around)
        for one in node.generators:
            self._assign_each(one.target, one.iter)
            self._visit_all(one.ifs)
        self._visit_all([node.key, node.value] if isinstance(node, ast.DictComp) else [node.elt])
        self.scope = around
        return _NOTHING

    visit_ListComp = visit_SetComp = visit_DictComp = visit_GeneratorExp = _comprehension

    def visit_Call(self, node):
        called = self.visit(node.func)
        values = [self.visit(value) for value in node.args]
        # After `*values`, nobody knows which value goes where.
        values = values[:next((at for at, value in enumerate(node.args) if isinstance(value, ast.Starred)), None)]
        named = {keyword.arg: self.visit(keyword.value) for keyword in node.keywords}
        result = set()
        for value in called:
            match value:
                case Function():
                    self._give(value, values, named)
                    result |= self.returned.get(value.node, _NOTHING)
                case Class():
                    for start in self._attribute(node, {Object(value.node)}, "__init__"):
                        if isinstance(start, Function):
                            self._give(start, values, named)
                    result.add(Object(value.node))
                case Member("builtins", "super") if isinstance(self.node, _FUNCTIONS):
                    for name in _parameters(self.node.args)[:1]:
                        result |= {type(owner)(one) for owner in self.given[self.node].get(name, ())
                                   if isinstance(owner, (Object, Class)) for one in self._ancestors(owner.node)[1:]}
                case Member("functools", "partial") if values:
                    for function in values[0]:
                        if isinstance(function, Function):
                            self._give(function, values[1:], named)
                    result |= values[0]
                case Member("builtins", "getattr" | "hasattr") if len(values) > 1:
                    match node.args[1]:
                        case ast.Constant(value=str(name)):
                            result |= self._attribute(node, values[0], name, "")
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
