"""Compares the modules of the library with its list of names, and prints each difference.

    names.py imports    each module of the list can be imported alone
    names.py missing    each missing name gives an error with its full name, also a function of a class
    names.py submodules a package has the modules that it has in Hermes, and no other ones
    names.py programs   a module that is a program in Hermes gives an error with its full name when Python starts it
    names.py fit        a module has exactly the names that the list says
"""

import __future__
import importlib
import os
import runpy
import sys
from collections.abc import Callable, Iterable
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from pathlib import Path

import ferrmes_library

FOLDER = Path(ferrmes_library.__file__).parent
MODULES = ferrmes_library.name_list()["modules"]
MOVED = ferrmes_library.name_list()["moved"]
# The answers of Hermes, see the first lines of the file.
LOADED = set(Path(__file__).parents[1].joinpath("loaded_modules.txt").read_text(encoding="utf-8").splitlines())
# The modules with copied code that Hermes also starts as programs.
PROGRAMS = ["hermes_cli.source_check", "pm.cli", "pm.environments", "tools.skills_sync"]
# Names that only a line in `__getattr__` of their module gives, and no table. All were asked in Hermes. The list is here,
# because `names.json` has them only when somebody wrote them into decisions.toml.
IN_GETATTR = """
agent.copilot_acp_client:hermes_subprocess_env agent.lsp:LSPService cron.plugin_api:CronSchedulerRegistrationError
hermes_cli.config:CORE_DECLARED_ENV_NAMES hermes_cli.secrets_cli:bw tools.mcp.auth.flows:DeviceOAuthMetadata
tools.skills_hub:AUDIT_LOG tools.skills_hub:HERMES_HOME tools.skills_hub:HUB_DIR tools.skills_hub:INDEX_CACHE_DIR
tools.skills_hub:LOCK_FILE tools.skills_hub:QUARANTINE_DIR tools.skills_hub:SKILLS_DIR tools.skills_hub:TAPS_FILE
"""
# Python and the script put these into each module.
OF_PYTHON = {"__annotate__", "__annotations__", "__builtins__", "__cached__", "__conditional_annotations__", "__dir__",
             "__doc__", "__file__", "__getattr__", "__loader__", "__name__", "__package__", "__path__", "__spec__"}


def has(module: str) -> set[str]:
    entry = MODULES[module]
    return {*entry.get("copied", "").split(), *entry.get("own", "").split()}


def file_of(module: str) -> Path | None:
    path = FOLDER.joinpath(*module.split("."))
    return next((file for file in (path / "__init__.py", path.with_suffix(".py")) if file.is_file()), None)


def alone(look: Callable[[str], str], module: str) -> str | None:
    """Looks at a module in a copy of this process, in which no other module of the library is loaded."""
    read, write = os.pipe()
    child = os.fork()
    if child == 0:
        os.close(read)
        try:
            text = look(module)
        except BaseException as error:  # the parent prints it
            text = f"{module}: {type(error).__name__}: {error}"
        os.write(write, text.encode()[:4000])
        os._exit(0)
    os.close(write)
    with open(read, encoding="utf-8") as pipe:
        text = pipe.read()
    _, status = os.waitpid(child, 0)
    return text or (f"{module}: the process ended with {status}" if status else None)


def all_alone(look: Callable[[str], str], modules: Iterable[str]) -> list[str]:
    with ProcessPoolExecutor() as pool:
        return [text for text in pool.map(partial(alone, look), modules, chunksize=20) if text]


def place(module: str) -> str:
    file = getattr(importlib.import_module(module), "__file__", None)
    return "" if file is None or Path(file).is_relative_to(FOLDER) else f"{module} is not from the library: {file}"


def imports() -> list[str]:
    return all_alone(place, [*MODULES, *MOVED])


def modules_in(package: str) -> str:
    """Before and after the import of a module, `from package import name` gives the same."""
    wrong, loaded = [], importlib.import_module(package)
    for full in MODULES:
        name = full.rpartition(".")[2]
        if full != f"{package}.{name}" or name in has(package):
            continue
        if name in MODULES[package].get("missing", "").split():
            importlib.import_module(full)
            if found(loaded, name):
                wrong.append(f"{full} stands for the missing name")
            continue
        if full in LOADED and getattr(loaded, name, None) is not sys.modules.get(full, "not loaded"):
            wrong.append(f"{full} is not there")
        if full not in LOADED and full not in sys.modules and hasattr(loaded, name):
            wrong.append(f"{full} is there without an import")
        if getattr(__import__(package, fromlist=[name]), name) is not importlib.import_module(full):
            wrong.append(f"`from {package} import {name}` does not give {full}")
    return "\n".join(wrong)


def all_names_of(package: str) -> str:
    """`dir(package)` and `from package import *` give the modules that are in the package in Hermes."""
    loaded, names = importlib.import_module(package), {}
    in_hermes = {full.rpartition(".")[2] for full in LOADED if full.rpartition(".")[0] == package} - has(package)
    missing = {*MODULES[package].get("missing", "").split()}
    in_hermes -= missing
    wrong = f"dir({package}) does not have {in_hermes - {*dir(loaded)}}\n" if in_hermes - {*dir(loaded)} else ""
    try:
        exec(f"from {package} import *", names)
    except ferrmes_library.MissingName as error:
        of_the_package = str(error).startswith(f"ferrmes does not have {package}.* of Hermes v1.0.8 yet.")
        is_right = of_the_package and any(name == "__all__" or not name.startswith("_") for name in missing)
        return wrong if is_right else f"{wrong}`from {package} import *`: {error}"
    given = {name for name in names if is_module(package, name)} - has(package)
    expected = {name for name in in_hermes if not name.startswith("_")} if "__all__" not in vars(loaded) else set()
    return wrong + (f"`from {package} import *`: {given ^ expected}" if given != expected else "")


def submodules() -> list[str]:
    packages = {module.rpartition(".")[0] for module in MODULES} - {""}
    return all_alone(modules_in, packages) + all_alone(all_names_of, packages)


def missing() -> list[str]:
    wrong = [f"{text} is in no list" for text in IN_GETATTR.split() if not known(*text.split(":"))]
    for module, entry in MODULES.items():
        loaded = importlib.import_module(module)
        names = entry.get("missing", "").split()
        # Python asks for `__all__` at `from module import *`. A module has it when all names in it are here.
        if "__all__" not in vars(loaded) and any(not name.startswith("_") for name in names):
            names.append("__all__")
        for name in names:
            full = f"{module}.{"*" if name == "__all__" else name}"
            try:
                getattr(loaded, name, None)
            except ferrmes_library.MissingName as error:
                if not str(error).startswith(f"ferrmes does not have {full} of Hermes v1.0.8 yet."):
                    wrong.append(f"{full}: the error does not have the full name: {error}")
            else:
                wrong.append(f"{full}: no error")
        for member in entry.get("missing_members", "").split():
            cls, _, name = member.partition(".")
            try:
                getattr(getattr(loaded, cls), name, None)
            except ferrmes_library.MissingName as error:
                if not str(error).startswith(f"ferrmes does not have {module}.{member} of Hermes v1.0.8 yet."):
                    wrong.append(f"{module}.{member}: the error does not have the full name: {error}")
            else:
                wrong.append(f"{module}.{member}: no error")
        if hasattr(loaded, "a_name_that_hermes_does_not_have"):  # another error than AttributeError stops the script
            wrong.append(f"{module}: a name that Hermes does not have gives no error")
    return wrong


def programs() -> list[str]:
    """Without the error, `python -m pm.cli` would end as if it had done its work."""
    wrong = []
    for module in [*PROGRAMS, *(module for module in MODULES if file_of(module) is None)]:
        try:
            runpy.run_module(module, run_name="__main__")
        except ImportError as error:
            # Python starts `__main__` of a package, and without one it gives an error of its own, as with Hermes.
            program = f"{module}.__main__" if f"{module}.__main__" in MODULES else module
            if f"ferrmes does not have the program {program} of Hermes v1.0.8 yet." not in str(error) \
                    and f"No module named {module}.__main__" not in str(error):
                wrong.append(f"{module}: {error}")
        else:
            wrong.append(f"{module}: no error")
    return wrong


def fit() -> list[str]:
    wrong = []
    for module in MODULES:
        loaded, listed = importlib.import_module(module), has(module)
        wrong += [f"{module}:{name} is in the list only" for name in sorted(listed) if not found(loaded, name)]
        if file_of(module) is None:
            continue
        inside = {name for name, value in vars(loaded).items()
                  if name not in OF_PYTHON and value is not __future__.annotations and not is_module(module, name)}
        wrong += [f"{module}:{name} is in the library only" for name in sorted(inside - listed)]
        members = {f"{cls.__name__}.{name}" for cls in vars(loaded).values()
                   if isinstance(cls, type) and cls.__module__ == module
                   for name, value in vars(cls).items() if isinstance(value, ferrmes_library.MissingMember)}
        if members != (listed := set(MODULES[module].get("missing_members", "").split())):
            wrong.append(f"{module}: only the list or only the library misses {sorted(members ^ listed)}")
    files = {str(file.relative_to(FOLDER)) for file in FOLDER.rglob("*.py")}
    private = set(ferrmes_library.name_list().get("ferrmes_files", ["ferrmes_library.py"]))
    for file in sorted(private):
        importlib.import_module(Path(file).stem)
    of_modules = {str(file.relative_to(FOLDER)) for file in map(file_of, MODULES) if file}
    return wrong + [f"{file} is not in the list" for file in sorted(files - of_modules - private)]


def found(module: object, name: str) -> bool:
    try:
        getattr(module, name)
    except (AttributeError, ferrmes_library.MissingName):
        return False
    return True


def known(module: str, name: str) -> bool:
    """`hasattr` says yes, or it gives the error for a missing name."""
    try:
        return hasattr(importlib.import_module(module), name)
    except ferrmes_library.MissingName:
        return True


def is_module(module: str, name: str) -> bool:
    """Python puts each loaded module into its package."""
    return f"{module}.{name}" in MODULES


if __name__ == "__main__":
    differences = {"imports": imports, "missing": missing, "submodules": submodules, "programs": programs,
                   "fit": fit}[sys.argv[1]]()
    print("\n".join(differences))
    sys.exit(1 if differences else 0)
