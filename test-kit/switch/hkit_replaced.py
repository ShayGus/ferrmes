"""Finds out whether a test put something else in the place of a part of a Hermes function.

Rust does the whole work of a function that has `alone` in the table (see `Rule::alone`). It does not see that a test
replaced a function or a constant that the original code uses. Then the original code must run.
"""
import asyncio
import datetime
import dis
import hmac
import inspect
import logging
import os
import pathlib
import shutil
import signal
import socket
import subprocess
import sys
import threading
import time
import types

from hkit_source import ROOT, source_path

NOTHING = object()
CHANGES = {dis.opmap["STORE_GLOBAL"], dis.opmap["DELETE_GLOBAL"]}
SETUP = (ROOT + "tests/_fixtures/", ROOT + "tests/home_io_guard.py")
known = {}  # the content of each module and class before a test could change it
originals = {}  # for each function that Rust has, its own code
prepared = {}  # for each function: the result of `parts_of`
state = set()  # each (module, name) that Hermes itself changes


def remember(owner):
    """`owner` is a module or a class. For Hermes, this is at the end of the import."""
    if owner in known:
        return
    known[owner] = dict(vars(owner))
    if not is_hermes(owner):
        return
    for value in known[owner].values():
        if isinstance(value, type) and value.__module__ == owner.__name__:
            remember(value)
        elif isinstance(value, types.FunctionType) and value.__module__ == owner.__name__:
            state.update((owner, step.argval) for code in codes(code_of(value))
                         if not CHANGES.isdisjoint(code.co_code[::2])  # `dis` is slow, and few functions have one
                         for step in dis.get_instructions(code) if step.opcode in CHANGES)


def is_hermes(owner):
    module = sys.modules.get(owner.__module__) if isinstance(owner, type) else owner
    return source_path(getattr(module, "__file__", None) or "").startswith(ROOT)


def code_of(function):
    return originals.get(function, function.__code__)


def codes(code):
    yield code
    for constant in code.co_consts:
        if isinstance(constant, types.CodeType):
            yield from codes(constant)


def parts(function):
    """The result of `parts_of`, which is new when a module came."""
    if function not in prepared or not prepared[function][1].isdisjoint(sys.modules):
        prepared[function] = parts_of(function)
    return prepared[function][0]


def parts_of(function):
    """Everything that the function uses, with its first value, and the modules that it can still import."""
    found, seen, missing, open_functions = {}, set(), set(), [function]
    while open_functions:
        function = open_functions.pop()
        if function in seen:
            continue
        seen.add(function)
        if (module := sys.modules.get(function.__module__)) is None:
            continue  # a test took the module away
        names = {name for code in codes(code_of(function)) for name in code.co_names}
        owners = [module, pathlib.Path]  # a function can get a path and use it without the name of the class
        if "." in function.__qualname__:
            owner = getattr(module, function.__qualname__.partition(".")[0], None)
            owners += [owner] if isinstance(owner, type) else []
        for name in names:
            if name in sys.modules:
                owners.append(sys.modules[name])
            elif "." in name:
                missing.add(name)
            elif isinstance(value := vars(module).get(name), types.ModuleType):
                owners.append(value)
        for owner in owners:
            remember(owner)
            for name in names & known[owner].keys():
                if (owner, name) in state:
                    continue
                value = found[owner, name] = known[owner][name]
                if isinstance(value, type) and value not in owners:
                    owners.append(value)
                value = inspect.unwrap(value) if callable(value) else value
                functions = vars(value).values() if isinstance(value, type) else [value]
                for each in functions:
                    each = getattr(each, "fget", None) or getattr(each, "__func__", each)
                    each = inspect.unwrap(each) if callable(each) else each
                    if isinstance(each, types.FunctionType) and source_path(each.__code__.co_filename).startswith(ROOT) \
                            or each in originals_or_none(each):
                        open_functions.append(each)
    return found, missing


def originals_or_none(value):
    return originals if isinstance(value, types.FunctionType) else ()


def is_replaced(function, needs):
    """`needs` are the things that Python looks up for each call, so Rust gets the new ones."""
    return any((now := vars(owner).get(name, NOTHING)) is not value and not is_from_the_setup(now)
               and f"{owner.__name__}:{name}" not in needs for (owner, name), value in parts(function).items())


def is_from_the_setup(value):
    """Whether all tests have it, for example a guard for the computer. The output streams are those of pytest."""
    code = getattr(value, "__code__", None)
    path = source_path(code.co_filename) if code else ""
    return value in (sys.stdout, sys.stderr) or path.startswith(SETUP) or path.endswith("/conftest.py")


for owner in (asyncio, datetime, hmac, logging, os, os.path, pathlib, pathlib.Path, shutil, signal, socket, subprocess,
              sys, threading, time):
    remember(owner)
