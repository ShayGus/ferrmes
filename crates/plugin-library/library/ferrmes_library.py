"""The part of the library that is not from Hermes: the errors for names that are not here.

Import this module first. Then Python finds each module of Hermes v1.0.8: a copied one, or an empty one in which each
name gives an error. A module with an old name that Hermes still accepts is found too.

`names.json` says for each name of Hermes: copied, own version of ferrmes, or missing.
"""

import importlib
import importlib.abc
import importlib.machinery
import json
import sys
from contextvars import ContextVar, copy_context
from functools import cache
from pathlib import Path
from types import ModuleType

# The home of the profile that the running call serves, as a full path. One Python serves all profiles, so ferrmes sets it
# before each call into a plugin. As in Hermes, it follows the tasks of Python, a new thread starts without it, and
# without it, or with an empty text, the home is the one in HERMES_HOME.
HOME: ContextVar[str | None] = ContextVar("ferrmes_home", default=None)


class MissingName(ImportError):
    """Hermes v1.0.8 has this name, and the library does not have it yet.

    It is no AttributeError, because `hasattr` and `getattr` with a default value hide those.
    """

    def __init__(self, name: str, reason: str = ""):
        super().__init__(f"ferrmes does not have {name} of Hermes v1.0.8 yet.{reason and f" {reason}"}", name=name)


@cache
def name_list() -> dict:
    return json.loads((Path(__file__).parent / "names.json").read_text(encoding="utf-8"))


@cache
def names_of(module: str, kind: str) -> frozenset[str]:
    return frozenset(name_list()["modules"].get(module, {}).get(kind, "").split())


def missing_name(module: str, name: str) -> MissingName:
    match name_list()["waits_for"].get(f"{module}:{name}"):
        case None:
            reason = ""
        case waits_for if waits_for == f"{module}:{name}":
            reason = "It needs a version of its own for ferrmes."
        case waits_for:
            reason = f"It waits for {waits_for}."
    return MissingName(f"{module}.{"*" if name == "__all__" else name}", reason)


class MissingMember:
    """Stands in a class for a function that the library does not have yet. A plugin can still write its own version."""

    def __set_name__(self, owner: type, name: str) -> None:
        self.module, self.name = owner.__module__, f"{owner.__qualname__}.{name}"

    def __get__(self, instance: object, owner: type | None = None) -> None:
        raise missing_name(self.module, self.name)


class Package(ModuleType):
    """A package that takes a function from a module with the same name, and the function is missing. Python puts each
    loaded module into its package. There it would stand for the function."""

    def __setattr__(self, name: str, value: object) -> None:
        if name not in names_of(self.__name__, "missing") or value is not sys.modules.get(f"{self.__name__}.{name}"):
            super().__setattr__(name, value)


def watch(module: str) -> None:
    """Makes each name of Hermes that the module does not have give an error with its full name."""
    namespace = sys.modules[module].__dict__
    of_hermes = namespace.get("__getattr__")

    def __getattr__(name: str) -> object:
        missing = names_of(module, "missing")
        # Python asks for `__all__` to import all names. A part of them would look like all of them.
        if name in missing or (name == "__all__" and any(not other.startswith("_") for other in missing)):
            raise missing_name(module, name)
        # In Hermes, the package or the gateway has imported these modules before.
        submodules = names_of(module, "submodules")
        if name in submodules:
            return importlib.import_module(f"{module}.{name}")
        if name == "__all__":  # when it gives an AttributeError, Python takes the names that are in the package
            for submodule in sorted(submodules):
                importlib.import_module(f"{module}.{submodule}")
        if of_hermes is not None:
            return of_hermes(name)
        raise AttributeError(f"module {module!r} has no attribute {name!r}")

    def __dir__() -> list[str]:
        kinds = "copied", "own", "missing", "submodules"
        return sorted(set(namespace).union(*(names_of(module, kind) for kind in kinds)))

    namespace |= {"__getattr__": __getattr__, "__dir__": __dir__}
    if any(f"{module}.{name}" in name_list()["modules"] for name in names_of(module, "missing")):
        sys.modules[module].__class__ = Package


class EmptyModules(importlib.abc.MetaPathFinder, importlib.abc.Loader):
    """Finds the modules of Hermes of which nothing is copied."""

    def find_spec(self, fullname: str, path: object = None, target: object = None) -> importlib.machinery.ModuleSpec | None:
        modules = name_list()["modules"]
        if fullname not in modules:
            return None
        is_package = any(name.startswith(f"{fullname}.") for name in modules)
        return importlib.machinery.ModuleSpec(fullname, self, is_package=is_package)

    def create_module(self, spec: importlib.machinery.ModuleSpec) -> None:
        return None

    def exec_module(self, module: ModuleType) -> None:
        watch(module.__name__)

    def get_code(self, fullname: str) -> None:
        """Python asks for it to start a module as a program, as in `python -m hermes_cli.main`."""
        raise MissingName(f"the program {fullname}")


class WithoutProfile(importlib.machinery.SourceFileLoader):
    """Runs a module without the home of a profile, also when a plugin imports it first. `gateway.platforms.base` makes
    folder names from the home at its import, and Hermes imports it when the gateway starts."""

    def exec_module(self, module: ModuleType) -> None:
        context = copy_context()
        context.run(HOME.set, None)
        context.run(super().exec_module, module)


def find_in_library(folder: str) -> importlib.machinery.FileFinder:
    if not Path(folder).is_relative_to(Path(__file__).parent):
        raise ImportError(f"{folder} is not in the library")
    return importlib.machinery.FileFinder(folder, (WithoutProfile, importlib.machinery.SOURCE_SUFFIXES))


sys.path_hooks.insert(0, find_in_library)
sys.path_importer_cache.clear()
sys.meta_path.append(EmptyModules())

from hermes_agent.compat import install  # it is a module of the library

install()
