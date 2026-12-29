# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""The parts of the loader that work with Python objects. `python.rs` and `manifest.rs` call them. What a home has loaded
is in `manager.py`.

`ferrmes_library` has to be imported before.
"""

import contextvars
import copy
import graphlib
import hashlib
import importlib
import importlib.metadata
import importlib.util
import json
import logging
import os
import shutil
import stat
import sys
import threading
import types
from collections.abc import Callable, Mapping
from contextlib import suppress
from pathlib import Path

import ferrmes_plugin_catalog as catalog
import ferrmes_plugin_manifests as manifests
from ferrmes_library import MissingName
from ferrmes_plugin_activation import activation_summaries, dependency_blocked_summaries
from ferrmes_plugin_manager import (
    LOADS, Key, LoadedPlugin, PluginManager, Table, discover_at_start, get_plugin_manager, home_scope, shown, with_home)
from ferrmes_plugin_missing_names import check_missing_names
from ferrmes_plugin_manifests import (  # noqa: F401 - Rust calls the first four
    check, entry_points, fit_error, winners, ENTRY_POINTS_GROUP, manifest_key)
from hermes_cli import plugin_capabilities as capabilities
from hermes_cli.agent_plugins import load_agent_plugin
from hermes_cli.config import _LAST_EXPANDED_CONFIG_BY_PATH, get_config_path
from hermes_cli.config_backups import backup_config  # noqa: F401 - Rust calls it
from hermes_cli.middleware import VALID_MIDDLEWARE
from hermes_cli.plugin_events import PluginInventory, RegisteredPlugin
from hermes_cli.plugin_isolation import HOST_PROCESS_ENV
from hermes_cli.plugins import _PLUGINS_DEBUG, VALID_HOOKS
from hermes_cli.plugins_dispatch import STREAM_HOLDING_HOOK
from hermes_cli.plugins_ledger import PluginRegistration
from hermes_cli.plugins_manifest import PluginManifest, parse_manifest_file
from hermes_cli.plugins_state import (
    _nested_plugin_value, _plugin_relative_segments, _plugin_settings_entry, save_plugin_setting)
from hermes_cli.profiles import get_active_profile_name
from hermes_constants import get_hermes_home, hermes_home_key

logger = logging.getLogger("hermes_cli.plugins")

PARENT = "hermes_plugins"
# The home that has the short name of a module. Another home with a plugin of the same name gets a longer one.
_BARE_MODULE_SCOPE: dict[str, str] = {}
_MODULE_NAMESPACE_LOCK = threading.Lock()
# What a plugin can use in Hermes and not here. Its error says so. An AttributeError would look like a fault of the plugin.
MISSING = frozenset("""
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


# These libraries write too much, so Hermes takes only their warnings: `_NOISY_LOGGERS` in hermes_logging.py.
NOISY_LOGGERS = """
    openai openai._base_client httpx httpx2 httpcore asyncio hpack hpack.hpack grpc modal urllib3 urllib3.connectionpool
    websockets charset_normalizer markdown_it
""".split()
# The number and the name of the level, the name of the logger, the text, and the lines below it.
Write = Callable[[int, str, str, str, str], None]


class LogHandler(logging.Handler):
    def __init__(self, write: Write):
        super().__init__()
        self.write = write

    def emit(self, record: logging.LogRecord) -> None:
        try:
            self.write(record.levelno, record.levelname, record.name.removeprefix("hermes_agent."),
                       record.getMessage(), details(record))
        except Exception:  # A value can fail or have no UTF-8 form. Hermes prints that error, and its log has no such line.
            self.handleError(record)


def details(record: logging.LogRecord) -> str:
    """The error and the place in the code that belong to a line of the log, as `logging.Formatter` writes them."""
    lines = logging.Formatter()
    error = record.exc_text or (lines.formatException(record.exc_info) if record.exc_info else "")
    place = lines.formatStack(record.stack_info) if record.stack_info else ""
    return "\n".join(filter(None, (error, place)))


def connect(command: list[str], level: int, write: Write) -> None:
    """Gives this Python what a program of Hermes has at its start: the command line and the log."""
    sys.argv = command
    root = logging.getLogger()
    root.addHandler(LogHandler(write))
    root.setLevel(level)
    for name in NOISY_LOGGERS:
        logging.getLogger(name).setLevel(logging.WARNING)
    if _PLUGINS_DEBUG:
        show_all_lines()
    # Hermes: _line_buffer_piped_stdout in hermes_logging.py. A program without a stdout has None here.
    if sys.stdout is not None and not sys.stdout.line_buffering:
        with suppress(OSError, ValueError):
            sys.stdout.reconfigure(line_buffering=True)
    # Hermes: tools/skills_sync.py, which the gateway imports at its start. A character without a UTF-8 form becomes `?`.
    for stream in (sys.stdout, sys.stderr):
        if stream is not None:
            with suppress(OSError, ValueError):
                stream.reconfigure(encoding="utf-8", errors="replace")


def show_all_lines() -> None:
    """With `HERMES_PLUGINS_DEBUG=1`, a person who writes a plugin sees on stderr what the loader does.

    Hermes: _install_plugin_debug_handler in hermes_cli/plugins.py.
    """
    handler = logging.StreamHandler(sys.stderr)
    handler.setLevel(logging.DEBUG)
    handler.setFormatter(logging.Formatter("[plugins] %(levelname)s %(message)s"))
    logger.addHandler(handler)
    logger.setLevel(logging.DEBUG)
    logger.propagate = True
    logger.debug("HERMES_PLUGINS_DEBUG=1 — verbose plugin discovery logging enabled")


def flush() -> None:
    for stream in (sys.stdout, sys.stderr):
        with suppress(Exception):  # A plugin can put its own object there.
            stream.flush()


def name_thread(name: str) -> None:
    """The threads of the loader begin in Rust, and Python does not know their names."""
    threading.current_thread().name = name


def log_failure(name: str, level: int, text: str, error: BaseException) -> None:
    logging.getLogger(name).log(level, text, exc_info=error)


def discover_in_background(name: str, manager: PluginManager) -> None:
    name_thread(name)
    discover_at_start(manager)


def print_failure(error: BaseException) -> None:
    """What Python prints for an error that ends its thread."""
    threading.excepthook(threading.ExceptHookArgs((type(error), error, error.__traceback__, threading.current_thread())))


def short_number(number: float) -> str:
    return f"{number:g}"


def read_manifest(home: str, file: Path, folder: Path, source: str, category: str) -> PluginManifest | None:
    return with_home(home, parse_manifest_file, file, folder, source, category)


def read_package(home: str, file: Path, folder: Path, source: str, category: str) -> PluginManifest | None:
    return with_home(home, manifests.read_package, file, folder, source, category)


def removal_error(home: str, manifest: PluginManifest) -> str | None:
    return with_home(home, catalog.removal_error, manifest)


def identity(manifest: PluginManifest) -> tuple[Shown, Shown, str, str, bool]:
    """What Rust knows about a plugin. It comes from the manifest that the plugin gets: the file can change."""
    return shown(manifest.name), shown(manifest_key(manifest)), str(manifest.kind), manifest.path, manifest.portable


def load_order(manifests: list[PluginManifest]) -> list[int]:
    places = {manifest_key(manifest): index for index, manifest in enumerate(manifests)}
    order = resolve_plugin_load_order({key: manifests[index] for key, index in places.items()})
    return [places[key] for key in order]


# The answer for a setting that is not there. None is a value.
_UNSET = object()
# By home: the settings of its plugins as a text, as objects that no plugin gets, and as the objects for the plugins. As in
# Hermes, a list that a plugin changes stays changed for each reader until somebody writes config.yaml.
_ENTRIES: dict[str, tuple[str, object, object]] = {}


class Inventory(PluginInventory):
    """The plugins of `ctx.inventory()`. The list of their tools gives an error, because ferrmes does not run them yet."""

    __slots__ = ()

    def __init__(self, plugins: tuple[RegisteredPlugin, ...]):
        object.__setattr__(self, "plugins", plugins)  # The class of Hermes is frozen.

    @property
    def tools(self) -> None:
        raise MissingName("hermes_cli.plugin_events.PluginInventory.tools")


class PluginContext:
    """The `ctx` of `register(ctx)`. Hermes: hermes_cli/plugins_context.py and plugins_dispatch.py."""

    def __init__(self, manifest: PluginManifest, manager: PluginManager):
        self.manifest = manifest
        # Not `_manager`: under that name a plugin looks for the manager of Hermes, with all its parts. A private name
        # of Hermes never has another meaning here.
        self._home_manager = manager
        self._load_abandoned = False

    def __getattr__(self, name: str) -> object:
        if name in MISSING:
            raise MissingName(f"hermes_cli.plugins_context.PluginContext.{name}")
        raise AttributeError(f"{type(self).__name__!r} object has no attribute {name!r}", name=name, obj=self)

    @property
    def plugin_id(self) -> str:
        return manifest_key(self.manifest)

    def has_capability(self, capability: str) -> bool:
        if capability not in capabilities.CAPABILITY_REGISTRY:
            capabilities.logger.debug("capability check for unknown id %r (plugin %s) — denied", capability, self.plugin_id)
            return False
        if has_grant(self.plugin_id):
            raise MissingName("hermes_cli.plugins_context.PluginContext.has_capability",
                              "The settings give this plugin a right, and ferrmes has no rights of plugins.")
        log_refusal(self.plugin_id, capability)
        return False

    def has_plugin(self, plugin_id: str) -> bool:
        # A copy: another plugin can load in another thread.
        return any(plugin.enabled and plugin_id in (key, plugin.manifest.name)
                   for key, plugin in list(self._home_manager.plugins.items()))

    @property
    def profile_name(self) -> str:
        try:
            return get_active_profile_name()
        except Exception:
            return "default"

    def inventory(self) -> Inventory:
        plugins = sorted(self._home_manager.plugins.copy().items())
        return Inventory(tuple(
            RegisteredPlugin(key, plugin.manifest.name, plugin.manifest.version, plugin.manifest.kind, plugin.enabled)
            for key, plugin in plugins))

    def _segments(self, key: str) -> tuple[str, ...]:
        """The names in the key of a setting."""
        try:
            return _plugin_relative_segments(key)
        except ValueError:
            logger.warning("Rejected config path %r from plugin %s", key, self.plugin_id)
            raise

    def get_config(self, key: str, default: object = None) -> object:
        """Reads `plugins.entries.<plugin_id>.settings.<key>`, or the older `config` in place of `settings`."""
        segments = self._segments(key)
        home = str(get_hermes_home())
        read = read_setting("entries")
        known = _ENTRIES.get(home)
        if known is None or known[0] != repr(read):
            known = _ENTRIES[home] = repr(read), read, copy.deepcopy(read)
        _, read, given = known
        # A plugin can write back what it reads here. With this, the writer finds the `${NAME}` that the value came from.
        _LAST_EXPANDED_CONFIG_BY_PATH[str(get_config_path())] = {"plugins": {"entries": read}}
        entry = _plugin_settings_entry({"plugins": {"entries": given}}, self.plugin_id)
        if entry is None:
            return default
        value = _nested_plugin_value(entry.get("settings"), segments, _UNSET)
        return value if value is not _UNSET else _nested_plugin_value(entry.get("config"), segments, default)

    def set_config(self, key: str, value: object) -> None:
        """Writes one setting into config.yaml."""
        save_plugin_setting(self.plugin_id, self._segments(key), value)
        _ENTRIES.pop(str(get_hermes_home()), None)

    def on_unload(self, callback: Callable[[], object]) -> PluginRegistration | None:
        """`callback` runs when the plugin unloads, in the reverse order of all that the plugin registered."""
        if self._is_abandoned("on_unload"):
            return None
        if not callable(callback):
            raise TypeError("on_unload callback must be callable")
        registration = self._add("on_unload", "on_unload", getattr(callback, "__name__", "callback"), callback)
        if registration is not None:
            logger.debug("Plugin %s registered on_unload callback", self.manifest.name)
        return registration

    def register_hook(
        self, hook_name: str, callback: Callable, *, hold_stream: bool = False,
    ) -> PluginRegistration | None:
        """ferrmes calls `callback` at this hook, after the functions that are there already."""
        manager = self._home_manager
        registration = self._add_callback("register_hook", "hook", hook_name, callback, manager._hooks, VALID_HOOKS)
        if registration is None:
            return None
        if hold_stream and hook_name != STREAM_HOLDING_HOOK:
            logger.warning("Plugin '%s' set hold_stream on '%s'; only %s rewrites the reply, ignored",
                           self.manifest.name, hook_name, STREAM_HOLDING_HOOK)
        else:
            registration.hold_stream = hold_stream
        return registration

    def register_middleware(self, kind: str, callback: Callable) -> PluginRegistration | None:
        """`callback` changes a request, or stands around a call. `kind` says which one."""
        return self._add_callback(
            "register_middleware", "middleware", kind, callback, self._home_manager._middleware, VALID_MIDDLEWARE)

    def _add_callback(self, function: str, kind: str, name: str, callback: Callable, table: Table,
                      valid: set[str]) -> PluginRegistration | None:
        if self._is_abandoned(function):
            return None
        if name not in valid:
            logger.warning("Plugin '%s' registered unknown %s '%s' (valid: %s)", self.manifest.name, kind, name,
                           ", ".join(sorted(valid)))
        manager = self._home_manager
        new = Key(name)
        owner = next((one for one in (self.plugin_id, self.manifest.name) if isinstance(one, str) and one), None)
        registration = None
        while registration is None:
            changes = table.changes
            key = table.find(name, new.hash) or new
            with manager.lock:
                # Again: the time can end after the first look, and then the loader would not take this function back.
                if self._load_abandoned:
                    break
                if table.changes != changes:
                    continue  # Another thread was faster, maybe with the same name.
                if key is new:
                    table.keys.append(key)
                    table.changes += 1
                key.callbacks.append(callback)
                if owner is not None:
                    key.owners[id(callback)] = owner
                registration = manager.track(self.manifest, kind, name, lambda: self._remove(table, key, callback))
        if registration is None:
            self._is_abandoned(function)
            return None
        logger.debug("Plugin %s registered %s: %s", self.manifest.name, kind, name)
        return registration

    def _add(self, function: str, kind: str, key: str, release: Callable[[], object], *,
             persistent: bool = False) -> PluginRegistration | None:
        """Puts a registration of this plugin in the ledger. `function` is the one of `ctx` that makes it. None: the load
        took too long, and the loader has taken back all that it registered. A kind that also changes a list of the manager
        does both under `manager.lock`, as `_add_callback`."""
        with self._home_manager.lock:
            if not self._load_abandoned:
                return self._home_manager.track(self.manifest, kind, key, release, persistent=persistent)
        self._is_abandoned(function)
        return None

    def _is_abandoned(self, function: str) -> bool:
        if self._load_abandoned:
            logger.warning("Plugin '%s' called %s() after its load timed out; ignored", self.manifest.name, function)
        return self._load_abandoned

    def _remove(self, table: Table, key: Key, callback: Callable) -> None:
        with self._home_manager.lock:
            table.remove(key, callback)

    def _abandon_load(self) -> None:
        """The plugin took too long. Its thread can still run, and what it registers from now on has no effect."""
        with self._home_manager.lock:
            self._load_abandoned = True


def read_setting(name: str) -> object:
    """This setting below `plugins`, as it counts for the home of the caller. None when it is missing or empty."""
    from ferrmes_plugin_manager import read_settings  # Rust puts it there after this module is ready.

    return read_settings(str(get_hermes_home()), name)


def runs_in_own_process() -> bool:
    """Whether the code of a plugin that is not built-in runs outside of this process.

    Hermes: isolation_mode in hermes_cli/plugin_isolation.py.
    """
    if os.environ.get(HOST_PROCESS_ENV) == "1":
        return False
    raw = read_setting("isolation")
    mode = str(raw or "in_process").strip().lower().replace("-", "_")
    if mode not in {"host", "in_process"}:
        logger.warning("plugins.isolation=%r is not one of host, in_process; loading plugins in-process", raw)
    return mode == "host"


def has_grant(plugin_id: str) -> bool:
    """Whether the settings give the plugin a right. As in Hermes, settings that nobody can read give none.

    Hermes: _plugin_entry, granted_capabilities and _legacy_gate_set in hermes_cli/plugin_capabilities.py.
    """
    try:
        entry = (read_setting("entries") or {}).get(plugin_id)
    except Exception:
        return False
    if not isinstance(entry, dict):
        return False
    granted = entry.get("granted_capabilities")
    if isinstance(granted, list) and any(
            isinstance(one, str) and one.strip() in capabilities.CAPABILITY_REGISTRY for one in granted):
        return True
    return any(_legacy_key(entry, spec.legacy_path) for spec in capabilities.CAPABILITY_REGISTRY.values())


def _legacy_key(entry: object, path: tuple[str, ...]) -> bool:
    for name in path:
        if not isinstance(entry, dict):
            return False
        entry = entry.get(name)
    return bool(path and entry)


def log_refusal(plugin_id: str, capability: str) -> None:
    capabilities.logger.info("capability_check plugin=%s capability=%s decision=deny checked_by=plugin_capability_granted "
                             "evidence=not granted", plugin_id, capability)


class PluginLoadTimeout(Exception):
    """A plugin has no more time, or the program has no more threads for plugins that hang. Hermes: plugins_loader.py."""

    __module__ = "hermes_cli.plugins_loader"  # A traceback in the log shows it.


class Load:
    """One load of a plugin with code. Rust gives it a thread, watches its time and says how it ended.

    Hermes: _load_plugin_scoped and run_with_load_deadline in hermes_cli/plugins_loader.py.
    """

    def __init__(self, home: str, manifest: PluginManifest, manager: PluginManager):
        self.home = home
        self.manager = manager
        self.context = PluginContext(manifest, manager)
        self.loaded = LoadedPlugin(manifest)
        self.first = len(manager.order)
        self.contexts = [self.context]
        self.is_inside = LOADS.get() is not None  # Another plugin loads it.
        # A plugin sees the variables of the thread that asked for the search, and changes only its own.
        self.surroundings = contextvars.copy_context()
        # Before each load, Hermes asks if the plugin can replace a tool of Hermes, and logs the answer. A built-in plugin can
        # always do that. With a right in the settings the answer would not be true here, so the log has no line.
        with home_scope(home):
            is_built_in = manifest.source == "bundled"
            if not is_built_in and not has_grant(self.context.plugin_id):
                log_refusal(self.context.plugin_id, "tools.override")
            self.needs_own_process = not is_built_in and runs_in_own_process()
            if not self.needs_own_process:
                # The load deadline is for import and register(), not for the diagnostic scan.
                _warn_before_load(manifest)

    def run_in_thread(self, name: str) -> bool:
        """Runs the code of the plugin in a thread that is only for it. False: it has no `register`."""
        name_thread(name)
        self.surroundings.run(LOADS.set, self.contexts)
        return self.surroundings.run(self.run_here)

    def run_inside(self) -> bool:
        """Runs a plugin that another plugin loads. The time of the other one is for both."""
        contexts = LOADS.get()
        contexts.append(self.context)
        try:
            return self.run_here()
        finally:
            contexts.remove(self.context)

    def run_here(self) -> bool:
        with home_scope(self.home):
            return self._import_and_register()

    def _import_and_register(self) -> bool:
        context, manifest = self.context, self.context.manifest
        if manifest.provides_locales:
            context.register_locale_dir  # Hermes calls it for the plugin, and it is missing here.
        if manifest.source == "entrypoint":
            module = _load_entrypoint_module(manifest)
        else:
            module = _load_directory_module(manifest, self.manager.scope_key)
        if callable(module) and not isinstance(module, types.ModuleType):
            register = module  # The entry point `module:function` is the function itself.
            module = sys.modules.get(getattr(register, "__module__", ""))
        else:
            register = getattr(module, "register", None)
        self.loaded.module = module
        if register is None:
            return False
        register(context)
        return True

    def abandon(self) -> None:
        for context in list(self.contexts):
            context._abandon_load()

    def succeed(self) -> None:
        with self.manager.lock:
            own = [one for one in self.manager.order[self.first:] if one.plugin_key == self.context.plugin_id and one.active]
        for one in own:
            self.loaded.registered.setdefault(one.kind, []).append(one.key)
        logger.debug("  registered: %d tool(s), %d hook(s), %d middleware, %d slash command(s), %d CLI command(s)",
                     *(len(self.loaded.registered.get(kind, ()))
                       for kind in ("tool", "hook", "middleware", "command", "cli_command")))
        self.loaded.enabled = True
        self._record()

    def end_without_register(self) -> None:
        self.loaded.error = "no register() function"
        logger.warning("Plugin '%s' has no register() function", self.context.manifest.name)
        self._record()

    def fail(self, error: BaseException) -> None:
        """Takes back what the plugin registered. A `KeyboardInterrupt` ends the search in place of that."""
        try:
            raise error  # An error of an `on_unload` of the plugin then names this one as the one before.
        except (Exception, SystemExit):
            with home_scope(self.home):
                self.manager.dispose_of(self.context.plugin_id)
            self.loaded.error = load_error_text(error)
            logger.warning("Failed to load plugin '%s': %s", self.context.manifest.name, self.loaded.error,
                           exc_info=_PLUGINS_DEBUG)
        self._record()

    def _record(self) -> None:
        self.manager.plugins[self.context.plugin_id] = self.loaded


def missing_names(path: Path) -> list[tuple[Path, int, str | None, str]]:
    return [(issue.file, issue.line, issue.name, str(issue)) for issue in check_missing_names(path, MISSING)]


def _warn_missing_names(manifest: PluginManifest, path: Path) -> None:
    for _, _, _, message in missing_names(path):
        logger.warning("Plugin '%s': %s", manifest_key(manifest), message)


def _warn_before_load(manifest: PluginManifest) -> None:
    if manifest.source != "entrypoint":
        path = Path(manifest.path)
        if (path / "__init__.py").is_file():
            _warn_missing_names(manifest, path)
        return
    module = manifest.path.split(":", 1)[0].strip()
    # Use discovery's source lookup. Looking up a dotted spec directly would import its parent package.
    with suppress(ImportError, AttributeError, OSError, TypeError, ValueError):
        origin = manifests._resolve_module_origin(module)
        if origin and origin.endswith(".py"):
            path = Path(origin)
            parents = module.count(".") + (path.name == "__init__.py")
            _warn_missing_names(manifest, path.parents[parents - 1] if parents else path)


def _load_entrypoint_module(manifest: PluginManifest) -> object:
    """Hermes: hermes_cli/plugins_loader.py."""
    for ep in importlib.metadata.entry_points().select(group=ENTRY_POINTS_GROUP):
        if ep.name == manifest.name:
            return ep.load()
    raise ImportError(f"Entry point '{manifest.name}' not found in group '{ENTRY_POINTS_GROUP}'")


def register_client_tools(home: str, manifest: PluginManifest, manager: PluginManager) -> None:
    with_home(home, _register_client_tools, manifest, manager)


def _register_client_tools(manifest: PluginManifest, manager: PluginManager) -> None:
    """Hermes: _register_deferred_platform and _register_deferred_platform_tools in hermes_cli/plugins_loader.py."""
    key, name = manifest_key(manifest), manifest.name or ""
    platform = name.removesuffix("-platform") if name.endswith("-platform") else Path(manifest.path).name
    # ferrmes has no registry of platforms yet. The plugin is on in the list, so the log has its line too.
    logger.debug("Registered deferred platform loader: %s (plugin=%s)", platform, key)
    if not manifest.provides_tools:
        return
    declared = list(manifest.provides_tools)
    if not (Path(manifest.path) / "tools.py").is_file():
        logger.warning(
            "Plugin '%s' declares provides_tools %s but has no tools.py; "
            "those tools will not be available in CLI/TUI sessions.", key, declared,
        )
        return
    _warn_before_load(manifest)
    try:
        module = _load_directory_module(manifest, manager.scope_key)
        register_tools = getattr(importlib.import_module(f"{module.__name__}.tools"), "register_tools", None)
        if register_tools is None:
            logger.warning(
                "Plugin '%s' declares provides_tools %s but its tools.py "
                "has no register_tools(ctx); those tools will not be "
                "available in CLI/TUI sessions.", key, declared,
            )
            return
        register_tools(PluginContext(manifest, manager))
        logger.debug("Deferred platform '%s': pre-registered %d client tool(s) %s", key, 0, [])
    except (Exception, SystemExit) as exc:
        # `ctx.register_tool` is missing here, so a plugin fails before its first tool.
        logger.warning(
            "Plugin '%s': client-tool pre-registration failed before registering any of its %d declared tool(s) (%s). "
            "The remainder will be missing from CLI/TUI sessions.", key, len(declared), exc, exc_info=_PLUGINS_DEBUG,
        )


def load_package(home: str, manifest: PluginManifest, manager: PluginManager) -> None:
    """Loads a plugin with a `plugin.json`."""
    error = with_home(home, _load_portable_plugin, manifest)
    manager.record(manifest, error is None, error, False)


def _load_portable_plugin(manifest: PluginManifest) -> str | None:
    """Gives the reason when the plugin does not load. Hermes: hermes_cli/plugins_loader.py."""
    key = manifest_key(manifest)
    try:
        package = load_agent_plugin(Path(manifest.path), get_hermes_home() / "plugin-data" / manifest.data_namespace)
        for diagnostic in package.diagnostics:
            logger.warning("Agent Plugin '%s' [%s]: %s", key, diagnostic.scope, diagnostic.message)
        if package.skills:
            raise MissingName("hermes_cli.plugins_context.PluginContext.register_skill")
        if package.mcp_servers:
            raise MissingName("hermes_cli.plugins.PluginManager.get_portable_mcp_servers")
    except (Exception, SystemExit) as exc:
        error = load_error_text(exc)
        logger.warning("Agent Plugin '%s' disabled: %s", key, error)
        return error
    return None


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
    slug = manifest_key(manifest).replace("/", "__").replace("-", "_")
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


def sweep_pending_deletes(home: str) -> None:
    """Deletes the plugins that an earlier gateway still used when the person removed them. A file `<name>.path` names a
    folder that could not move to here.

    Hermes: sweep_pending_plugin_deletes in hermes_cli/plugins_cmd_remove.py.
    """
    root = Path(home) / "cache/plugin-pending-delete"
    if not root.is_dir():
        return
    for entry in root.iterdir():
        if entry.suffix == ".path" and entry.is_file():
            held = Path(entry.read_text(encoding="utf-8-sig").strip())
            _remove_tree(held)
            if not held.exists():
                entry.unlink(missing_ok=True)
        else:
            _remove_tree(entry)


def _remove_tree(path: Path) -> None:
    """Also deletes files in a folder that is read-only. What is left is for the next start.

    Hermes: rmtree_readonly in utils/files.py.
    """
    def on_error(function: Callable, name: str, error: BaseException) -> None:
        if not isinstance(error, PermissionError):
            raise error
        for one in (os.path.dirname(name), name):
            if one:
                with suppress(OSError):
                    os.chmod(one, os.stat(one).st_mode | stat.S_IWUSR | stat.S_IXUSR)
        function(name)

    with suppress(OSError):
        shutil.rmtree(path, onexc=on_error)


def tell_of_channels(manager: PluginManager, count_channels: Callable[[], int]) -> None:
    """From now on, the log says after each new load how many channels of the gateway have the functions of the plugins.

    Hermes: _subscribe_plugin_rewire and _rewire_plugin_handlers in gateway/run_plugin_rewire.py.
    """
    def tell(_plugins: list) -> None:
        if count := count_channels():
            logging.getLogger("gateway.run_plugin_rewire").info("Re-wired plugin handlers on %d adapter(s)", count)

    manager.on_plugin_loaded(tell)
    manager.on_plugins_reloaded(tell)


def answer_reload(home: str, parameters: str, adapters: int) -> tuple[bool, str]:
    """The answer to the verb `reload-plugins` of the control socket: whether it worked, and JSON or the error. `home` is
    the one of the gateway, and `adapters` the number of its channels.

    Hermes: handle_request_line in gateway/control_socket.py.
    """
    try:
        return True, json.dumps(with_home(home, _reload_plugins, json.loads(parameters), adapters), default=str)
    except Exception as error:
        return False, f"{type(error).__name__}: {error}"


def _reload_plugins(parameters: dict, adapters: int) -> dict:
    """Hermes: reload_plugins_verb in gateway/run_plugin_rewire.py."""
    own = get_hermes_home()
    requested = Path(str(parameters.get("home") or own)).expanduser()
    if hermes_home_key(requested) != hermes_home_key(own):  # A gateway of ferrmes serves one home.
        return {"reloaded": False, "error": "home is not served by this gateway", "home": str(requested)}
    manager = get_plugin_manager()
    manager.discover_and_load(force=True)
    names = sorted(manager.plugins)
    activations = activation_summaries(manager) + dependency_blocked_summaries(manager)
    # A plugin cannot bring a channel yet, so there is none to connect again.
    return {"reloaded": True, "home": str(requested), "plugins": names, "activations": activations,
            "adapters_rewired": adapters, "platforms_restarted": [], "platforms_pending": False}
