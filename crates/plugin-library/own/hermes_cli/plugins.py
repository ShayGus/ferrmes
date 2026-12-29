# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
#
# The loader of ferrmes makes `ferrmes_plugin_manager` before a plugin can call these functions. The library works without
# the loader too, so each function imports it itself.


def discover_plugins(force: bool = False) -> None:
    """Finds and loads the plugins of the active home, once. `force` unloads all of them and does it again."""
    from ferrmes_plugin_manager import get_plugin_manager

    get_plugin_manager().discover_and_load(force=force)


def _delivery_manager():
    """The plugins of the active home. It searches for them if nobody did before."""
    from ferrmes_plugin_manager import delivery_manager

    return delivery_manager()


def _resolve_hook_callback_timeout() -> float:
    """How many seconds a function of a plugin has: `plugins.hook_callback_timeout`. Zero means all the time that it wants.

    Hermes: hermes_cli/plugins.py.
    """
    from ferrmes_plugin_manager import read_settings
    from hermes_cli.plugins_dispatch import _HOOK_CALLBACK_TIMEOUT_SECS, _MAX_HOOK_CALLBACK_TIMEOUT_SECS, logger
    from hermes_constants import get_hermes_home

    default = _HOOK_CALLBACK_TIMEOUT_SECS
    try:
        value = read_settings(str(get_hermes_home()), "hook_callback_timeout")
        if value is None:
            return default
        timeout = float(value)
    except (TypeError, ValueError):
        logger.warning("plugins.hook_callback_timeout is not a number; using default %gs", default)
        return default
    except Exception:
        return default
    if timeout < 0:
        logger.warning("plugins.hook_callback_timeout=%g is negative; using default %gs", timeout, default)
        return default
    if timeout > _MAX_HOOK_CALLBACK_TIMEOUT_SECS:
        logger.warning("plugins.hook_callback_timeout=%g exceeds max %gs; clamping", timeout, _MAX_HOOK_CALLBACK_TIMEOUT_SECS)
        return _MAX_HOOK_CALLBACK_TIMEOUT_SECS
    return timeout


def hook_unused_nowait(hook_name: str) -> bool:
    """Whether the plugins of the active home are loaded and none has this hook. It never waits: while a search runs, the
    answer is False."""
    from ferrmes_plugin_manager import get_plugin_manager

    manager = get_plugin_manager()
    if not manager.discovery_lock.acquire(blocking=False):
        return False
    try:
        return manager.discovered and not manager.has_hook(hook_name)
    finally:
        manager.discovery_lock.release()


def iter_hook_callbacks(hook_name: str) -> tuple:
    """The functions of a hook. It does not search for plugins."""
    from ferrmes_plugin_manager import get_plugin_manager

    return get_plugin_manager().iter_hook_callbacks(hook_name)
