"""Compares the library with the saved answers of Hermes.

    cases.py ANSWERS    prints each difference, and ends with 1 when there is one

`values` in the file has a checksum of each copied name as it is after the import: the value of a variable, the
parameters of a function, the members of a class. `calls` has calls of functions with the answers of Hermes. Each call
runs in a process of its own with an empty home, so that no call sees what another one left behind. A call with
`two_profiles` runs three times in one process: for the profile in HERMES_HOME, for a second profile, and for the first
one again. One Python serves all profiles, and what it remembers for one must not come back for the other.
`test-kit/plugin_oracle.py` asks Hermes itself with the code in this file.
"""

import annotationlib
import asyncio
import contextlib
import contextvars
import dataclasses
import enum
import hashlib
import importlib
import inspect
import io
import json
import mimetypes
import multiprocessing
import os
import platform
import re
import shutil
import signal
import sys
import tempfile
import time
import types
from collections.abc import Callable, Iterable
from concurrent.futures import ProcessPoolExecutor
from functools import cache
from pathlib import Path, PurePath


class NotPlain(Exception):
    """The value cannot be written as JSON and read again."""


def encode(value: object, strict: bool = True) -> object:
    """A value as JSON. Without `strict`, an object of another type becomes the name of its type."""
    match value:
        case None | bool() | str() if type(value) in (type(None), bool, str):
            return value
        case int() | float() if type(value) in (int, float):
            return value if value == value and abs(value) != float("inf") else {"float": repr(value)}
        case list() if type(value) is list:
            return [encode(item, strict) for item in value]
        case enum.Enum():
            return {"enum": type_name(type(value)), "name": value.name}
        case tuple() if type(value) is tuple:
            return {"tuple": [encode(item, strict) for item in value]}
        case dict() if type(value) is dict:
            return {"dict": [[encode(key, strict), encode(item, strict)] for key, item in value.items()]}
        case set() | frozenset() if type(value) in (set, frozenset):
            items = sorted((encode(item, strict) for item in value), key=json.dumps)
            return {type(value).__name__: items}
        case bytes() if type(value) is bytes:
            return {"bytes": value.hex()}
        case PurePath():
            return {"path": str(value)}
        case types.SimpleNamespace():
            return {"namespace": {key: encode(item, strict) for key, item in vars(value).items()}}
    if dataclasses.is_dataclass(value) and not isinstance(value, type):
        fields = {field.name: encode(getattr(value, field.name, None), strict) for field in dataclasses.fields(value)}
        return {"class": type_name(type(value)), "fields": fields}
    if strict:
        raise NotPlain(type(value))
    if isinstance(value, re.Pattern):
        return {"pattern": encode(value.pattern), "flags": value.flags}
    if isinstance(value, type | types.FunctionType):
        return {"name": type_name(value)}
    if isinstance(value, BaseException):
        return {"error": type_name(type(value)), "text": str(value)}
    if isinstance(value, tuple | list | dict | str | int) and type(value).__str__ is not object.__str__:
        return {"type": type_name(type(value)), "text": str(value)}
    return {"type": type_name(type(value))}


def type_name(kind: type | types.FunctionType) -> str:
    return f"{kind.__module__}:{kind.__qualname__}"


def decode(data: object) -> object:
    match data:
        case list():
            return [decode(item) for item in data]
        case {"float": text}:
            return float(text)
        case {"enum": kind, "name": name}:
            return getattr(find(kind), name)
        case {"tuple": items}:
            return tuple(decode(item) for item in items)
        case {"dict": items}:
            return {decode(key): decode(item) for key, item in items}
        case {"set": items}:
            return {decode(item) for item in items}
        case {"frozenset": items}:
            return frozenset(decode(item) for item in items)
        case {"bytes": text}:
            return bytes.fromhex(text)
        case {"path": text}:
            return Path(text)
        case {"namespace": fields}:
            return types.SimpleNamespace(**{key: decode(item) for key, item in fields.items()})
        case {"class": kind, "fields": fields}:
            made = find(kind)
            names = {field.name for field in dataclasses.fields(made) if field.init}
            return made(**{key: decode(item) for key, item in fields.items() if key in names})
    return data


def find(name: str) -> object:
    module, _, inner = name.partition(":")
    value = importlib.import_module(module)
    for part in inner.split(".") if inner else ():
        value = getattr(value, part)
    return value


# Python adds these to a class. They hold line numbers, addresses, and the names that its functions give to `self`.
MADE_BY_PYTHON = {"__annotate_func__", "__annotations_cache__", "__dict__", "__firstlineno__", "__static_attributes__",
                  "__weakref__"}


# The address of an object, as Python and Pydantic write it.
ADDRESS = re.compile(r" at 0x[0-9a-f]+|(?<=\w:)\d{8,}(?=\")")


@cache
def missing_members() -> frozenset[str]:
    """The functions of copied classes that the library does not have yet. Neither side compares them."""
    names = json.loads((Path(__file__).parents[1] / "library/names.json").read_text(encoding="utf-8"))["modules"]
    return frozenset(f"{module}:{member}" for module, entry in names.items()
                     for member in entry.get("missing_members", "").split())


def describe(value: object) -> object:
    """What a module holds under a name, as JSON."""
    if isinstance(value, types.FunctionType):
        return {"function": type_name(value), "parameters": parameters(value), "text": value.__doc__}
    if isinstance(value, type):
        members = {}
        for name, member in sorted(dict(vars(value)).items()):
            if name in MADE_BY_PYTHON or f"{type_name(value)}.{name}" in missing_members():
                continue
            inner = getattr(member, "__func__", member)
            inner = getattr(inner, "fget", inner)
            members[name] = parameters(inner) if isinstance(inner, types.FunctionType) else encode(member, False)
        return {"class": type_name(value), "above": [type_name(kind) for kind in value.__mro__], "members": members}
    return encode(value, False)


def parameters(function: types.FunctionType) -> str:
    text = str(inspect.signature(function, annotation_format=annotationlib.Format.STRING))
    return ADDRESS.sub("", text)


def checksum(name: str) -> str:
    text = without_folders(json.dumps(describe(find(name)), sort_keys=True))
    return hashlib.sha256(ADDRESS.sub("", text).encode()).hexdigest()[:16]


def answer(case: dict) -> dict:
    """What the function gives back, raises, prints and changes in its arguments."""
    function = find(case["name"])
    positional, named = decode(case["args"]), decode({"dict": case["named"]})
    before = json.dumps([encode(positional, False), encode(named, False)])
    printed, result = io.StringIO(), {}
    with contextlib.redirect_stdout(printed), contextlib.redirect_stderr(io.StringIO()):
        try:
            value = function(*positional, **named)
            if inspect.iscoroutine(value):
                value = asyncio.run(value)
            elif inspect.isgenerator(value):
                value = {"generator": list(value)}
            result["answer"] = encode(value, False)
        except Exception as error:  # the error is the answer
            result["raised"], result["text"] = type_name(type(error)), str(error)
    after = json.dumps([encode(positional, False), encode(named, False)])
    if after != before:
        result["changed"] = json.loads(after)
    if printed.getvalue():
        result["printed"] = printed.getvalue()
    return result


SECONDS = 60


class Fence:
    """Stops a call that leaves its home: the network, another program, or a file that is not in the home or in the
    folders of Python."""

    WRITES = os.O_WRONLY | os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_APPEND
    CHANGES = ("os.chmod", "os.chown", "os.link", "os.mkdir", "os.remove", "os.rename", "os.rmdir", "os.symlink",
               "os.truncate", "os.utime")
    LISTS = ("os.listdir", "os.scandir", "os.chdir", "glob.glob", "sqlite3.connect")
    OTHER = re.compile(r"socket\.(?!__new__)|subprocess|os\.(exec|fork|forkpty|kill|killpg|posix_spawn|spawn|startfile|"
                       r"system)|pty\.|ctypes\.dlopen|syslog|webbrowser|urllib|ftplib|smtplib|imaplib|telnetlib")

    def __init__(self, home: Path):
        self.home = str(home)
        self.readable = tuple({self.home, sys.prefix, sys.base_prefix, *(path for path in sys.path if path)})
        self.left: list[str] = []
        self.written: set[str] = set()

    def __call__(self, event: str, args: tuple) -> None:
        if event == "open":
            path, _, flags = args
            if isinstance(path, int):
                return
            if flags & self.WRITES:
                self.check(event, path, (self.home,))
                self.written.add(os.path.basename(os.fsdecode(path)))
            else:
                self.check(event, path, self.readable)
        elif event in self.CHANGES:
            for path in args[: 2 if event in ("os.link", "os.rename", "os.symlink") else 1]:
                self.check(event, path, (self.home,))
                self.written.add(os.path.basename(os.fsdecode(path)))
        elif event in self.LISTS:
            self.check(event, args[0] if args[0] is not None else ".", self.readable)
        elif self.OTHER.match(event):
            self.stop(event)

    def check(self, event: str, path: object, folders: tuple[str, ...]) -> None:
        if isinstance(path, int) or path == ":memory:":
            return
        full = os.path.abspath(os.fsdecode(path))
        if not any(full == folder or full.startswith(folder + os.sep) for folder in folders):
            self.stop(f"{event} {full}")

    def stop(self, what: str) -> None:
        self.left.append(what)
        raise PermissionError(f"the call leaves its home: {what}")


def answers_in_two_profiles(case: dict, home: Path, set_home: Callable[[str], object]) -> dict:
    answers = []
    for profile in (None, home / "profiles" / "second", None):
        context = contextvars.copy_context()
        if profile is not None:
            context.run(set_home, str(profile))
        answers.append(context.run(answer, case))
    return {"answers": answers}


def fill(home: Path, word: str) -> None:
    """Writes files into the home of a profile, each with the word in it."""
    files = {
        ".env": f"FIRST_NAME={word}\nHERMES_TIMEZONE=Etc/GMT+{len(word)}\n",
        "active_profile": word,
        "auth.json": {"version": 1, "active_provider": word, "providers": {"nous": {"name": word}},
                      "suppressed_sources": {"nous": [word]}},
        "channel_aliases.json": {"telegram": {word: "1"}},
        "channel_directory.json": {"platforms": {"telegram": [{"id": "1", "name": word, "type": "dm"}]}},
        "config.yaml": f"timezone: Etc/GMT+{len(word)}\nmodel:\n  default: {word}\n",
        "context_length_cache.yaml": f"context_lengths:\n  {word}@http://localhost: {len(word)}000\n",
        "cron/suggestions.json": {"suggestions": [{"id": word, "title": word, "status": "pending"}]},
        "gateway_state.json": {"gateway_state": word},
        "install_id": word,
        "memories/MEMORY.md": word,
        "models_dev_cache.json": {word: {"id": word, "models": {}}},
        "pets/boba/pet.json": {"id": "boba", "displayName": word},
        "plugins/a/plugin.yaml": f"name: a\ndescription: {word}\n",
        "shell-hooks-allowlist.json": {"approvals": [{"event": "pre_tool_call", "command": word}]},
        "skills/.curator_ledger.jsonl": json.dumps({"id": word, "action": "create", "skill": word}) + "\n",
        "skills/.usage.json": {"a": {"use_count": len(word), "created_by": word}},
        f"skills/{word}/SKILL.md": f"---\nname: {word}\ndescription: {word}\n---\n",
        "state/rich_sent_index.json": {"1:1": {"t": word, "ts": 1}},
    }
    for name, content in files.items():
        path = home / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content if isinstance(content, str) else json.dumps(content), encoding="utf-8")


def fenced_answer(case: dict, home: Path, set_home: Callable[[str], object]) -> dict:
    """`set_home` names the home of the profile that the call is for."""
    fence = Fence(home)
    two_profiles = case.get("two_profiles")
    if two_profiles:
        fill(home, "first")
        fill(home / "profiles" / "second", "second")
    signal.alarm(SECONDS)
    sys.addaudithook(fence)
    result = answers_in_two_profiles(case, home, set_home) if two_profiles else answer(case)
    if fence.left:
        result["left"] = fence.left[0]
    if wrong := fence.written & ONLY_RUST:
        result["wrote"] = sorted(wrong)
    return result


# The library never writes these files. Only Rust does.
ONLY_RUST = {"auth.json", "gateway.pid", "gateway_state.json"}


def in_new_process(home: Path, work) -> list:
    """Runs `work(tell)` in a copy of this process with an empty home, and returns what it told. The home has the name
    HOME there."""
    shutil.rmtree(home, ignore_errors=True)
    home.mkdir()
    read, write = os.pipe()
    child = os.fork()
    if child == 0:
        os.close(read)
        set_surroundings(home)  # the import of a module can change them
        os.chdir(home)
        os.dup2(os.open(os.devnull, os.O_RDONLY), 0)
        try:
            work(lambda data: os.write(write, json.dumps(data).encode() + b"\n"))
        finally:
            os._exit(0)
    os.close(write)
    with open(read, encoding="utf-8") as pipe:
        told = pipe.read()
    os.waitpid(child, 0)
    return [json.loads(line) for line in without_folders(told).splitlines()]


def without_folders(text: str) -> str:
    """The home and the folder of the modules have another place on each computer."""
    modules = Path(find("hermes_constants").__file__).parent
    return text.replace(os.environ["HOME"], "HOME").replace(str(modules), "MODULES")


def set_surroundings(home: Path) -> None:
    """Makes the surroundings of a call the same on each computer."""
    os.environ.clear()
    os.environ.update(HOME=str(home), HERMES_HOME=str(home), PATH=str(home / "bin"), TMPDIR=str(home), TZ="UTC",
                      LANG="C.UTF-8", USER="user")
    time.tzset()
    os.umask(0o022)
    tempfile.tempdir = "/tmp"  # Python has read TMPDIR before
    os.uname = lambda: os.uname_result(("Linux", "a-computer", "1.2.3", "#1", "x86_64"))
    mimetypes.knownfiles = []  # these are files of the computer


def import_all(names: Iterable[str]) -> None:
    """Some functions import a package when they run, and that import can leave the home. So each process has all modules
    before its first call, and an answer does not depend on the number of processes."""
    for module in sorted({name.partition(":")[0] for name in names}):
        importlib.import_module(module)
    importlib.import_module("urllib3")  # truststore imports it in a call, and it opens a socket to look for IPv6


def processes() -> int:
    """Each process holds all modules, so more of them need much memory."""
    return min(os.cpu_count() or 1, 8)


def differences(part: dict) -> list[dict]:
    """The names and the calls with another answer than Hermes."""
    import ferrmes_library
    from ferrmes_library import HOME

    def library_answer(call: dict) -> dict:
        """Code of Hermes often catches each error. So the error for a missing name counts also when nobody sees it."""
        asked, missing_name = [], ferrmes_library.missing_name
        ferrmes_library.missing_name = lambda *name: asked.append(":".join(name)) or missing_name(*name)
        result = fenced_answer(call, home, HOME.set)
        return {**result, "asked": asked} if asked else result

    found = []
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder).resolve() / "home"
        home.mkdir()
        set_surroundings(home)
        # A plugin can be the first to import a module, in a call for any profile.
        no_profile = HOME.set("/the/profile/of/the/first/import")
        import_all(part["all"])
        found += [{"name": name, "library": describe(find(name))} for name, saved in part["values"].items()
                  if checksum(name) != saved]
        HOME.reset(no_profile)
        for call in part["calls"]:
            answers = in_new_process(home, lambda tell, call=call: tell(library_answer(call)))
            if json.dumps(answers) != json.dumps([call["answer"]]):  # as values, 0, 0.0 and False are equal
                found.append({**call, "library": answers})
    return found


def main() -> int:
    saved = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    if platform.python_version() != saved["python"]:
        sys.exit(f"Python {saved["python"]} gave the answers, and this is {platform.python_version()}. Names and texts of "
                 "Python itself are different then.")
    count = processes()
    names = list(saved["values"].items())
    parts = [{"all": list(saved["values"]), "values": dict(names[index::count]), "calls": saved["calls"][index::count]}
             for index in range(count)]
    with ProcessPoolExecutor(count, mp_context=multiprocessing.get_context("fork")) as pool:
        found = [difference for part in pool.map(differences, parts) for difference in part]
    for difference in found:
        print(json.dumps(difference))
    print(f"{len(names)} names, {len(saved['calls'])} calls, {len(found)} differences")
    return 1 if found else 0


if __name__ == "__main__":
    import ferrmes_library  # it makes the errors for the names that the library does not have

    sys.exit(main())
