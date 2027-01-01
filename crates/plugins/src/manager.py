# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""The plugins of each home: which ones are loaded, what they registered, and how all of it goes away again.

`ferrmes_library` has to be imported before.
"""

import contextvars
import logging
import os
import threading
import types
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import dataclass, field
from operator import itemgetter
from pathlib import Path

from ferrmes_library import HOME, MissingName
from ferrmes_plugin_activation import activation_summaries
from ferrmes_plugin_manifests import manifest_key
from hermes_cli.plugins import _PLUGINS_DEBUG
from hermes_cli.plugins_dispatch import _HOOK_TIMEOUT_SUPPRESSION_SECONDS, PluginDispatchMixin
from hermes_cli.plugins_ledger import PluginRegistration
from hermes_cli.plugins_manifest import PluginManifest
from hermes_constants import PROFILE_ID_RE, get_hermes_home, hermes_home_key, named_profile_is_deleted
from utils import atomic_json_write

logger = logging.getLogger("hermes_cli.plugins")

# Finds and loads the plugins of one manager. Rust puts it here. False: the safe mode is on, and nothing loaded.
search: Callable[[PluginManager], bool]
# The settings of a home below `plugins` in its config.yaml, or the one that the names after the home lead to. From Rust too.
read_settings: Callable[..., object]

# In a thread that loads a plugin: the `ctx` of the plugin, and of the plugins that it loads itself. One time is for all.
LOADS: contextvars.ContextVar[list | None] = contextvars.ContextVar("ferrmes_plugin_loads", default=None)

_MANAGERS: dict[str, PluginManager] = {}
_MANAGERS_LOCK = threading.Lock()

# The name of the class of a value, or None for a text, and its text.
Shown = tuple[str | None, str]


def shown(value: object) -> Shown:
    if issubclass(type(value), str):
        return None, str.__str__(value)  # Not `str(value)`: a plugin can give a class of its own.
    try:
        text = str(value)
    except Exception:
        text = object.__repr__(value)
    return type(value).__name__, text


@contextmanager
def home_scope(home: str | Path) -> Iterator[None]:
    """Code in this block runs for the profile with this home. Hermes: _plugin_home_scope in hermes_cli/plugins_loader.py."""
    token = HOME.set(str(home))
    try:
        yield
    finally:
        HOME.reset(token)


def with_home(home: str, function: Callable, *arguments: object) -> object:
    with home_scope(home):
        return function(*arguments)


class PluginHomeMoved(RuntimeError):
    """The name of the profile leads to another folder than the one that this process knows it by."""


class Key:
    """A hook or a kind of middleware, with its functions. A plugin can write the hash, the equality and the text of its
    name, so all of them run without the lock."""

    def __init__(self, name: object):
        self.name = name
        self.hash = hash(name)
        self.shown = shown(name)
        # A call goes through this same list, so it also calls a function that comes during the call.
        self.callbacks: list[Callable] = []
        # The key of the plugin that registered a function last, by the `id` of the function.
        self.owners: dict[int, str] = {}


class Table:
    """The functions of all hooks, or of all middleware. In Hermes, it is a dict with a list for each name."""

    def __init__(self) -> None:
        self.keys: list[Key] = []  # A key keeps its place until its last function goes.
        self.changes = 0  # how often a key came or went

    def find(self, name: object, number: int | None = None) -> Key | None:
        """`number` is the hash of the name, if the caller has it already."""
        if number is None:
            number = hash(name)
        return next((key for key in list(self.keys)
                     if key.hash == number and (key.name is name or key.name == name)), None)

    def get(self, name: object, default: object = None) -> object:
        """For the code of Hermes, which asks a dict."""
        key = self.find(name)
        return default if key is None else key.callbacks

    def remove(self, key: Key, callback: Callable) -> None:
        """Removes the last one of the same functions. The caller has the lock, and its own reference to the function."""
        places = [place for place, one in enumerate(key.callbacks) if one is callback]
        if not places:
            return
        del key.callbacks[places[-1]]
        if len(places) == 1:
            key.owners.pop(id(callback), None)
        if not key.callbacks:
            self.keys = [one for one in self.keys if one is not key]
            self.changes += 1

    def clear(self) -> list[Key]:
        """The caller has the lock, and keeps the result until after the lock."""
        old, self.keys = self.keys, []
        self.changes += 1
        return old


@dataclass
class Command:
    """The slash command of a plugin, as its last registration has it."""

    handler: Callable
    description: object  # A text, as long as the plugin gives one.
    args_hint: str
    runs_beside_turn: bool


@dataclass
class LoadedPlugin:
    """What became of one plugin. Hermes: hermes_cli/plugins.py."""

    manifest: PluginManifest
    module: types.ModuleType | None = None
    # The keys of what it registered in its load, for each kind.
    registered: dict[str, list[object]] = field(default_factory=dict)
    enabled: bool = False
    error: str | None = None
    deferred: bool = False  # Its code waits until something needs the platform.

    @property
    def runs(self) -> bool:
        return not self.error and not self.deferred


class PluginManager(PluginDispatchMixin):
    """The plugins of one home. The names with `_` at the start are for the code of Hermes that calls hooks and middleware.

    Hermes: hermes_cli/plugins.py, plugins_ledger.py and plugins_loader.py.
    """

    def __init__(self, scope_key: str, owner_home: Path):
        self.scope_key = scope_key  # the home without links
        self._named_home = owner_home.expanduser().absolute()
        self._saw_home = os.path.isdir(scope_key)
        # One search or unload at a time. A plugin can hold it as long as its load may take.
        self.discovery_lock = threading.RLock()
        self.discovered = False
        self.plugins: dict[str, LoadedPlugin] = {}
        self._hooks = Table()
        self._middleware = Table()
        # All registrations of a name, because the one before works again when the last one goes.
        self.commands: dict[str, list[Command]] = {}
        self._hook_running_callbacks: dict[tuple, object] = {}
        self._hook_abandoned: dict[tuple, set] = {}
        self._hook_timeout_suppressed_until: dict[tuple, float] = {}
        self._hook_timeout_lock = threading.Lock()
        self._hook_timeout_suppression_seconds = _HOOK_TIMEOUT_SUPPRESSION_SECONDS
        self._hook_failures_reported: set[tuple] = set()
        # The ledger: each registration with the function that takes it back, for each plugin and in the order of all.
        self.owned: dict[str, list[PluginRegistration]] = {}
        self.order: list[PluginRegistration] = []
        self._carryover: list[PluginRegistration] = []
        # For the two tables, the commands and the ledger. The thread of a plugin that took too long can change them while another plugin
        # loads, and the loader waits for this lock at the end of the time. So no code of a plugin may run under it, also
        # no hash of a name and no end of an object.
        self.lock = threading.RLock()
        # They belong to the process, so no unload takes them away.
        self._loaded_listeners: list[Callable] = []
        self._reloaded_listeners: list[Callable] = []

    def __getattr__(self, name: str) -> object:
        """The library gives this object to a plugin that asks for the manager, and Hermes has more in it."""
        if name.startswith("__"):  # Python itself asks for these.
            raise AttributeError(f"{type(self).__name__!r} object has no attribute {name!r}", name=name, obj=self)
        raise MissingName(f"hermes_cli.plugins.PluginManager.{name}")

    def owner_home(self) -> str:
        """The name of the profile that leads to its folder now."""
        home = self._name_leading_here()
        if home is None:
            raise PluginHomeMoved(f"no profile name leads to {self.scope_key} any more ({self._named_home} was "
                                  "repointed, renamed or removed): restart Hermes to run this profile's plugins")
        return str(home)

    def _name_leading_here(self) -> Path | None:
        names = [self._named_home, *_profile_names_beside(self._named_home)]
        home = next((name for name in names if self._leads_here(name)), None)
        if home is not None:
            self._named_home = home
        return home

    def _leads_here(self, path: Path) -> bool:
        # The process remembers one folder for each name. A name that led to another folder before still means that one.
        if os.path.normcase(os.path.realpath(path)) != self.scope_key or hermes_home_key(path) != self.scope_key:
            return False
        # A home that was there once and is gone was removed. Another one waits for its first start.
        if os.path.isdir(path):
            self._saw_home = True
            return True
        return not self._saw_home

    def discover_and_load(self, force: bool = False) -> None:
        """Finds and loads the plugins, once. `force` unloads all of them and does it again."""
        if self.discovered and not force and LOADS.get() is not None:
            # A plugin asks for it in its load. The thread that waits for the plugin has the lock.
            return
        with self.discovery_lock, home_scope(self.owner_home()):
            if self.discovered and not force:
                return
            before = self._running_modules()
            if force:
                # Hermes also reads the settings here, so a mistake in them is in the log before the ends of the plugins.
                read_settings(str(get_hermes_home()))
                self.unload()
            # Before the search, because a plugin can ask for a search in its load.
            self.discovered = True
            try:
                if not search(self):
                    return
                self._evict_what_did_not_come_back()
            except BaseException:
                self.discovered = False  # The next caller tries again.
                raise
            after = self._running_modules()
            changed = [key for key, module in before.items() if key not in after or after[key] is not module]
            known = frozenset(before)
            del before, after  # An old module must not stay for the listeners.
        # Without the lock: a listener can read the plugins from another thread.
        self._tell_of_new_plugins(known)
        if changed:
            _tell(self._reloaded_listeners, changed, "plugins-reloaded")

    def _running_modules(self) -> dict[str, types.ModuleType | None]:
        return {key: plugin.module for key, plugin in list(self.plugins.items()) if plugin.runs}

    def _tell_of_new_plugins(self, known: frozenset[str]) -> None:
        if not self._loaded_listeners:
            return
        summaries = [summary for summary in activation_summaries(self) if summary["key"] not in known]
        if summaries:
            _tell(self._loaded_listeners, summaries, "plugin-loaded")

    def on_plugin_loaded(self, callback: Callable[[list[dict]], object]) -> Callable[[], None]:
        """`callback` gets the summaries of the plugins that the process did not have before a search. It runs in the
        thread of the search. The result ends the subscription."""
        return _subscribe(self._loaded_listeners, callback, "on_plugin_loaded")

    def on_plugins_reloaded(self, callback: Callable[[list[str]], object]) -> Callable[[], None]:
        """`callback` gets the keys of the plugins that ran before a forced search, and now are gone or have new code."""
        return _subscribe(self._reloaded_listeners, callback, "on_plugins_reloaded")

    def record(self, manifest: PluginManifest, enabled: bool, error: str | None, deferred: bool) -> None:
        """Notes a plugin whose code did not run here."""
        self.plugins[manifest_key(manifest)] = LoadedPlugin(manifest, enabled=enabled, error=error, deferred=deferred)

    def track(self, manifest: PluginManifest, kind: str, key: str, release: Callable[[], object], *,
              persistent: bool = False) -> PluginRegistration:
        """Puts a registration in the ledger. `release` takes it back. A persistent one belongs to the whole process: it
        stays when all plugins unload for a new search, and goes after the search when its plugin did not register it again.

        A caller with the lock must have its own reference to `key`.
        """
        registration = PluginRegistration(
            kind=kind, key=key, release=release, plugin_key=manifest_key(manifest), persistent=persistent)
        registration._on_dispose = lambda disposed: self._forget([disposed])
        with self.lock:
            self.owned.setdefault(registration.plugin_key, []).append(registration)
            if not persistent:
                self.order.append(registration)
        return registration

    def _forget(self, registrations: list[PluginRegistration]) -> None:
        # The caller keeps the registrations, so none of them ends under the lock.
        gone = {id(registration) for registration in registrations}
        with self.lock:
            self.order = [one for one in self.order if id(one) not in gone]
            for key, owned in list(self.owned.items()):
                if left := [one for one in owned if id(one) not in gone]:
                    self.owned[key] = left
                else:
                    del self.owned[key]

    def dispose_of(self, plugin_key: str) -> None:
        """Takes back what a plugin registered before its load failed."""
        with self.lock:
            registrations = [one for one in self.order if one.plugin_key == plugin_key]
        _dispose(registrations)
        self._forget(registrations)

    def unload(self, plugin: str | None = None) -> bool:
        """Takes back what one plugin or all of them registered, the last one first. `plugin` is a key, or a name when no
        plugin has that key. False: there was nothing.

        It also works when no name leads to the home any more, because it stops the work of the plugins.
        """
        with self.discovery_lock, home_scope(self._name_leading_here() or self.scope_key):
            with self.lock:
                order, owned = list(self.order), {key: list(own) for key, own in self.owned.items()}
            if plugin is None:
                keys = set(owned) | set(self.plugins)
                registrations = order
            else:
                keys = {plugin} if plugin in owned or plugin in self.plugins else {
                    key for key, loaded in list(self.plugins.items()) if loaded.manifest.name == plugin}
                registrations = [one for one in order if one.plugin_key in keys]
                registrations += [one for key in keys for one in owned.get(key, []) if one.persistent and one.active]
            _dispose(registrations)
            self._forget(registrations)
            if plugin is None:
                self._forget_all_plugins()
            else:
                for key in keys:
                    self.plugins.pop(key, None)
            return bool(keys or registrations)

    def _forget_all_plugins(self) -> None:
        with self.lock:
            # What a plugin still holds here ends after the lock.
            _old = (self.owned, self.order, self.plugins, self._hooks.clear(), self._middleware.clear(), self.commands)
            carried = {id(one) for one in self._carryover}
            self._carryover += [one for one in self._active_persistent() if id(one) not in carried]
            self.owned, self.order, self.plugins, self.commands = {}, [], {}, {}
        with self._hook_timeout_lock:
            self._hook_running_callbacks.clear()
            self._hook_abandoned.clear()
            self._hook_timeout_suppressed_until.clear()
        self._hook_failures_reported.clear()
        self.discovered = False

    def remove_command(self, name: str, command: Command) -> None:
        """The caller has its own reference to the command, so nothing of the plugin ends under the lock."""
        with self.lock:
            left = [one for one in self.commands.get(name, ()) if one is not command]
            if left:
                self.commands[name] = left
            else:
                self.commands.pop(name, None)

    def last_commands(self) -> list[tuple[str, Command]]:
        """The commands that a chat can call."""
        with self.lock:
            return [(name, registered[-1]) for name, registered in self.commands.items()]

    def _active_persistent(self) -> list[PluginRegistration]:
        return [one for owned in self.owned.values() for one in owned if one.persistent and one.active]

    def _evict_what_did_not_come_back(self) -> None:
        """Hermes: _evict_stale_persistent_registrations."""
        carried, self._carryover = self._carryover, []
        with self.lock:
            active = self._active_persistent()
        # One that came back is only forgotten: the same object stands in the registry again, and its end would take it away.
        current = {(one.kind, one.key) for one in active}
        stale = [one for one in carried if one.active and (one.kind, one.key) not in current]
        for one in stale:
            logger.info("Evicting persistent registration %s/%s: plugin '%s' no longer supplies it after re-discovery",
                        one.kind, one.key, one.plugin_key)
        _dispose(stale)

    def _tracked_hook_owner(self, hook_name: str, callback: Callable) -> str | None:
        key = self._hooks.find(hook_name)
        return key and key.owners.get(id(callback))

    def hook_counts(self) -> list[tuple[Shown, int]]:
        return [(key.shown, len(key.callbacks)) for key in list(self._hooks.keys)]

    def counts(self) -> tuple[int, int]:
        plugins = list(self.plugins.values())
        return len(plugins), sum(plugin.enabled for plugin in plugins)

    def described(self) -> list[tuple]:
        """The plugins as `hermes plugins list` shows them. It raises TypeError for a number beside a text."""
        return [(shown(plugin.manifest.name), shown(key), str(plugin.manifest.kind), str(plugin.manifest.version),
                 shown(plugin.manifest.description), plugin.manifest.source, plugin.enabled,
                 *([shown(name) for name in plugin.registered.get(kind, ())]
                   for kind in ("tool", "hook", "middleware", "command")), plugin.error)
                for key, plugin in sorted(self.plugins.items(), key=itemgetter(0))]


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


def _dispose(registrations: list[PluginRegistration]) -> None:
    """Hermes: _dispose_registrations in hermes_cli/plugins_ledger.py."""
    for registration in reversed(registrations):
        try:
            registration.dispose()
        except Exception as exc:
            logger.warning("Failed to unload plugin registration %s/%s: %s", registration.plugin_key, registration.key,
                           exc, exc_info=_PLUGINS_DEBUG)


def _subscribe(listeners: list[Callable], callback: Callable, function: str) -> Callable[[], None]:
    if not callable(callback):
        raise ValueError(f"{function} requires a callable")
    listeners.append(callback)

    def unsubscribe() -> None:
        if callback in listeners:
            listeners.remove(callback)

    return unsubscribe


def _tell(listeners: list[Callable], news: list, event: str) -> None:
    for callback in list(listeners):
        try:
            callback(list(news))
        except Exception:
            logger.warning("%s listener %r raised", event, callback, exc_info=True)


def get_plugin_manager() -> PluginManager:
    """The manager for the home of the running call. Hermes: hermes_cli/plugins.py."""
    home = get_hermes_home()
    # A home can have a relative name. It means the same folder after the program goes to another one.
    key = hermes_home_key(home.absolute())
    with _MANAGERS_LOCK:
        if key not in _MANAGERS:
            _MANAGERS[key] = PluginManager(key, home)
        return _MANAGERS[key]


class SearchAtStart:
    """The search that the start of the gateway runs in a thread of its own."""

    def __init__(self) -> None:
        self.thread = threading.get_ident()
        self.ended = threading.Event()


_search_at_start: SearchAtStart | None = None


def discover_at_start(manager: PluginManager) -> None:
    """Hermes: start_background_plugin_discovery in hermes_cli/plugins.py."""
    global _search_at_start
    _search_at_start = search = SearchAtStart()
    try:
        manager.discover_and_load()
        _save_the_tool_sets()
    finally:
        search.ended.set()


def _save_the_tool_sets() -> None:
    """The next start reads it while its own search runs. The lists are empty, because no plugin can register a tool or an
    MCP server yet. Hermes: _persist_plugin_toolset_keys in hermes_cli/plugins.py."""
    try:
        atomic_json_write(get_hermes_home() / "cache" / "plugin_toolset_keys.json",
                          {"toolset_keys": [], "portable_mcp": [], "toolset_default_platforms": {}}, indent=None, mode=0o600)
    except Exception:
        logger.debug("plugin toolset key persist failed", exc_info=True)


def delivery_manager() -> PluginManager:
    """The manager for the home of the running call, after its first search. A manager says that it is done as soon as a
    search begins, so a call during the start waits for the end. A plugin can stop that search forever, so only the first
    calls wait, for 30 seconds.

    Hermes: _delivery_manager and _join_background_discovery in hermes_cli/plugins.py.
    """
    global _search_at_start
    manager = get_plugin_manager()
    search = _search_at_start
    # A thread that loads a plugin belongs to the search.
    if search is not None and search.thread != threading.get_ident() and LOADS.get() is None:
        search.ended.wait(30.0)
        _search_at_start = None
    if not manager.discovered:
        manager.discover_and_load()
    return manager
