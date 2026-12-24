"""Writes the packages that the package tool of Hermes knows, for `crates/pm`: `test-kit/venv/bin/python test-kit/pm_packages.py`.

The table has what a gateway asks about a package that is installed: what it needs, and where its program is. The
rules to download and to unpack one stay in the worker program of Hermes.
"""
import json
import sys
from pathlib import Path

KIT = Path(__file__).resolve().parent
sys.path.insert(0, str(KIT / "hermes"))

from pm import registry  # noqa: E402
from pm.package import StatePackage  # noqa: E402
from pm.store import ALL_TARGETS  # noqa: E402

ENTRY = Path("/entry")


def program(package, target):
    """The path of the program in the folder of the package. A search in the folder is a list of names."""
    if package.name == "chromium":
        windows = target.startswith("win32")
        return ["chrome.exe"] if windows else ["chrome", "chromium", "Google Chrome for Testing", "Chromium"]
    path = package.binary(ENTRY, target)
    return None if path is None else str(path.relative_to(ENTRY))


def facts(package):
    module = type(package).__module__
    return {
        "name": package.name,
        "deps": list(package.deps),
        "class": None if module == "pm.packages" else [module, type(package).__qualname__],
        "is_state": isinstance(package, StatePackage),
        "is_internal": package.internal,
        "is_on_path": package.on_path,
        "programs": {target: found for target in ALL_TARGETS if (found := program(package, target))},
        "missing": {target: why for target in ALL_TARGETS if (why := package.missing_reason(target))},
        "glibc": {target: list(version) for target, version in package.minimum_glibc.items()},
    }


packages = [facts(package) for package in registry._builtins_loaded().values()]
place = KIT.parent / "crates/pm/src/packages.json"
place.write_text(json.dumps(packages, indent=1) + "\n")
print(f"{len(packages)} packages in {place}")
