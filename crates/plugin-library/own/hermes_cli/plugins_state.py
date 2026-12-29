# The function is from Hermes Agent v1.0.8, with small changes. Copyright (c) 2025 Nous Research. MIT License: see
# HERMES-LICENSE.
def save_plugin_setting(plugin_id, segments, value):
    """Atomically write one value under ``plugins.entries.<plugin_id>.settings``.

    THE writer for plugin settings: managed-install and administrator-managed-key refusals, the cross-process lock and the
    fail-closed raw read are enforced once. ``segments`` must already be validated by :func:`_plugin_relative_segments`.

    Hermes: hermes_cli/plugins_state.py, and `save_config` of hermes_cli/config.py for this one call. The steps of
    `save_config` that this call cannot reach are not here: a worker with frozen settings, a save after a failed or an empty
    read, the first `_config_version`, the copy of a file that gets smaller, and the count for the metrics of Hermes.
    """
    from hermes_cli import managed_scope
    from hermes_cli.config import (
        _CONFIG_LOCK, _LAST_EXPANDED_CONFIG_BY_PATH, DEFAULT_CONFIG, _canonicalize_config, _commented_sections_for_save,
        _explicit_config_paths, _preserve_env_ref_templates, _secure_file, _strip_default_values,
        _strip_managed_keys_for_save, atomic_config_replace, ensure_hermes_home, get_config_path, is_managed,
        read_user_config_raw, require_readable_config_before_write)
    from hermes_cli.config_backend import path_write_lock
    from hermes_cli.config_worker_save import merge_partial_save
    from hermes_cli.plugins_state import _locked_plugin_state, _nested_plugin_mapping

    if is_managed():
        raise PermissionError("Plugin settings cannot be changed in a managed install")
    full_path = ("plugins", "entries", plugin_id, "settings", *segments)
    dotted_path = ".".join(full_path)
    if managed_scope.is_key_managed(dotted_path):
        raise PermissionError(f"Plugin setting {dotted_path!r} is administrator-managed")
    config = _nested_plugin_mapping(full_path[:4], _nested_plugin_mapping(segments, value))
    config_path = get_config_path()
    # The lock covers merge-read plus atomic save so sibling plugin writes (threads or processes) cannot race between the
    # two steps. The second lock of the file is the one that each writer of config.yaml in Hermes takes.
    with _locked_plugin_state(config_path), _CONFIG_LOCK:
        # Fail closed on malformed YAML, with the error of the parser. The strict read below has an error of its own.
        read_user_config_raw()
        with path_write_lock(config_path, "config"):
            config = _strip_managed_keys_for_save(config)
            ensure_hermes_home()
            raw = require_readable_config_before_write(config_path)
            if raw:
                config = merge_partial_save(raw, config)
            normalized = expanded = _canonicalize_config(config)
            if raw:
                normalized = _preserve_env_ref_templates(
                    normalized, _canonicalize_config(raw), _LAST_EXPANDED_CONFIG_BY_PATH.get(str(config_path)))
            normalized = _strip_default_values(
                normalized, DEFAULT_CONFIG, preserve_keys=_explicit_config_paths(raw) | {full_path})
            atomic_config_replace(
                config_path, normalized, extra_content_on_create=_commented_sections_for_save(normalized))
            _secure_file(config_path)
            _LAST_EXPANDED_CONFIG_BY_PATH[str(config_path)] = expanded
