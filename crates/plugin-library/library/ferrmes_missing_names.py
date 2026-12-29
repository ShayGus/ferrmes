# Import classification follows Hermes Agent v1.0.8, hermes_cli/plugin_validate_private_imports.py.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""Read plugin source without importing it, or asking Python to resolve its imports."""

import ast
import sys
from functools import cache
from pathlib import Path
from typing import NamedTuple

from ferrmes_library import MissingName, name_list, names_of
from hermes_agent.compat.finder import _child_names, current_name

_SKIP_DIRS = {"tests", "test", "node_modules", "__pycache__", "venv", "site-packages"}
_IMPORT_HANDLERS = {"ImportError", "Exception", "BaseException"}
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


@cache
def _inventory():
    inventory = name_list()
    modules, moves = inventory["modules"], inventory["moved"]
    roots = {name.partition(".")[0] for name in (*modules, *moves)} - sys.stdlib_module_names
    return modules, moves, _child_names(moves), roots


def _current(module):
    modules, moves, children, _ = _inventory()
    return current_name(module, moves) or (module if module in modules else children.get(module, module))


def _local_modules(root, files):
    names = set()
    prefixes = [(root.name,)]
    for depth in (2, 3):
        parts = root.parts[-depth:]
        if len(parts) == depth and parts[0] == "plugins":
            # A bundled plugin's absolute spelling can also exist in the Hermes inventory.
            prefixes.append(parts)
    for file in files:
        parts = file.with_suffix("").parts
        if parts[-1] == "__init__":
            parts = parts[:-1]
        names.update(".".join(parts[start:end]) for start in range(len(parts)) for end in range(start + 1, len(parts) + 1))
        names.update(".".join(prefix + parts[:end]) for prefix in prefixes for end in range(len(parts) + 1))
    return names


def _own_fallback(module, local, modules):
    # A local package can fall back to its install path, e.g. plugins.memory.openltm._db. A real core path wins.
    parts = module.split(".")
    return _current(module) not in modules and any(".".join(parts[i:]) in local for i in range(1, len(parts)))


def _function_scope(statements):
    pending = list(statements)
    while pending:
        node = pending.pop()
        yield node
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef, ast.Lambda)):
            # The nested body cannot bind this scope's parameter unless it declares it nonlocal.
            pending.extend(child for child in ast.walk(node) if isinstance(child, ast.Nonlocal))
            if isinstance(node, ast.ClassDef):
                pending.extend([*node.decorator_list, *node.bases, *node.keywords])
            else:
                pending.extend(default for default in [*node.args.defaults, *node.args.kw_defaults] if default is not None)
                pending.extend(getattr(node, "decorator_list", ()))
        else:
            pending.extend(ast.iter_child_nodes(node))


def _bindings(nodes):
    """Other ways of binding a name make its meaning unsafe to infer from one import or parameter."""
    for node in nodes:
        if isinstance(node, ast.Name) and not isinstance(node.ctx, ast.Load):
            yield node.id
        elif isinstance(node, ast.arg):
            yield node.arg
        elif isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef, ast.ExceptHandler,
                               ast.MatchAs, ast.MatchStar)):
            yield node.name
        elif isinstance(node, ast.MatchMapping):
            yield node.rest
        elif isinstance(node, (ast.Global, ast.Nonlocal)):
            yield from node.names


def _imports(node):
    if isinstance(node, ast.Import):
        for alias in node.names:
            root = alias.name.partition(".")[0]
            yield (root, (root, "")) if alias.asname is None else (alias.asname, (alias.name, ""))
    elif isinstance(node, ast.ImportFrom):
        for alias in node.names:
            yield alias.asname or alias.name, (node.module if not node.level else None, alias.name)


def _import_bindings(nodes):
    imports = {}
    for node in nodes:
        for local, target in _imports(node):
            imports.setdefault(local, set()).add(target)
    return imports


def _scope_imports(statements):
    pending = list(statements)
    imports = []
    while pending:
        node = pending.pop()
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            imports.append(node)
        elif not isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            pending.extend(child for child in ast.iter_child_nodes(node) if isinstance(child, (ast.stmt, ast.ExceptHandler, ast.match_case)))
    return _import_bindings(imports)


def _files(source):
    if source.suffix == ".py" and source.is_file():
        return source.parent, [Path(source.name)]
    found = []
    for folder, dirs, files in source.walk():
        dirs[:] = [name for name in dirs if not name.startswith(".") and name not in _SKIP_DIRS]
        for name in files:
            if name.endswith(".py") and not name.startswith("test_") and not name.endswith("_test.py") and name != "conftest.py":
                path = folder / name
                if path.is_file():
                    found.append(path.relative_to(source))
    return source, sorted(found)


def _error_types(handler):
    if handler is None:
        return _IMPORT_HANDLERS
    if isinstance(handler, ast.Tuple):
        return set().union(*map(_error_types, handler.elts))
    if isinstance(handler, ast.Name):
        return {handler.id}
    if isinstance(handler, ast.Attribute) and isinstance(handler.value, ast.Name) and handler.value.id == "builtins":
        return {handler.attr}
    return set()


class _Scan(ast.NodeVisitor):
    def __init__(self, tree, file, local, can_register):
        self.file = file
        self.local = local
        self.can_register = can_register
        self.found = set()
        nodes = list(ast.walk(tree))
        self.rebound = set(_bindings(nodes))
        self.imports = _import_bindings(nodes)
        self.visible = _scope_imports(tree.body)
        self.catches = set()
        self.context = None
        self.context_writes = set()

    def _warn(self, node, name, reason, error="ImportError"):
        caught = (self.catches & _IMPORT_HANDLERS) or error in self.catches
        effect = ("A try block can catch this failure; the plugin can load with reduced features." if caught else
                  "If this runs while loading and the error escapes, the plugin will not load.")
        self.found.add(Finding(self.file, node.lineno, name, f"{reason} {effect}"))

    def _missing(self, node, name):
        self._warn(node, name, str(MissingName(name)))

    def _check(self, node, module, name=""):
        modules, _, _, roots = _inventory()
        if not module or module.partition(".")[0] not in roots or module in self.local:
            return
        target = f"{module}.{name}" if name else module
        if (_own_fallback(module, self.local, modules) or target in self.local or
                name and _own_fallback(target, self.local, modules)):
            return
        current = _current(module)
        if current not in modules:
            self._warn(node, module, f"Hermes v1.0.8 does not have the module {module} either.", "ModuleNotFoundError")
            return
        # Even a module with no copied code can be imported. Its missing names only fail when Python asks for them.
        if not name or name in _PYTHON_NAMES:
            return
        missing = names_of(current, "missing")
        if name in missing or name == "*" and ("__all__" in missing or any(not n.startswith("_") for n in missing)):
            self._missing(node, f"{current}.{name}")
        elif name != "*" and not any(name in names_of(current, kind) for kind in ("copied", "own", "submodules")):
            if _current(target) not in modules and _current(f"{current}.{name}") not in modules:
                self._warn(node, target, f"Hermes v1.0.8 does not have the name {target} either.")

    def visit_Import(self, node):
        for alias in node.names:
            self._check(alias, alias.name)

    def visit_ImportFrom(self, node):
        if not node.level:
            for alias in node.names:
                self._check(alias, node.module, alias.name)

    def _binding_is(self, node, package, name):
        if isinstance(node, ast.Attribute) and node.attr == name:
            node, name = node.value, ""
        if isinstance(node, ast.Name) and node.id not in self.rebound:
            target = {(package, name)}
            return self.imports.get(node.id) == target and self.visible.get(node.id) == target
        return False

    def visit_Call(self, node):
        func = node.func
        builtin = (isinstance(func, ast.Name) and func.id == "__import__" and
                   func.id not in self.rebound and func.id not in self.imports)
        if builtin or self._binding_is(func, "builtins", "__import__") or self._binding_is(func, "importlib", "import_module"):
            argument = node.args[0] if node.args else next((kw.value for kw in node.keywords if kw.arg == "name"), None)
            low_level = builtin or self._binding_is(func, "builtins", "__import__")
            level = (node.args[4] if len(node.args) >= 5 else
                     next((kw.value for kw in node.keywords if kw.arg == "level"), None)) if low_level else None
            if isinstance(argument, ast.Constant) and isinstance(argument.value, str):
                if level is None or isinstance(level, ast.Constant) and level.value == 0:
                    self._check(node, argument.value)
            elif argument is not None:
                self.found.add(Finding(self.file, node.lineno, None, "Module name is computed; ferrmes cannot check it."))
        self.generic_visit(node)

    def visit_Attribute(self, node):
        if (self.context is not None and isinstance(node.ctx, ast.Load) and isinstance(node.value, ast.Name) and
                node.value.id == self.context and node.attr in MISSING_CONTEXT and node.attr not in self.context_writes):
            self._missing(node, f"{_CONTEXT}.{node.attr}")
        self.generic_visit(node)

    def _type_checking(self, node):
        if self._binding_is(node, "typing", "TYPE_CHECKING") or self._binding_is(node, "typing_extensions", "TYPE_CHECKING"):
            return False
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.Not):
            value = self._type_checking(node.operand)
            return None if value is None else not value
        if isinstance(node, ast.BoolOp):
            values = [self._type_checking(v) for v in node.values]
            if isinstance(node.op, ast.And) and False in values:
                return False
            if isinstance(node.op, ast.Or) and True in values:
                return True
        return None

    def visit_If(self, node):
        self.visit(node.test)
        runtime = self._type_checking(node.test)
        if runtime is not False:
            self._visit_all(node.body)
        if runtime is not True:
            self._visit_all(node.orelse)

    def visit_Try(self, node):
        saved = self.catches
        self.catches = saved | set().union(*(_error_types(handler.type) for handler in node.handlers))
        self._visit_all(node.body)
        self.catches = saved
        self._visit_all([*node.handlers, *node.orelse, *node.finalbody])

    visit_TryStar = visit_Try

    def _visit_all(self, nodes):
        for node in nodes:
            self.visit(node)

    def _function(self, node, context=None):
        for field, child in ast.iter_fields(node):
            if field != "body":
                self._visit_all(child if isinstance(child, list) else [child] if isinstance(child, ast.AST) else [])
        visible, catches, previous_context = self.visible, self.catches, self.context
        self.visible = visible | _scope_imports(node.body)
        self.catches = set()
        self.context = context
        self._visit_all(node.body)
        self.visible, self.catches, self.context = visible, catches, previous_context

    visit_FunctionDef = visit_AsyncFunctionDef = _function

    def visit_ClassDef(self, node):
        saved, self.context = self.context, None
        self.generic_visit(node)
        self.context = saved

    def _ambiguous_context(self, node):
        saved, self.context = self.context, None
        self.generic_visit(node)
        self.context = saved

    visit_Lambda = visit_ListComp = visit_SetComp = visit_DictComp = visit_GeneratorExp = _ambiguous_context

    def visit_Module(self, node):
        scope = list(_function_scope(node.body)) if self.can_register else []
        has_register = (list(_bindings(scope)).count("register") == 1 and "register" not in _import_bindings(scope))
        for stmt in node.body:
            if has_register and isinstance(stmt, ast.FunctionDef) and stmt.name == "register" and not stmt.decorator_list:
                positional = stmt.args.posonlyargs + stmt.args.args
                if positional:
                    name = positional[0].arg
                    body = list(_function_scope(stmt.body))
                    if name not in _bindings(body) and name not in _import_bindings(body):
                        self.context_writes = {child.attr for child in body if isinstance(child, ast.Attribute) and
                                               not isinstance(child.ctx, ast.Load) and isinstance(child.value, ast.Name) and
                                               child.value.id == name}
                        self._function(stmt, name)
                        continue
            self.visit(stmt)


def check_missing_names(source: Path) -> list[Finding]:
    """`source` is the folder of a plugin or one source file."""
    root, files = _files(source)
    local = _local_modules(root, files)
    findings = []
    for file in files:
        try:
            # Parse bytes so Python honors the same encoding declaration as on import.
            tree = ast.parse((root / file).read_bytes(), filename=file.as_posix())
        except (OSError, SyntaxError, ValueError, RecursionError):
            continue
        scan = _Scan(tree, file, local, source.suffix == ".py" or file.parts == ("__init__.py",))
        try:
            scan.visit(tree)
        except RecursionError:
            # A diagnostic must not refuse source that the normal loader can handle.
            pass
        findings.extend(sorted(scan.found, key=lambda f: (f.line, f.name or "")))
    return findings


def missing_names(source: Path) -> list[str]:
    """One line for each message, with all places in the code that it is about."""
    places = {}
    for finding in check_missing_names(source):
        places.setdefault(finding.message, []).append(finding.place)
    return [f"{', '.join(where)}: {message}" for message, where in places.items()]
