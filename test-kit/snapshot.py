#!/usr/bin/env python3
"""Writes what the modules of the gateway hold after their import: classes, functions with their parameters, and values.

usage: snapshot.py [--check]

The store of ferrmes (`crates/objects`) starts from this file in place of an import. It is JSON in
`crates/objects/src/hermes.json`:

- `modules`: for each module its names. A name of another module is there too, as in Python.
- `classes`: `bases` in the order in which Python looks for a method, `fields` of a dataclass with their default,
  `members` of an enumeration, and `names`: the methods and values of the class itself.
- `functions`: `params` as `[name, kind, default]`, and `is`: what the function is, such as `async` or `scope`.
- `objects`: everything that can change or that is only equal to itself, such as a dictionary or a lock. Two names of
  one dictionary have the same number.

A value has the format of `wire.py`, and: `{"$obj": 5}` is an object of the list, `{"$fn": name}` a function,
`{"$class": name}` a class, `{"$module": name}` a module. In `objects`: `{"make": name, "args": [...]}` is the result of
this call, and `{"class": name, "fields": {...}}` is an object of a class of Hermes.

A function that another function made has `<locals>` in its name, and many functions can have that name. So its value has
`cells` too: the values that it keeps of the function around it. The name of a `lambda` ends with its line, such as
`gateway.config_loader:<lambda>:108`, and the second one of the line has `:2` after it. The name of a setter ends with
`.setter`. The name of a function that answers a request of the terminal server has the request in it, such as
`tui_gateway.methods_tools:_.system.battery`. A function of `tui_gateway` has the module of its file: `tui_gateway.server`
has copies of the functions of the other modules.

The script imports all modules two times, with another home and another environment. What is different then depends on
the computer. A path in the home begins with `$HERMES_HOME` or `$HOME`, one of Hermes itself with `$HERMES`, and for another value the file has
`{"$changes": place}`: Rust has to make it itself.
"""
import argparse
import asyncio
import collections
import concurrent.futures
import contextlib
import contextvars
import copy
import dataclasses
import datetime
import enum
import functools
import importlib.machinery
import importlib.util
import inspect
import ipaddress
import itertools
import json
import logging
import os
import queue
import re
import subprocess
import sys
import tempfile
import threading
import types
import typing
import weakref
from annotationlib import Format
from pathlib import Path, PurePath

import pieces
import port

KIT = Path(__file__).resolve().parent
HERMES, PYTHON, TARGET = (KIT / "hermes").resolve(), KIT / "venv/bin/python", KIT.parent / "crates/objects/src/hermes.json"
FOLDERS = ("gateway", "tui_gateway", "plugins/platforms")
HELPERS = (KIT / "lists/helpers.txt").read_text().split()  # the modules that the gateway shares with the agent, see `helpers`
# The same for modules of which Rust has only the functions that the gateway uses, written with `port.py --asked`.
ASKED = frozenset((KIT / "lists/asked_helpers.txt").read_text().split())
# Modules of libraries that `port.py` writes in Rust too, because classes of Hermes come from their classes. No Rust library
# writes a changed settings file with the same spaces, quotes and comments as `ruamel.yaml`.
YAML = ("anchor comments compat composer constructor docinfo dumper emitter error events loader main mergevalue nodes parser "
        "reader representer resolver scalarbool scalarfloat scalarint scalarstring scanner serializer tag timestamp tokens util")
LIBRARY = ("logging", "logging.handlers", "queue", "ruamel.yaml", *(f"ruamel.yaml.{name}" for name in YAML.split()))
sys.modules["_ruamel_yaml"] = None  # the store has no parser in C
from ruamel.yaml.util import LazyEval  # noqa: E402
# What a call of a function gives at once, when it is not the result.
WAYS = (("async", inspect.iscoroutinefunction), ("steps", inspect.isgeneratorfunction), ("async steps", inspect.isasyncgenfunction))
KINDS = {inspect.Parameter.POSITIONAL_ONLY: "/", inspect.Parameter.POSITIONAL_OR_KEYWORD: "", inspect.Parameter.VAR_POSITIONAL: "*",
         inspect.Parameter.KEYWORD_ONLY: "=", inspect.Parameter.VAR_KEYWORD: "**"}
PLAIN = (type(None), bool, int, float, str)
# Single objects of Python that Rust has with this name.
NAMED = {"os:environ": os.environ, "sys:stdout": sys.stdout, "dataclasses:MISSING": dataclasses.MISSING, "builtins:Ellipsis": ...,
         "datetime:timezone.utc": datetime.timezone.utc}


@functools.cache
def helpers():
    """The modules of `HELPERS` that Rust has with all their functions. Until then a module stays in the Python program with
    its values, because the store would not find its other functions."""
    done = pieces.in_rust() | port.NOT_HERE

    def is_done(module):
        path = Path(importlib.util.find_spec(module).origin)
        return done.issuperset(f"{module}:{name}" for name in pieces.functions(path))

    return ASKED.union(filter(is_done, [*HELPERS, *LIBRARY]))


def modules():
    for folder in FOLDERS:
        for path in sorted((HERMES / folder).rglob("*.py")):
            yield path.relative_to(HERMES).as_posix().removesuffix(".py").removesuffix("/__init__").replace("/", ".")
    yield from sorted(helpers())


class Fresh:
    """The helpers keep what they found out, such as the version of the program. The store must begin without it, as a new
    process does. So this remembers the names of each helper module just after it loaded, and puts them back."""

    # Other modules put themselves into these while they load.
    STAYS = {("agent.onboarding_record", "_ended_listeners"), ("persistence.sqlite._backend", "_CAPABILITY_OVERRIDES"),
             ("persistence.sqlite._backend", "_REPOSITORY_FACTORIES"), ("persistence.sqlite._holder", "_token_delta_applier")}

    def __init__(self):
        self.modules = {}
        load = importlib.machinery.SourceFileLoader.exec_module

        def exec_module(loader, module):
            load(loader, module)
            if module.__name__ in HELPERS:
                self.modules[module.__name__] = {
                    name: (value, copy.copy(value)) for name, value in vars(module).items()
                    if not name.startswith("__") and isinstance(value, (*PLAIN, dict, list, set, tuple, collections.deque))}

        importlib.machinery.SourceFileLoader.exec_module = exec_module

    def put_back(self):
        for name, values in self.modules.items():
            for key, (value, first) in values.items():
                if (name, key) in self.STAYS or not hasattr(module := sys.modules[name], key):
                    continue
                if isinstance(value, (dict, list, set, collections.deque)) and value != first:
                    value.clear()
                    (value.update if isinstance(value, (dict, set)) else value.extend)(first)
                if getattr(module, key) is not value:
                    setattr(module, key, value)


def is_ours(name):
    return ((name or "").startswith(("gateway.", "tui_gateway.", "plugins.platforms."))
            or name in ("gateway", "tui_gateway") or name in helpers())


@functools.cache
def is_hermes(name):
    if name in LIBRARY:
        return True
    file = getattr(sys.modules.get(name), "__file__", None)
    return bool(file) and Path(file).is_relative_to(HERMES) or name in helpers()  # `argparse` is one of them


@functools.cache
def lambdas(file):
    """The code of each `lambda` in the file, from the first one to the last one."""
    def inside(code):
        for part in code.co_consts:
            if isinstance(part, types.CodeType):
                if part.co_name == "<lambda>":
                    yield part
                yield from inside(part)

    return list(inside(compile(Path(file).read_text(), file, "exec", dont_inherit=True)))


# Objects of a library that have a name there.
KNOWN = [(dataclasses.MISSING, "dataclasses:MISSING"), (datetime.UTC, "datetime:UTC"), (..., "builtins:Ellipsis"),
         (sys.stdout, "sys:stdout")]


class Snapshot:
    def __init__(self):
        self.modules, self.classes, self.functions, self.objects = {}, {}, {}, []
        self.numbers, self.kept = {}, []  # the number of each object, and the objects, so that Python does not use an id again
        self.requests = {}  # a function that answers a request of the terminal server, and the name of the request
        self.unknown = collections.Counter()

    @staticmethod
    def name(thing):
        return f"{thing.__module__}:{thing.__qualname__}"

    def value(self, value):
        if type(value) is LazyEval:  # a pattern of `ruamel.yaml` that is only made when somebody needs it
            value = value.lazy_self()
        kind = type(value)
        if isinstance(value, enum.Enum):
            self.cls(kind)
            return {"$enum": self.name(kind), "v": self.value(value.value)}
        if kind in PLAIN:
            if kind is float and value in (float("inf"), float("-inf")) or value != value:
                return {"$float": repr(value)}
            return {"$int": str(value)} if kind is int and not -(1 << 63) <= value < 1 << 64 else value
        if kind is bytes:
            return {"$hex": value.hex()}
        if kind is tuple:
            return {"$tuple": [self.value(item) for item in value]}
        if isinstance(value, PurePath):
            return {"$path": str(value)}
        if kind is re.Pattern:
            pattern = value.pattern if isinstance(value.pattern, str) else {"$hex": value.pattern.hex()}
            return {"$re": pattern, "flags": value.flags}
        for known, name in KNOWN:
            if value is known:
                return {"$name": name}
        if isinstance(value, types.ModuleType):
            return {"$module": value.__name__}
        if isinstance(value, type):
            self.cls(value)
            return {"$class": self.name(value)}
        if isinstance(value, (types.FunctionType, functools._lru_cache_wrapper)):
            return self.function(value)
        if isinstance(value, (types.BuiltinFunctionType, types.MethodDescriptorType, types.WrapperDescriptorType)):
            owner = getattr(value, "__self__", None)
            if owner is None or isinstance(owner, types.ModuleType):
                return {"$fn": f"{getattr(value, '__module__', None) or 'builtins'}:{value.__qualname__}"}
            if isinstance(owner, type):
                return {"$fn": f"{owner.__module__}:{value.__qualname__}"}
            return {"$method": value.__name__, "of": self.value(owner)}
        if kind is types.MethodType:
            return {"$method": value.__func__.__name__, "of": self.value(value.__self__)}
        for name, known in NAMED.items():
            if value is known:
                return {"$name": name}
        if isinstance(value, types.UnionType):
            return {"$type": str(value), "args": [self.value(item) for item in value.__args__]}
        if isinstance(value, typing._SpecialGenericAlias):  # `typing.Mapping` without its types, for `isinstance`
            return self.value(value.__origin__)
        if getattr(value, "__module__", None) == "typing" or kind.__module__ == "typing" or isinstance(value, types.GenericAlias):
            return {"$type": str(value)}
        return {"$obj": self.object(value)}

    def object(self, value):
        if id(value) in self.numbers:
            return self.numbers[id(value)]
        number = self.numbers[id(value)] = len(self.objects)
        self.kept.append(value)
        self.objects.append(None)
        self.objects[number] = self.content(value)
        return number

    def content(self, value):
        kind = type(value)
        items = lambda: [self.value(item) for item in list(value)]
        pairs = lambda: [[self.value(key), self.value(item)] for key, item in list(value.items())]
        if kind is list:
            return {"list": items()}
        if kind in (set, frozenset):
            return {"set": sorted(items(), key=json.dumps), "frozen": kind is frozenset}
        if kind in (dict, types.MappingProxyType):
            return {"dict": pairs()}
        if kind is collections.OrderedDict:
            return {"make": "collections:OrderedDict", "args": [], "dict": pairs()}
        if kind is collections.defaultdict:
            return {"make": "collections:defaultdict", "args": [self.value(value.default_factory)], "dict": pairs()}
        if kind is collections.deque:
            return {"make": "collections:deque", "args": [None, value.maxlen], "list": items()}
        if kind is datetime.timedelta:
            return {"make": "datetime:timedelta", "args": [value.days, value.seconds, value.microseconds]}
        if kind is datetime.datetime:
            return {"make": "datetime:datetime.fromisoformat", "args": [value.isoformat()]}
        if kind is datetime.timezone:
            return {"make": "datetime:timezone", "args": [self.value(value.utcoffset(None))]}
        if kind is json.JSONDecoder:
            return {"make": "json:JSONDecoder", "args": []}
        if kind is contextvars.ContextVar:
            named = {}
            with contextlib.suppress(LookupError):  # `get(other)` would not give the default of the variable
                named["default"] = self.value(contextvars.Context().run(value.get))
            return {"make": "contextvars:ContextVar", "args": [value.name], "named": named}
        if kind is object:
            return {"make": "builtins:object", "args": []}
        if kind is functools.partial:
            return {"make": "functools:partial", "args": [self.value(value.func), *map(self.value, value.args)],
                    "named": {key: self.value(item) for key, item in value.keywords.items()}}
        if kind in (threading.Semaphore, threading.BoundedSemaphore):
            return {"make": self.name(kind), "args": [value._value]}
        if kind is queue.Queue:
            return {"make": "queue:Queue", "args": [value.maxsize]}
        if kind in (weakref.WeakKeyDictionary, weakref.WeakValueDictionary, weakref.WeakSet):
            return {"make": self.name(kind).replace("_weakrefset", "weakref"), "args": []}
        if isinstance(value, itertools.count):
            return {"make": "itertools:count", "args": [int(re.search(r"\d+", repr(value))[0])]}
        if isinstance(value, concurrent.futures.ThreadPoolExecutor):
            return {"make": "concurrent.futures:ThreadPoolExecutor", "args": [value._max_workers, value._thread_name_prefix]}
        if kind is collections.Counter:
            return {"make": "collections:Counter", "args": [], "dict": pairs()}
        if kind in (ipaddress.IPv4Network, ipaddress.IPv6Network):
            return {"make": "ipaddress:ip_network", "args": [str(value)]}
        if kind.__module__ == "_struct":
            return {"make": "struct:Struct", "args": [value.format]}
        if self.name(kind) == "httpx:Limits":
            return {"make": "httpx:Limits", "args": [], "named": self.fields(value)}
        if kind is types.SimpleNamespace:
            return {"make": "types:SimpleNamespace", "args": [], "fields": self.fields(value)}
        if kind.__module__ in ("_thread", "threading", "asyncio.locks", "_contextvars", "queue", "asyncio.queues", "_queue"):
            name = {"lock": "threading:Lock", "RLock": "threading:RLock", "_thread._local": "threading:local", "_local": "threading:local"}
            fallback = self.name(kind).replace("asyncio.locks", "asyncio").replace("asyncio.queues", "asyncio").replace("_queue:", "queue:")
            return {"make": name.get(kind.__name__, fallback), "args": []}
        if isinstance(value, tuple) and hasattr(value, "_fields"):
            self.cls(kind)
            return {"class": self.name(kind), "fields": {name: self.value(getattr(value, name)) for name in value._fields}}
        self.cls(kind)
        if not is_hermes(kind.__module__):
            self.unknown[self.name(kind)] += 1
            return {"class": self.name(kind)}
        content = {"class": self.name(kind), "fields": self.fields(value)}
        if isinstance(value, dict):
            content["dict"] = pairs()
        elif isinstance(value, (list, collections.deque)):
            content["list"] = items()
        return content

    def fields(self, value):
        names = dict(getattr(value, "__dict__", {}))
        for cls in type(value).__mro__:
            slots = cls.__dict__.get("__slots__", ())
            for slot in (slots,) if isinstance(slots, str) else slots:
                if slot not in ("__dict__", "__weakref__") and not slot.startswith("__") and hasattr(value, slot):
                    names[slot] = getattr(value, slot)
        return {name: self.value(item) for name, item in names.items()}

    def name_of(self, function):
        """The name of a function in the file, see the text at the top."""
        name, code = self.name(function), getattr(function, "__code__", None)
        if not code:
            return name
        if function.__module__ == "tui_gateway.server" and Path(code.co_filename).is_relative_to(HERMES):
            file = Path(code.co_filename).relative_to(HERMES).with_suffix("")
            name = f"{'.'.join(file.parts)}:{function.__qualname__}"
        if function in self.requests:
            return f"{name.partition(':')[0]}:_.{self.requests[function]}"
        if code.co_name == "<lambda>" and is_ours(function.__module__):
            line = [other for other in lambdas(code.co_filename) if other.co_firstlineno == code.co_firstlineno]
            place = line.index(code) + 1
            name += f":{code.co_firstlineno}" + (f":{place}" if place > 1 else "")
        return name

    def function(self, function, end=""):
        """A function. A decorator of Hermes gives another function: then `is` has the name of each one around it."""
        inner = inspect.unwrap(function)
        name = (self.name_of(inner) if hasattr(inner, "__qualname__") else str(inner)) + end
        value = {"$fn": name}
        if not is_ours(inner.__module__) or not isinstance(inner, types.FunctionType):
            return value
        cells = {key: cell for key, cell in zip(inner.__code__.co_freevars, inner.__closure__ or ()) if key != "__class__"}
        if cells and "<locals>" in name:
            value["cells"] = {key: self.cell(cell) for key, cell in cells.items()}
            cells = {}
        if name in self.functions:
            return value
        entry = self.functions[name] = {}
        kinds = [word for word, test in WAYS if test(inner)]
        around = function
        while around is not inner:
            code = getattr(around, "__code__", None)
            if isinstance(around, functools._lru_cache_wrapper):
                kinds.append("cache")
            elif code and code.co_filename.endswith("contextlib.py"):
                kinds.append("scope")
            elif code:
                kinds.append(f"in {self.around(around)}")
            around = around.__wrapped__
        entry["is"] = kinds
        entry["params"] = [[p.name, KINDS[p.kind]] + ([] if p.default is p.empty else [self.value(p.default)])
                           for p in inspect.signature(inner, follow_wrapped=False, annotation_format=Format.FORWARDREF).parameters.values()]
        if cells:
            entry["around"] = {key: self.cell(cell) for key, cell in cells.items()}
        return value

    def find_requests(self):
        """Most functions that answer a request have the name `_`, so the name of the request tells them apart. A decorator
        can have made functions around it."""
        def find(function, request):
            if function.__name__ in ("_", "body"):
                self.requests[function] = request
                return
            for cell in function.__closure__ or ():
                if isinstance(cell.cell_contents, types.FunctionType):
                    find(cell.cell_contents, request)

        for request, function in sys.modules["tui_gateway.server"]._methods.items():
            find(function, request)

    def around(self, function):
        """The function that a decorator of Hermes puts around another one. Its first parameter is the one inside."""
        code = function.__code__
        name = f"{function.__globals__['__name__']}:{code.co_qualname}"
        if name not in self.functions and is_hermes(name.partition(":")[0]):
            kinds = [word for word, test in WAYS if test(function)]
            cells = dict(zip(code.co_freevars, function.__closure__))
            inside = next(key for key, cell in cells.items() if cell.cell_contents is function.__wrapped__)
            own = inspect.signature(function, follow_wrapped=False).parameters.values()
            self.functions[name] = {"is": kinds, "params": [[inside, "/"], *([p.name, KINDS[p.kind]] + (
                [] if p.default is p.empty else [self.value(p.default)]) for p in own)]}
        return name

    def cell(self, cell):
        try:
            return self.value(cell.cell_contents)
        except ValueError:
            return None

    def cls(self, cls):
        name = self.name(cls)
        if name in self.classes or cls.__module__ in ("builtins",):
            return
        entry = self.classes[name] = {"bases": [self.name(base) for base in cls.__mro__[1:-1]]}
        for base in cls.__mro__[1:-1]:
            if is_hermes(base.__module__):
                self.cls(base)
        if dataclasses.is_dataclass(cls):
            options = cls.__dataclass_params__
            entry["record"] = {"frozen": options.frozen, "eq": options.eq, "order": options.order}
            if "__dataclass_fields__" not in vars(cls):
                entry["record"]["of_base"] = True
            fields = []
            for field in cls.__dataclass_fields__.values():
                line = {"name": field.name, "type": self.value(field.type)}
                if field._field_type is dataclasses._FIELD_CLASSVAR:
                    continue
                if field._field_type is dataclasses._FIELD_INITVAR:
                    line["only init"] = True
                if field.default is not dataclasses.MISSING:
                    line["default"] = self.value(field.default)
                if field.default_factory is not dataclasses.MISSING:
                    line["make"] = self.value(field.default_factory)
                line |= {word: False for word, is_on in (("init", field.init), ("repr", field.repr), ("compare", field.compare)) if not is_on}
                if field.kw_only is True:
                    line["named"] = True
                fields.append(line)
            entry["fields"] = fields
        if issubclass(cls, enum.Enum):
            entry["members"] = [[key, self.value(member.value)] for key, member in cls.__members__.items()]
        if issubclass(cls, tuple) and hasattr(cls, "_fields"):
            entry["tuple"] = list(cls._fields)
            entry["defaults"] = {key: self.value(item) for key, item in cls._field_defaults.items()}
        if not is_hermes(cls.__module__) or any(base.__module__ == "pydantic.main" for base in cls.__mro__):
            return
        names = entry["names"] = {}
        for key, value in list(vars(cls).items()):
            if key in ("__module__", "__dict__", "__weakref__", "__doc__", "__annotations__", "__annotate_func__", "__annotations_cache__",
                       "__firstlineno__", "__static_attributes__", "__qualname__", "__slots__", "__parameters__", "__orig_bases__",
                       "__abstractmethods__", "_abc_impl", "__dataclass_fields__", "__dataclass_params__", "__match_args__",
                       "__classdictcell__", "__conditional_annotations__"):
                continue
            if issubclass(cls, enum.Enum) and key not in ("_member_map_", "_value2member_map_") and (
                    isinstance(value, enum.Enum) or key.startswith("_") and not isinstance(value, (types.FunctionType, classmethod, staticmethod, property))):
                continue
            if isinstance(value, (types.MemberDescriptorType, types.GetSetDescriptorType)) or type(value).__name__ == "_tuplegetter":
                continue
            if isinstance(value, types.FunctionType) and inspect.unwrap(value).__code__.co_filename.startswith("<"):
                continue  # `dataclass` wrote it
            names[key] = self.of_class(value)

    def of_class(self, value):
        for kind, word in ((staticmethod, "static"), (classmethod, "class")):
            if isinstance(value, kind):
                return {"is": word, "fn": self.value(value.__func__)}
        if isinstance(value, property):
            entry = {"is": "property", "fn": self.value(value.fget)}
            if value.fset:
                end = ".setter" if self.name_of(value.fset) == self.name_of(value.fget) else ""
                entry["set"] = self.function(value.fset, end)
            return entry
        if isinstance(value, functools.cached_property):
            return {"is": "cached", "fn": self.value(value.func)}
        if isinstance(value, (types.FunctionType, functools._lru_cache_wrapper)):
            return {"is": "method", "fn": self.value(value)}
        return {"is": "value", "value": self.value(value)}

    def take(self):
        broken, fresh = {}, Fresh()
        for name in modules():
            try:
                importlib.import_module(name)
            except (Exception, SystemExit) as error:
                broken[name] = repr(error)
        # `persistence.sqlite` makes its names, and loads all parts of the storage, when somebody asks for one of them.
        for name in modules():
            module = sys.modules.get(name)
            if hasattr(module, "__getattr__"):
                for word in getattr(module, "__all__", ()):
                    getattr(module, word)
        self.find_requests()
        fresh.put_back()
        # The log as a new process has it.
        logging.disable(logging.NOTSET)
        logging._handlerList.clear()
        # The modules load in another order in each run.
        for table in (loggers := logging.Logger.manager.loggerDict, *(node.loggerMap for node in loggers.values()
                                                                      if isinstance(node, logging.PlaceHolder))):
            rows = sorted(table.items(), key=lambda row: getattr(row[0], "name", row[0]))
            table.clear()
            table.update(rows)
        for name in modules():
            if module := sys.modules.get(name):
                self.modules[name] = {key: self.value(value) for key, value in list(vars(module).items())
                                      if (not key.startswith("__") or key == "__getattr__") and key not in ("annotations", "_startTime")
                                      and not (isinstance(value, types.ModuleType) and value.__name__ == f"{name}.{key}"
                                               and name not in LIBRARY)}
        return {"modules": self.modules, "classes": self.classes, "functions": self.functions, "objects": self.objects,
                "broken": broken, "unknown": self.unknown}


def run(folder, user):
    home = Path(folder) / user
    home.mkdir()
    # The path of a program is another one in each run, so Rust looks for it.
    programs = {"ada": "/usr/bin:/bin", "bob": "/bin:/usr/bin"}[user]
    environment = {"PATH": programs, "HOME": str(home), "HERMES_HOME": str(home / ".hermes"), "USER": user, "LANG": "C.UTF-8",
                   "PYTHONHASHSEED": "0", "PYTHONDONTWRITEBYTECODE": "1", "TMPDIR": str(home)}
    code = f"import sys; sys.argv = ['hermes']; sys.path.insert(0, {str(KIT)!r}); import snapshot; snapshot.write()"
    subprocess.run([PYTHON, "-c", code], env=environment, cwd=home, check=True)
    return json.loads((home / "snapshot.json").read_text())


def write():
    logging.disable()
    Path("snapshot.json").write_text(json.dumps(Snapshot().take()))
    os._exit(0)  # without the work that some modules do at the end


def joined(one, other, path, changes):
    """The first value, with a mark in each place where the second one is different."""
    if type(one) is not type(other):
        changes.append(path)
        return {"$changes": path}
    if isinstance(one, dict) and one.keys() == other.keys() and (one == other or "$hex" not in one):
        return {key: joined(value, other[key], f"{path}/{key}", changes) for key, value in one.items()}
    if isinstance(one, list) and len(one) == len(other):
        return [joined(a, b, f"{path}/{number}", changes) for number, (a, b) in enumerate(zip(one, other))]
    if isinstance(one, str) and one == other:
        return re.sub(rf"^{re.escape(str(HERMES))}(?=/|$)", "$HERMES", one)
    if one != other:
        for folder, word in ((".hermes", "$HERMES_HOME"), ("", "$HOME")):
            if isinstance(one, str) and (text := in_home(one, "ada", folder, word)) == in_home(other, "bob", folder, word):
                return text
        changes.append(path)
        return {"$changes": path}
    return one


def in_home(text, user, folder, word):
    """A path in the home of the run, with the name of its variable. It counts as a value that is the same."""
    return re.sub(rf"^/\S*/{user}(?=/|$)" + (rf"/{re.escape(folder)}" if folder else ""), word, text)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="only say whether the file is up to date")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory() as folder:
        one, other = run(folder, "ada"), run(folder, "bob")
    if len(one["objects"]) != len(other["objects"]):
        modules = [name for name in one["modules"] if len(str(one["modules"][name])) != len(str(other["modules"].get(name)))]
        sys.exit(f"The two runs have different objects. Begin to look here: {modules[:5]}, {one['broken']}, {other['broken']}")
    changes = []
    content = joined(one, other, "", changes)
    for name, error in content.pop("broken").items():
        print(f"{name} does not load: {error}")
    print("objects of other libraries:", content.pop("unknown"))
    print(f"{len(changes)} values depend on the computer:", *changes, sep="\n  ")
    text = json.dumps(content, ensure_ascii=False, separators=(",", ":")) + "\n"
    if options.check:
        sys.exit(TARGET.read_text() != text)
    TARGET.write_text(text)
    print({key: len(value) for key, value in content.items()}, f"{len(text):,} bytes")


if __name__ == "__main__":
    main()
