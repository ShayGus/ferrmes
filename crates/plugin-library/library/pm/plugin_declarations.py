# Copied from Hermes Agent v1.0.8, file pm/plugin_declarations.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Read plugin build declarations without importing CLI configuration or plugin code."""

from __future__ import annotations

from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
import tomllib


def native_manifest_file(plugin_dir: Path) -> Path | None:
    for path in (plugin_dir / "plugin.yaml", plugin_dir / "plugin.yml"):
        try:
            path.stat()
        except FileNotFoundError:
            continue
        except OSError as exc:
            raise ValueError(f"Could not inspect plugin manifest {path}: {exc}") from exc
        return path
    return None


# File text -> its parse, for the pyproject.toml and plugin manifest reads below. Every publication reads the manifest
# and pyproject of every member of every home, and core's pyproject once per member: a worker serving a whole
# default-plugins pass (pm.client.one_worker, one or two requests per home) re-parsed every home's unchanged files
# per request, which made the pass quadratic in the profile count. Keyed by the text read, so an edit (however
# fast or same-sized) is a miss; stdlib only, as PM's bootstrap reads these before the app's packages exist.
_PARSED_TOML: dict[str, dict] = {}
_PARSED_MANIFESTS: dict[str, object] = {}
_PARSED_MAX = 1024


def _parsed(cache: dict, text: str, parse):
    """A copy of ``parse(text)``, parsed once per distinct *text*."""
    import copy

    if text not in cache:
        if len(cache) >= _PARSED_MAX:
            cache.clear()
        cache[text] = parse(text)
    return copy.deepcopy(cache[text])


def read_native_manifest(path: Path) -> dict:
    import hermes_yaml as yaml

    try:
        data = _parsed(_PARSED_MANIFESTS, path.read_text(encoding="utf-8-sig"), yaml.safe_load)
    except (OSError, UnicodeError, yaml.YAMLError) as exc:
        raise ValueError(f"Could not read plugin manifest {path}: {exc}") from exc
    if data is None:
        return {}
    if not isinstance(data, dict):
        raise ValueError(f"Plugin manifest must be a mapping: {path}")
    return data


@dataclass(frozen=True)
class PythonDeclaration:
    files: tuple[Path, ...]
    pyproject: Path | None
    requirements: tuple[str, ...]
    manifest: dict
    requires_python: str | None = None
    # The pyproject itself installs something: the plugin as a package, or extras/dependency groups
    # (``uv sync --all-packages`` installs a member's default groups as well as its dependencies).
    pyproject_installs: bool = False

    @property
    def external(self) -> bool:
        return str(self.manifest.get("python_runtime") or "").strip().lower() == "external"

    @property
    def install_requirements(self) -> tuple[str, ...]:
        return () if self.external else applicable_requirements(self.requirements)

    @property
    def installs_packages(self) -> bool:
        """Admission would put packages into the shared environment: what dependency consent asks
        about and what makes the plugin a workspace member. ``dependencies = []`` installs nothing,
        so like no pyproject it asks no consent and stays out of the environment stamp, which hashes
        a member's whole tree (each enable or update would build a generation for nothing)."""
        return not self.external and (bool(self.install_requirements) or self.pyproject_installs)

    def python_error(self, version: str) -> str | None:
        """Why this member cannot join a workspace built for *version*; uv intersects every
        member's requires-python, so one excluding member fails the whole lock."""
        from packaging.specifiers import SpecifierSet

        if not self.installs_packages or not self.requires_python:
            return None
        if SpecifierSet(self.requires_python).contains(version, prereleases=True):
            return None
        return f"requires Python {self.requires_python}, but Hermes runs on Python {version}"

    def __post_init__(self) -> None:
        if not self.external:
            applicable_requirements(self.requirements)


def applicable_requirements(specs: tuple[str, ...] | list[str]) -> tuple[str, ...]:
    """Index requirements only; let uv evaluate markers for the target interpreter.

    The application checkout supplies Hermes itself. Installing it from an index
    would replace that checkout; direct URLs bypass the reviewed package source.
    Markers must survive snapshots built for a different Python or platform.
    """
    from packaging.requirements import Requirement
    from packaging.utils import canonicalize_name

    return tuple(spec for spec in specs
                 if not (req := Requirement(spec)).url and canonicalize_name(req.name) != "hermes-agent")


def read_python_declaration(plugin_dir: Path) -> PythonDeclaration:
    """One effective surface for consent, membership, builds and currency.

    A pyproject with a ``[project]`` table owns packaging. Tooling-only
    pyprojects (for example, a plugin's Ruff configuration) remain legacy
    manifest plugins and must not become uv workspace members. Both YAML
    suffixes and both dependency aliases have identical semantics. Reading
    never initializes a home, discovers code, or depends on the caller's CLI
    import state.
    """
    native = native_manifest_file(plugin_dir)
    files = [native] if native is not None else []
    manifest = read_native_manifest(native) if native is not None else {}
    if native is None:
        portable = plugin_dir / "plugin.json"
        try:
            portable.lstat()
        except FileNotFoundError:
            pass
        else:
            from hermes_cli.agent_plugins import read_agent_plugin_manifest

            manifest, _diagnostics = read_agent_plugin_manifest(plugin_dir)
            files.append(portable)
    project = plugin_dir / "pyproject.toml"
    try:
        text = project.read_text(encoding="utf-8-sig")
    except FileNotFoundError:
        text = None
    if text is not None:
        files.append(project)
        if "GENERATED by pm" not in text:
            document = _parsed(_PARSED_TOML, text, tomllib.loads)
            metadata = document.get("project")
            if isinstance(metadata, Mapping):
                specs = metadata.get("dependencies", [])
                if not isinstance(specs, list) or any(not isinstance(v, str) for v in specs):
                    raise ValueError(f"invalid project.dependencies: {project}")
                requires_python = metadata.get("requires-python")
                if requires_python is not None and not isinstance(requires_python, str):
                    raise ValueError(f"invalid project.requires-python: {project}")
                uv = document.get("tool", {}).get("uv", {})
                installs = ("build-system" in document or uv.get("package") is True
                            or any(metadata.get("optional-dependencies", {}).values())
                            or any(document.get("dependency-groups", {}).values())
                            or bool(uv.get("dev-dependencies")))
                return PythonDeclaration(tuple(files), project, tuple(specs), manifest, requires_python, installs)
    specs = []
    for key in ("pip_dependencies", "python_dependencies"):
        values = manifest.get(key, [])
        if not isinstance(values, list) or any(not isinstance(v, str) for v in values):
            raise ValueError(f"invalid {key}: {native}")
        specs.extend(values)
    return PythonDeclaration(tuple(files), None, tuple(dict.fromkeys(specs)), manifest)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
