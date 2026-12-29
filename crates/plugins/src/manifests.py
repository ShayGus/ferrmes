# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""What the loader reads about a plugin before its code runs. `loader.py` and `manifest.rs` call it.

`ferrmes_library` has to be imported before.
"""

import importlib.metadata
import importlib.util
import logging
from collections.abc import Mapping
from pathlib import Path

from hermes_cli.agent_plugins import _HERMES_EXTENSION, read_agent_plugin_manifest
from hermes_cli.plugin_capabilities import VALID_CAPABILITY_IDS, parse_declared_capabilities
from hermes_cli.plugins_loader import _dist_installed, hermes_fit_error, missing_python_dependencies
from hermes_cli.plugins_manifest import (
    PluginManifest, _config_schema_entries, _detect_kind_from_source, _display_author, _portable_data_namespace,
    manifest_config_keys, tree_key, validate_config_schema)
from hermes_cli.plugins_state import _plugin_settings_entry
from ferrmes_dependency_runtime import adopt, selected_site

logger = logging.getLogger("hermes_cli.plugins")

ENTRY_POINTS_GROUP = "hermes_agent.plugins"
ENTRY_POINT_CAPABILITIES_GROUP = "hermes_agent.plugin_capabilities"
SOURCE_LIMIT = 8192


def manifest_key(manifest: PluginManifest) -> str:
    """Hermes: hermes_cli/plugins_manifest.py. YAML can give a key that is no text."""
    return manifest.key or manifest.name


def read_package(file: Path, folder: Path, source: str, category: str) -> PluginManifest | None:
    """Reads a `plugin.json`. Hermes: scan_directory in hermes_cli/plugins_discovery.py."""
    try:
        return _portable_plugin_manifest(folder, source, category)
    except Exception as exc:
        logger.warning("Failed to parse %s: %s", file, exc)
        return None


def _portable_plugin_manifest(child: Path, source: str, prefix: str) -> PluginManifest:
    """Hermes: hermes_cli/plugins_manifest.py."""
    data, diagnostics = read_agent_plugin_manifest(child)
    for diagnostic in diagnostics:
        logger.warning("Agent Plugin '%s': %s", child, diagnostic.message)
    key = tree_key(prefix, child.name, data["name"])
    extension = data.get("extensions", {}).get(_HERMES_EXTENSION, {})
    return PluginManifest(
        name=data["name"], version=data.get("version", ""), description=data.get("description", ""),
        author=_display_author(data.get("author", "")), source=source, path=str(child), key=key,
        portable=True, data_namespace=_portable_data_namespace(key),
        config_schema=_config_schema_entries(key, extension.get("config_schema")),
        config_keys=manifest_config_keys(extension, key),
    )


def entry_points(folders: list[PluginManifest]) -> list[PluginManifest]:
    """The installed packages that have a plugin. A plugin in a folder wins over a package with the same key.

    Hermes: hermes_cli/plugins_discovery.py and _discover_and_load_inner in hermes_cli/plugins.py.
    """
    keys = {manifest_key(manifest) for manifest in folders}
    manifests: list[PluginManifest] = []
    try:
        eps = importlib.metadata.entry_points()
        group_eps = list(eps.select(group=ENTRY_POINTS_GROUP))
        capability_eps = list(eps.select(group=ENTRY_POINT_CAPABILITIES_GROUP))
    except Exception as exc:
        logger.debug("Entry-point scan failed: %s", exc)
        return manifests
    for ep in group_eps:
        try:
            declared = {d.name for d in capability_eps if d.value == ep.value}
            capabilities = [c for c in VALID_CAPABILITY_IDS if f"{ep.name}.{c}" in declared]
            metadata = getattr(ep.dist, "metadata", None)
            manifests.append(PluginManifest(
                name=ep.name, version=str(getattr(ep.dist, "version", "") or ""),
                description=str(metadata.get("Summary", "") or "") if metadata is not None else "",
                source="entrypoint", path=ep.value, key=ep.name,
                kind=_classify_entrypoint_value_kind(ep.value),
                capabilities=parse_declared_capabilities(capabilities, ep.name),
            ))
        except Exception as exc:
            logger.debug("Entry-point manifest for %r skipped: %s", getattr(ep, "name", "?"), exc)
    return [manifest for manifest in manifests if manifest_key(manifest) not in keys]


def _classify_entrypoint_value_kind(value: str) -> str:
    """The kind that the source of a package shows. Nothing of the package runs. Hermes: hermes_cli/plugins_discovery.py."""
    try:
        origin = _resolve_module_origin(value.split(":", 1)[0].strip())
        return _detect_kind_from_source(_read_source_from_origin(origin)) or "standalone"
    except Exception:
        return "standalone"


def _read_source_from_origin(origin: str | None) -> str:
    """Hermes: hermes_cli/plugins_manifest.py."""
    if origin and origin.endswith((".pyc", ".pyo")):
        origin = importlib.util.source_from_cache(origin)
    if not origin or not origin.endswith(".py"):
        return ""
    return Path(origin).read_text(encoding="utf-8-sig", errors="replace")[:SOURCE_LIMIT]


def _resolve_module_origin(module_name: str) -> str | None:
    """Return a module's source path WITHOUT importing it, or ``None``. ``find_spec`` on a dotted name imports
    the parent package, so only the top-level name uses it; remaining segments are walked through
    ``submodule_search_locations`` by hand. Namespace/zipped/extension modules return ``None``.

    Hermes: hermes_cli/plugins_manifest.py.
    """
    parts = [p for p in module_name.split(".") if p]
    if not parts:
        return None
    spec = importlib.util.find_spec(parts[0])
    if spec is None or not spec.origin:
        return None
    if len(parts) == 1:
        return spec.origin
    search_paths = spec.submodule_search_locations
    if not search_paths:
        return None
    for i, part in enumerate(parts[1:], start=2):
        found_origin = next_paths = None
        for base in map(Path, search_paths):
            pkg_init, mod_file = base / part / "__init__.py", base / (part + ".py")
            if pkg_init.is_file():
                found_origin, next_paths = str(pkg_init), [base / part]
                break
            if mod_file.is_file():
                found_origin = str(mod_file)
                break
        if found_origin is None:
            return None
        if i == len(parts) or next_paths is None:
            return found_origin
        search_paths = next_paths
    return None


def winners(manifests: list[PluginManifest]) -> list[int]:
    """The places of the manifests that count, in the order of Hermes: resolve_manifest_winners in
    hermes_cli/plugins_discovery.py."""
    places: dict[str, int] = {}
    for index, manifest in enumerate(manifests):
        key = manifest_key(manifest)
        shadowed = manifests[places[key]] if key in places else None
        if shadowed is not None and shadowed.source == "bundled" and manifest.source in {"user", "project"}:
            own_dir, bundled_dir = Path(manifest.path).name, Path(shadowed.path).name
            if own_dir != bundled_dir:
                logger.warning(
                    "Ignoring %s plugin at %s: its manifest name '%s' is a bundled plugin's key but the "
                    "directory is named '%s'; rename the directory to '%s' to override the bundled plugin",
                    manifest.source, manifest.path, key, own_dir, bundled_dir,
                )
                continue
            logger.info("Plugin '%s' at %s (%s) shadows the bundled copy at %s", key, manifest.path,
                        manifest.source, shadowed.path)
        places[key] = index
    return list(places.values())


def fit_error(manifest: PluginManifest) -> str | None:
    """Why the plugin does not accept this version of Hermes. Hermes: hermes_cli/plugins_loader.py."""
    return hermes_fit_error(manifest)


def check(manifest: PluginManifest, entries: object) -> None:
    """Warns about packages that are missing and settings that do not fit. The plugin loads all the same.

    `entries` is `plugins.entries` of the settings.
    """
    _warn_python_dependencies(manifest)
    _validate_plugin_config_schema(manifest, {"plugins": {"entries": entries}})


def _warn_python_dependencies(manifest: PluginManifest) -> None:
    """Hermes: hermes_cli/plugins_loader.py."""
    missing = missing_python_dependencies(manifest)
    if not missing:
        return
    key = manifest_key(manifest)
    if _installed_in_selection(missing) and _adopt_published():
        missing = missing_python_dependencies(manifest)
        if not missing:
            logger.info("Plugin %s: loaded its Python dependencies from the dependency environment "
                        "published after this process started.", key)
            return
    if _installed_in_selection(missing):
        logger.warning(
            "Plugin %s's Python dependencies were installed after this process started: %s. "
            "A running process never switches dependency environments; restart Hermes "
            "(hermes gateway restart for the gateway) to load them.", key, ", ".join(missing),
        )
    else:
        logger.warning(
            "Plugin %s declares Python dependencies that are not "
            "installed: %s. For an enabled plugin, install it again with "
            "hermes plugins install --force, then restart Hermes. "
            "Discovery does not install dependencies.", key, ", ".join(missing),
        )


def _installed_in_selection(missing):
    try:
        selected = selected_site()
        return selected is not None and all(_dist_installed(req, [str(selected)]) for req in missing)
    except (OSError, RuntimeError, ValueError):
        return False


def _adopt_published():
    try:
        return adopt()
    except (OSError, RuntimeError, ValueError):
        logger.debug("dependency generation adoption failed", exc_info=True)
        return False


def _validate_plugin_config_schema(manifest: PluginManifest, config: dict) -> None:
    """Hermes: hermes_cli/plugins_loader.py."""
    if not manifest.config_schema:
        return
    plugin_id = manifest_key(manifest)
    settings: Mapping = {}
    try:
        entry = _plugin_settings_entry(config, plugin_id) or {}
        raw = entry.get("settings")
        if not isinstance(raw, Mapping):
            raw = entry.get("config")
        settings = raw if isinstance(raw, Mapping) else {}
    except Exception:
        settings = {}
    for warning in validate_config_schema(plugin_id, manifest.config_schema, settings):
        logger.warning("Plugin %s config: %s", plugin_id, warning)
