# Adapted from Hermes Agent v1.0.8. Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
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
