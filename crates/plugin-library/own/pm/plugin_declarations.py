# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
def _resolve_base_closure(*, project_root=None, base_site_packages=None, target_env):
    from pathlib import Path

    from pm.environments import base_venv, site_packages
    from pm.paths import install_root
    from pm.plugin_declarations import (
        CoreBaseClosure, _intersect_closure_with_site, _read_site_packages_distributions, read_core_base_closure,
    )

    if base_site_packages is None:
        root = Path(project_root) if project_root is not None else install_root()
        base_site_packages = site_packages(base_venv(root))
        if project_root is None or not (root / "uv.lock").is_file():
            # The sealed program folder already contains only ferrmes's pinned requirements.
            project_root = None
    versions = _read_site_packages_distributions(Path(base_site_packages))
    if versions is None:
        return None
    if project_root is None:
        return CoreBaseClosure(versions=versions, extras=frozenset(), extra_targets={})
    closure = read_core_base_closure(project_root, target_env=target_env)
    return _intersect_closure_with_site(closure, versions) if closure is not None else None


def _core_declared_extras(project_root=None):
    from pathlib import Path
    import tomllib

    from pm.paths import install_root
    from pm.plugin_declarations import _normalize_extra

    root = Path(project_root) if project_root is not None else install_root()
    try:
        doc = tomllib.loads((root / "pyproject.toml").read_text(encoding="utf-8-sig"))
    except FileNotFoundError:
        # ferrmes has a fixed program folder, with no selectable extras.
        return frozenset()
    except (OSError, tomllib.TOMLDecodeError):
        return None
    optional = doc.get("project", {}).get("optional-dependencies", {})
    return frozenset(map(_normalize_extra, optional)) if isinstance(optional, dict) else None


def _check_requires_python(declaration, *, env, project_root, allow_marker_skip, target_env):
    from packaging.specifiers import InvalidSpecifier, SpecifierSet

    if not declaration.requires_python or not declaration.installs_packages:
        return None
    version = env.get("python_full_version") or env.get("python_version")
    if not version:
        return f"cannot verify requires-python {declaration.requires_python!r} without a target Python version"
    try:
        specifier = SpecifierSet(declaration.requires_python)
    except InvalidSpecifier:
        return f"invalid requires-python {declaration.requires_python!r}"
    if not specifier.contains(version, prereleases=True):
        return f"requires-python {declaration.requires_python!r} excludes Python {version}"
    return None
