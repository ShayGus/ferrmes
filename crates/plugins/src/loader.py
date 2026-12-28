# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""The parts of the loader that work with Python objects. `python.rs` calls them.

`ferrmes_library` has to be imported before.
"""

import contextvars
import graphlib
import hashlib
import importlib.util
import logging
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
from hermes_constants import hermes_home_key

logger = logging.getLogger("hermes_cli.plugins")

STREAM_HOLDING_HOOK = "transform_llm_output"
PARENT = "hermes_plugins"
# The home that has the short name of a module. Another home with a plugin of the same name gets a longer one.
_BARE_MODULE_SCOPE: dict[str, str] = {}
_MODULE_NAMESPACE_LOCK = threading.Lock()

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


def read_manifest(home: Path, file: Path, folder: Path, category: str) -> PluginManifest | None:
    return with_home(str(home), parse_manifest_file, file, folder, "user", category)


class Registry:
    """What the plugins of one home registered."""

    def __init__(self, home: Path):
        self.home = str(home)
        self.scope_key = hermes_home_key(home)
        self.hooks: dict[str, list[Callable]] = {}
        self.names: dict[str, str] = {}  # the key and the name of each plugin that loaded

    def hook_counts(self) -> dict[str, int]:
        return {name: len(callbacks) for name, callbacks in self.hooks.items()}


class PluginContext:
    """The `ctx` of `register(ctx)`. Hermes: hermes_cli/plugins_context.py and plugins_dispatch.py."""

    def __init__(self, manifest: PluginManifest, registry: Registry):
        self.manifest = manifest
        self._registry = registry
        self._registrations: list[PluginRegistration] = []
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
        if self._load_abandoned:
            logger.warning("Plugin '%s' called %s() after its load timed out; ignored", self.manifest.name,
                           "register_hook")
            return None
        if hook_name not in VALID_HOOKS:
            logger.warning("Plugin '%s' registered unknown %s '%s' (valid: %s)", self.manifest.name, "hook",
                           hook_name, ", ".join(sorted(VALID_HOOKS)))
        self._registry.hooks.setdefault(hook_name, []).append(callback)
        registration = PluginRegistration(
            kind="hook", key=hook_name, release=lambda: self._remove(hook_name, callback), plugin_key=self.plugin_id)
        registration._on_dispose = self._registrations.remove
        self._registrations.append(registration)
        if hold_stream and hook_name != STREAM_HOLDING_HOOK:
            logger.warning("Plugin '%s' set hold_stream on '%s'; only %s rewrites the reply, ignored",
                           self.manifest.name, hook_name, STREAM_HOLDING_HOOK)
        else:
            registration.hold_stream = hold_stream
        return registration

    def _remove(self, hook_name: str, callback: Callable) -> None:
        callbacks = self._registry.hooks.get(hook_name, [])
        # The last one, by identity: a callback can have an equality of its own.
        index = next((i for i in range(len(callbacks) - 1, -1, -1) if callbacks[i] is callback), None)
        if index is not None:
            del callbacks[index]
        if not callbacks:
            self._registry.hooks.pop(hook_name, None)

    def loaded(self) -> list[str]:
        """The plugin is on. Gives the names of its hooks."""
        self._registry.names[self.plugin_id] = self.manifest.name
        return [registration.key for registration in self._registrations]

    def abandon(self) -> None:
        """The plugin took too long. Its thread can still run, and what it registers from now on has no effect."""
        self._load_abandoned = True

    def dispose(self) -> None:
        for registration in reversed(list(self._registrations)):
            registration.dispose()


def import_and_register(context: PluginContext) -> bool:
    """Runs the code of the plugin. False: it has no `register`."""
    return with_home(context._registry.home, _import_and_register, context)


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
