#!/usr/bin/env python3
"""Writes the things that Telegram sends and the methods of a bot, from `python-telegram-bot`, the library of Hermes.

usage: test-kit/venv/bin/python test-kit/telegram_types.py

Each line of `crates/telegram/src/types.tsv` is one class: its name, the class above it in the library, and its fields.
A field is `name`, or `name=key` when Telegram has another name for it. After a `:` comes what it is, when it is no
plain value: a class, `[]` for a list, `[class]` for a list of things, `[[class]]` for a list of lists, `date`, `time`
for a number of seconds, or `flag` for a field that is `False` when Telegram does not send it. The fields of the class
above count too. A line with `?type` says which field of the answer names the class: `?type a=ClassA b=ClassB`.

Each line of `methods.tsv` is one method of the bot: its name, the name that Telegram has for it, the class of its
answer as above, and its parameters. After a `|` come those that need their name, and `:file` is one that can be a file.
Each method also has `read_timeout`, `write_timeout`, `connect_timeout`, `pool_timeout` and `api_kwargs`.
"""
import datetime
import inspect
import re
import types
import typing
from pathlib import Path

import telegram

TO = Path(__file__).resolve().parent.parent / "crates/telegram/src"
NAMES = {**vars(telegram), "dtm": datetime, "datetime": datetime}


def hints(cls):
    module = inspect.getmodule(cls)
    names = {**vars(telegram), **vars(typing), **vars(module), "dtm": datetime}
    for sub in ("_utils.types", "_files.photosize", "_payment.stars.transactionpartner"):
        names |= {k: v for k, v in vars(__import__(f"telegram.{sub}", fromlist=["x"])).items() if k not in names}
    found = {}
    for name, text in cls.__init__.__annotations__.items():
        try:
            found[name] = eval(text, names) if isinstance(text, str) else text
        except (NameError, TypeError) as error:
            raise SystemExit(f"{cls.__name__}.{name}: {text}: {error}")
    return found


def kind(hint):
    """What a field is, and the classes in it."""
    if isinstance(hint, typing.ForwardRef):
        hint = NAMES[hint.__forward_arg__]
    if isinstance(hint, str):
        hint = eval(hint, NAMES)
    if hint is datetime.datetime:
        return "date", []
    if hint is datetime.timedelta:
        return "time", []
    if inspect.isclass(hint) and issubclass(hint, telegram.TelegramObject):
        return hint.__name__, [hint]
    origin = typing.get_origin(hint)
    if origin in (typing.Union, types.UnionType):
        for part in typing.get_args(hint):
            text, classes = kind(part)
            if text:
                return text, classes
        return "", []
    if origin is not None and inspect.isclass(origin) and issubclass(origin, (typing.Sequence, list, tuple)):
        text, classes = kind(typing.get_args(hint)[0])
        return f"[{text}]", classes
    return "", []


def source(cls):
    return inspect.getsource(vars(cls)["de_json"].__func__) if "de_json" in vars(cls) else ""


def choices(cls):
    """The classes for each value of the field that names them."""
    found = {}
    for sub in sorted(cls.__subclasses__(), key=lambda sub: sub.__name__):
        for field in ("type", "status", "source"):
            if field not in inspect.signature(cls.__init__).parameters:
                continue
            name = sub.__name__.removeprefix(cls.__name__).upper()
            values = [value for key, value in vars(cls).items() if key.replace("_", "") == name]
            if values:
                found.setdefault(field, {})[str(values[0])] = sub.__name__
    return found


def things(todo):
    """These classes and all classes that they have in their fields."""
    done, lines = set(), []
    while todo:
        cls = todo.pop(0)
        if cls in done:
            continue
        done.add(cls)
        found, fields = hints(cls), []
        # The library does not always make the class that it promises.
        made = dict(re.findall(r'data\["(\w+)"\] = de_json_optional\([^,]*(?:, None)?\), (\w+), bot', source(cls)))
        flags = re.findall(r"self\.(\w+)[^=]*= bool\(\1\)", inspect.getsource(cls.__init__))
        for name in inspect.signature(cls.__init__).parameters:
            if name in ("self", "api_kwargs", "bot", "kwargs", "args", "_"):
                continue
            text, classes = ("flag", []) if name in flags else kind(found.get(name))
            if made.get(name, text) != text:
                print(f"{cls.__name__}.{name}: {made[name]}, not {text or 'a plain value'}")
                text, classes = made[name], []
            todo += [part for part in classes if part not in done]
            key = f"{name}=from" if name == "from_user" else name
            fields.append(key + (f":{text}" if text else ""))
        above = cls.__bases__[0].__name__
        lines.append("\t".join([cls.__name__, "" if above == "TelegramObject" else above.strip("_"), *fields]))
        for field, all_of_it in choices(cls).items():
            lines.append("\t".join([cls.__name__, f"?{field}", *(f"{k}={v}" for k, v in all_of_it.items())]))
        todo += [sub for sub in cls.__subclasses__() if sub not in done and sub.__module__.startswith("telegram.")]
    return lines


def methods():
    """The methods of the bot that ask Telegram for something, and the classes of their answers."""
    lines, answers = [], [telegram.Update]
    for name, method in inspect.getmembers(telegram.Bot, inspect.iscoroutinefunction):
        text = inspect.getsource(method)
        own = name.replace("_", "")
        endpoints = [word for word in re.findall(r'"([a-z][A-Za-z]+)"', text.rpartition('"""')[2]) if word.lower() == own]
        if name.startswith("_") or not endpoints:
            continue
        module = {**vars(telegram), **vars(typing), **vars(inspect.getmodule(method)), "dtm": datetime}
        answer = method.__annotations__.get("return", "")
        answer, classes = kind(eval(answer, module) if isinstance(answer, str) else answer)
        answers += classes
        parts = []
        for parameter in list(inspect.signature(method).parameters.values())[1:]:
            if parameter.kind is parameter.KEYWORD_ONLY and "|" not in parts:
                parts.append("|")
            if parameter.name.endswith("_timeout") or parameter.name == "api_kwargs":
                continue
            is_file = "FileInput" in str(parameter.annotation) or parameter.name == "media"
            parts.append(parameter.name + (":file" if is_file else ""))
        lines.append("\t".join([name, endpoints[0], answer, *parts]))
    return lines, answers


all_methods, answers = methods()
for name, lines in (("types", things(answers)), ("methods", all_methods)):
    (TO / f"{name}.tsv").write_text("\n".join(lines) + "\n")
    print(name, len(lines), "lines")
