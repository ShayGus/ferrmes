# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""The parts of the loader that work with Python objects. `python.rs` calls them.

`ferrmes_library` has to be imported before.
"""

import collections
import contextvars
import graphlib
import hashlib
import importlib.util
import logging
import os
import sys
import threading
import types
from collections.abc import Callable, Mapping
from pathlib import Path

from ferrmes_library import HOME, MissingName
from hermes_cli import __version__
from hermes_cli.plugins import VALID_HOOKS
from hermes_cli.plugins_ledger import PluginRegistration
from hermes_cli.plugins_manifest import PluginManifest, parse_manifest_file, version_satisfies
from hermes_constants import PROFILE_ID_RE, hermes_home_key, named_profile_is_deleted

logger = logging.getLogger("hermes_cli.plugins")

STREAM_HOLDING_HOOK = "transform_llm_output"
PARENT = "hermes_plugins"
# The home that has the short name of a module. Another home with a plugin of the same name gets a longer one.
_BARE_MODULE_SCOPE: dict[str, str] = {}
_MODULE_NAMESPACE_LOCK = threading.Lock()
# The homes that were there once. One that is gone now was removed, and is not a home that waits for its first start.
_SEEN_HOMES: set[str] = set()
# The name of the profile for each home. The first one stays until it leads to another folder.
_NAMED_HOMES: dict[str, Path] = {}

# What a plugin can use in Hermes and not here. Its error says so. An AttributeError would look like a fault of the plugin.
MISSING = frozenset("""
    active_clients apost_card apost_message ask_choice call_mcp cron_agent_scheduling_allowed cron_delivery_platforms
    current_cron_execution delegation_backends dispatch_tool emit emit_to_session fork_origin fork_session get_config
    has_capability in_delegated_child inject_message inventory llm media on_unload platform_actions post_card
    post_message profile_name redact_text register_approval_transport register_automation_blueprint
    register_auxiliary_task register_browser_page_backend register_browser_provider register_cli_command
    register_command register_context_engine register_context_reference register_dashboard_auth_provider
    register_delegation_provider register_idle_task register_image_gen_provider register_locale register_locale_dir
    register_login_backend register_memory_provider register_middleware register_platform register_platform_handler
    register_redaction_patterns register_rpc register_secret_source register_session_env register_skill
    register_slack_action_handler register_subagent_observer register_system_prompt_section register_telegram_handler
    register_terminal_environment_provider register_tool register_transcription_provider register_tts_provider
    register_video_gen_provider register_web_search_provider request_client session_cwd session_source session_surface
    session_viewers set_config side_question spawn_task state subagent_lifecycle subscribe turn_client turn_origin
    webhook_delivery_platforms
""".split())


class LogHandler(logging.Handler):
    def __init__(self, write: Callable[[int, str], None]):
        super().__init__()
        self.write = write

    def emit(self, record: logging.LogRecord) -> None:
        self.write(record.levelno, record.getMessage())


def send_log_to(write: Callable[[int, str], None]) -> None:
    logger.addHandler(LogHandler(write))
    logger.setLevel(logging.INFO)


def short_number(number: float) -> str:
    return f"{number:g}"


def with_home(home: str, function: Callable, *arguments: object) -> object:
    """Calls the function for the profile with this home. The caller keeps its own."""
    context = contextvars.copy_context()
    context.run(HOME.set, home)
    return context.run(function, *arguments)


def read_manifest(home: str, file: Path, folder: Path, category: str) -> PluginManifest | None:
    return with_home(home, parse_manifest_file, file, folder, "user", category)


class PluginHomeMoved(RuntimeError):
    """The name of the profile leads to another folder than the one that this process knows it by."""


class Registry:
    """What the plugins of one home registered."""

    def __init__(self, home: Path):
        home = home.absolute()
        self.scope_key = hermes_home_key(home)
        _NAMED_HOMES.setdefault(self.scope_key, home)
        self.hooks: list[tuple[str, Callable]] = []
        self.names: dict[str, str] = {}  # the key and the name of each plugin that is on
        # The thread of a plugin that took too long can change the hooks while another plugin loads. The loader waits for
        # this lock at the end of the time, so no code of a plugin may run under it, also no hash of a name.
        self.lock = threading.RLock()
        if os.path.isdir(self.scope_key):
            _SEEN_HOMES.add(self.scope_key)

    def owner_home(self) -> str:
        """The name of the profile that leads to its folder now. Hermes: PluginManager in hermes_cli/plugins.py."""
        named = _NAMED_HOMES[self.scope_key]
        names = [named, *_profile_names_beside(named)]
        home = next((name for name in names if self._leads_here(name)), None)
        if home is None:
            raise PluginHomeMoved(f"no profile name leads to {self.scope_key} any more ({named} was "
                                  "repointed, renamed or removed): restart Hermes to run this profile's plugins")
        _NAMED_HOMES[self.scope_key] = home
        return str(home)

    def _leads_here(self, path: Path) -> bool:
        # The process remembers one folder for each name. A name that led to another folder before still means that one.
        if os.path.normcase(os.path.realpath(path)) != self.scope_key or hermes_home_key(path) != self.scope_key:
            return False
        return os.path.isdir(path) or self.scope_key not in _SEEN_HOMES

    def turned_on(self, manifest: PluginManifest) -> None:
        self.names[manifest.key or manifest.name] = manifest.name

    @staticmethod
    def sorted_by_key(manifests: list[PluginManifest]) -> list[int]:
        """Raises TypeError for a number beside a text, as `list_plugins` of Hermes does."""
        keys = [manifest.key or manifest.name for manifest in manifests]
        return sorted(range(len(keys)), key=keys.__getitem__)

    def hook_counts(self) -> dict[str, int]:
        with self.lock:
            names = [name for name, _ in self.hooks]
        return dict(collections.Counter(names))


def _hook_text(name: object) -> str:
    """The name without code of the plugin. A plugin can give a class of its own, or a value that is no text."""
    text = str.__str__(name) if issubclass(type(name), str) else str(name)
    return text.encode("utf-8", "replace").decode("utf-8")  # Rust has no half of a surrogate pair.


def winners(manifests: list[PluginManifest]) -> list[int]:
    """The last manifest for each key, in the order of Hermes. YAML can give a key that is no text."""
    return list({manifest.key or manifest.name: index for index, manifest in enumerate(manifests)}.values())


def _profile_names_beside(named: Path) -> list[Path]:
    """Hermes: hermes_cli/plugins.py."""
    if named.parent.name != "profiles":
        return []
    try:
        entries = sorted(named.parent.iterdir())
    except OSError:
        return []
    return [p for p in entries if p.name != named.name and p.name.lower() != "default"
            and PROFILE_ID_RE.match(p.name.lower()) and not named_profile_is_deleted(p)]


class PluginContext:
    """The `ctx` of `register(ctx)`. Hermes: hermes_cli/plugins_context.py and plugins_dispatch.py."""

    def __init__(self, manifest: PluginManifest, registry: Registry):
        self.manifest = manifest
        self._registry = registry
        self._registrations: list[tuple[str, PluginRegistration]] = []
        self._load_abandoned = False

    def __getattr__(self, name: str) -> object:
        if name in MISSING:
            raise MissingName(f"hermes_cli.plugins_context.PluginContext.{name}")
        raise AttributeError(f"{type(self).__name__!r} object has no attribute {name!r}", name=name, obj=self)

    @property
    def plugin_id(self) -> str:
        return self.manifest.key or self.manifest.name

    def has_plugin(self, plugin_id: str) -> bool:
        # A copy: another plugin can load in another thread.
        return any(plugin_id in names for names in list(self._registry.names.items()))

    def register_hook(
        self, hook_name: str, callback: Callable, *, hold_stream: bool = False,
    ) -> PluginRegistration | None:
        if self._is_abandoned("register_hook"):
            return None
        if hook_name not in VALID_HOOKS:
            logger.warning("Plugin '%s' registered unknown %s '%s' (valid: %s)", self.manifest.name, "hook",
                           hook_name, ", ".join(sorted(VALID_HOOKS)))
        text = _hook_text(hook_name)
        registration = PluginRegistration(
            kind="hook", key=hook_name, release=lambda: self._remove(text, callback), plugin_key=self.plugin_id)
        registration._on_dispose = self._forget
        with self._registry.lock:
            # Again: the time can end after the first look, and then `dispose` would not see this hook.
            is_in_time = not self._load_abandoned
            if is_in_time:
                self._registry.hooks.append((text, callback))
                self._registrations.append((text, registration))
        if not is_in_time:
            self._is_abandoned("register_hook")
            return None
        if hold_stream and hook_name != STREAM_HOLDING_HOOK:
            logger.warning("Plugin '%s' set hold_stream on '%s'; only %s rewrites the reply, ignored",
                           self.manifest.name, hook_name, STREAM_HOLDING_HOOK)
        else:
            registration.hold_stream = hold_stream
        return registration

    def _is_abandoned(self, function: str) -> bool:
        if self._load_abandoned:
            logger.warning("Plugin '%s' called %s() after its load timed out; ignored", self.manifest.name, function)
        return self._load_abandoned

    def _remove(self, text: str, callback: Callable) -> None:
        removed = None  # It lives until the lock is free again: a callback can have code for its end.
        with self._registry.lock:
            hooks = self._registry.hooks
            # The last one, by identity: a callback can have an equality of its own.
            for index in range(len(hooks) - 1, -1, -1):
                if hooks[index][0] == text and hooks[index][1] is callback:
                    removed = hooks.pop(index)
                    break
        del removed

    def _forget(self, registration: PluginRegistration) -> None:
        with self._registry.lock:
            self._registrations[:] = [one for one in self._registrations if one[1] is not registration]

    def loaded(self) -> list[str]:
        """The plugin is on. Gives the names of its hooks."""
        self._registry.turned_on(self.manifest)
        return [name for name, _ in self._registrations]

    def abandon(self) -> None:
        """The plugin took too long. Its thread can still run, and what it registers from now on has no effect."""
        with self._registry.lock:
            self._load_abandoned = True

    def dispose(self) -> None:
        for _, registration in reversed(list(self._registrations)):
            registration.dispose()


def import_and_register(home: str, context: PluginContext) -> bool:
    """Runs the code of the plugin. False: it has no `register`."""
    return with_home(home, _import_and_register, context)


def _import_and_register(context: PluginContext) -> bool:
    if context.manifest.provides_locales:
        context.register_locale_dir  # Hermes calls it for the plugin, and it is missing here.
    register = getattr(_load_directory_module(context.manifest, context._registry.scope_key), "register", None)
    if register is None:
        return False
    register(context)
    return True


def _load_directory_module(manifest: PluginManifest, scope_key: str) -> types.ModuleType:
    """Hermes: hermes_cli/plugins_loader.py."""
    plugin_dir = Path(manifest.path)
    init_file = plugin_dir / "__init__.py"
    if not init_file.exists():
        raise FileNotFoundError(f"No __init__.py in {plugin_dir}")
    if PARENT not in sys.modules:
        parent = types.ModuleType(PARENT)
        parent.__path__ = []
        parent.__package__ = PARENT
        sys.modules[PARENT] = parent
    module_name = _directory_module_name(manifest, scope_key)
    # An older load of the plugin left its modules here, and the relative imports of the plugin would find them.
    _evict_modules(module_name)
    spec = importlib.util.spec_from_file_location(module_name, init_file, submodule_search_locations=[str(plugin_dir)])
    if spec is None or spec.loader is None:
        raise ImportError(f"Cannot create module spec for {init_file}")
    module = importlib.util.module_from_spec(spec)
    module.__package__ = module_name
    module.__path__ = [str(plugin_dir)]
    sys.modules[module_name] = module
    try:
        spec.loader.exec_module(module)
    except BaseException:
        _evict_modules(module_name)
        raise
    return module


def _directory_module_name(manifest: PluginManifest, scope_key: str) -> str:
    """Hermes: hermes_cli/plugins_loader.py."""
    slug = (manifest.key or manifest.name).replace("/", "__").replace("-", "_")
    bare_name = f"{PARENT}.{slug}"
    with _MODULE_NAMESPACE_LOCK:
        if _BARE_MODULE_SCOPE.setdefault(bare_name, scope_key) == scope_key:
            return bare_name
        digest = hashlib.sha256(scope_key.encode("utf-8")).hexdigest()[:12]
        return f"{bare_name}__home_{digest}"


def _evict_modules(module_name: str) -> None:
    """Hermes: hermes_cli/plugins_loader.py."""
    prefix = f"{module_name}."
    # A copy, because another thread can import a module now. For the same reason, a name can be gone.
    for name in list(sys.modules):
        if name == module_name or name.startswith(prefix):
            sys.modules.pop(name, None)


def load_error_text(error: BaseException) -> str:
    """Hermes: hermes_cli/plugins_loader.py."""
    if isinstance(error, SystemExit):
        return f"SystemExit({error.code!r}) raised during import/register()"
    return str(error) or type(error).__name__


def requires_hermes_error(manifest: PluginManifest) -> str | None:
    """Hermes: hermes_cli/plugins_manifest.py."""
    spec = manifest.requires_hermes
    if not spec or version_satisfies(spec, __version__):
        return None
    return f"requires hermes {spec}, running {__version__}"


def resolve_plugin_load_order(manifests: Mapping[str, PluginManifest]) -> list[str]:
    """Return plugin keys in dependency order: B before A when A requires B; alphabetical ties. A cycle warns
    and falls back to alphabetical order for all; a missing dependency warns once but never removes the
    dependent plugin (loads never hard-fail on advisory deps).

    Hermes: hermes_cli/plugins_manifest.py.
    """
    keys = sorted(manifests.keys())
    by_name: dict[str, str] = {}
    for k in keys:
        if manifests[k].name:
            by_name.setdefault(manifests[k].name, k)
    edges: dict[str, set[str]] = {k: set() for k in keys}
    for k in keys:
        for dep in manifests[k].requires_plugins:
            dep_id = dep.get("id") if isinstance(dep, Mapping) else None
            if not dep_id:
                continue
            resolved = dep_id if dep_id in manifests else by_name.get(dep_id)
            if resolved is None:
                logger.warning(
                    "Plugin %s requires plugin '%s' which is not enabled/"
                    "installed; loading anyway (probe availability at runtime "
                    "via ctx.has_plugin). Run `hermes plugins enable %s` if it is installed.",
                    k, dep_id, dep_id,
                )
            elif resolved == k:
                logger.warning("Plugin %s declares a dependency on itself; ignoring", k)
            else:
                edges[k].add(resolved)
    sorter = graphlib.TopologicalSorter(edges)
    try:
        sorter.prepare()
    except graphlib.CycleError as exc:
        cycle = exc.args[1] if len(exc.args) > 1 else []
        logger.warning(
            "Plugin dependency cycle detected (%s); falling back to "
            "alphabetical load order for all plugins", " -> ".join(str(c) for c in cycle),
        )
        return keys
    ordered: list[str] = []
    while sorter.is_active():
        ready = sorted(sorter.get_ready())
        ordered.extend(ready)
        sorter.done(*ready)
    return ordered
