#!/usr/bin/env python3
"""Measures a gateway: the time of its start, its memory, and the time and the work for each answer.

usage: measure.py [-n RUNS] [-m MESSAGES] [--telegram | --http] COMMAND...
       measure.py --calls [-m MESSAGES] [--telegram | --http] FERRMES

example: measure.py test-kit/venv/bin/hermes target/release/ferrmes

`--calls` prints which functions cost messages between Python and Rust for the start and for one answer. A function that
needs 20 or more for the start, or 2 or more for one answer, belongs in `crates/base/src/rules/often.rs`. The messages come
from the `hermes` command, or with `--telegram` from a person in Telegram, whose way through the gateway is much longer,
or with `--http` from a program that uses the HTTP API.

The model server answers at once, so the time of an answer is the time of the gateway and of its agent. The memory is
the one of all processes of the gateway (`Pss` of Linux, where a shared page counts once). The commands take turns, so
that a busy computer changes all results. It prints the middle value of all runs. Use the release build of ferrmes.
"""
import argparse
import collections
import contextlib
import json
import os
import statistics
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "oracle"))
from telegram import Telegram  # noqa: E402
from world import World  # noqa: E402  (it adds the folder of the false model server)
from cases_apps import free_port, request  # noqa: E402

REPLIES = {"Hello": {"text": "An answer with some words."}}
TICKS = os.sysconf("SC_CLK_TCK")
# Python loads a module with this name at its start. It writes one line for each message between Python and Rust.
COUNTER = """
import os, sys, threading, time

def count():
    while getattr(rules := sys.modules.get("ferrmes_rules"), "RULES", None) is None:
        time.sleep(0.01)
    log = open(os.environ["FERRMES_CALLS"], "a", buffering=1)
    for method in ("_start", "_answer"):
        def noted(self, *args, method=getattr(rules.Rules, method), place={"_start": 0, "_answer": 2}[method]):
            log.write(args[place] + "\\n")
            return method(self, *args)
        setattr(rules.Rules, method, noted)

if os.environ.get("FERRMES_GATEWAY"):
    threading.Thread(target=count, daemon=True).start()
"""


class Command:
    """A person asks with the `hermes` command."""

    def __init__(self, command, env=()):
        self.world = World([command], REPLIES, env=env)

    def start(self):
        self.world.start()

    def talk(self):
        self.client = self.world.connect()
        self.chat = self.client.chat()

    def ask(self, number):
        self.client.ask(self.chat, f"Hello {number}")
        self.client.event("message.complete")

    def close(self):
        self.world.close()


class InTelegram(Command):
    """A person asks in Telegram."""

    def __init__(self, command, env=()):
        self.telegram = Telegram()
        self.bot = self.telegram.bot("1:AAAA")
        self.person = self.bot.person(7, "Ann")
        self.world = World([command], REPLIES, env={"TELEGRAM_ALLOWED_USERS": "7", **dict(env)},
                           config=f"platforms: {json.dumps({'telegram': self.telegram.config(self.bot)})}\n")

    def talk(self):
        pass

    def ask(self, number):
        self.person.says(f"Hello {number}")
        self.bot.wait("An answer", number + 1)

    def close(self):
        super().close()
        self.telegram.close()


class OverHttp(Command):
    """A program asks through the HTTP API."""

    def __init__(self, command, env=()):
        self.port, key = free_port(), "key-for-the-measurement-1234567890"
        self.headers = {"Authorization": f"Bearer {key}", "Content-Type": "application/json"}
        api = {"enabled": True, "extra": {"host": "127.0.0.1", "port": self.port, "key": key}}
        self.world = World([command], REPLIES, env=env, config=f"platforms: {json.dumps({'api_server': api})}\n")

    def talk(self):
        pass

    def ask(self, number):
        question = {"model": "hermes-agent", "messages": [{"role": "user", "content": f"Hello {number}"}]}
        answer = request(self.port, "POST", "/v1/chat/completions", json.dumps(question), **self.headers)
        assert "An answer" in str(answer), answer


def processes(world):
    """The gateway and everything that it started."""
    for environ in Path("/proc").glob("[0-9]*/environ"):
        with contextlib.suppress(OSError):
            if f"HERMES_HOME={world.home}\0".encode() in environ.read_bytes():
                yield environ.parent


def memory(world):
    """The names of the processes, each with its megabytes."""
    found = {}
    for process in processes(world):
        with contextlib.suppress(OSError):
            lines = (process / "smaps_rollup").read_text().splitlines()
            size = next(int(line.split()[1]) for line in lines if line.startswith("Pss:")) / 1024
            name = (process / "comm").read_text().strip()
            found[name] = found.get(name, 0) + size
    return found


def work(world):
    """The seconds that the processors worked for the gateway."""
    ticks = 0
    for process in processes(world):
        with contextlib.suppress(OSError):
            ticks += sum(map(int, (process / "stat").read_text().rsplit(")", 1)[1].split()[11:13]))
    return ticks / TICKS


def run(way, command, messages):
    with contextlib.closing(way(command)) as person:
        world, begin = person.world, time.monotonic()
        person.start()
        found = {"start, s": time.monotonic() - begin}
        time.sleep(5)
        at_rest = memory(world)
        found["memory at rest, MB"] = sum(at_rest.values())
        found |= {f"  {name}": size for name, size in sorted(at_rest.items())}
        before = work(world)
        time.sleep(20)
        found["work at rest, ms each second"] = (work(world) - before) * 1000 / 20
        person.talk()
        times = []
        for number in range(messages + 1):
            before = time.monotonic()
            person.ask(number)
            times.append(time.monotonic() - before)
            if number == 0:
                found["first answer, s"], worked = times.pop(), work(world)
        found["answer, ms"] = statistics.median(times) * 1000
        found["work for each answer, ms"] = (work(world) - worked) * 1000 / messages
        found[f"memory after {messages + 1} answers, MB"] = sum(memory(world).values())
        return found


def calls(way, command, messages):
    with tempfile.TemporaryDirectory(prefix="hko.") as folder:
        Path(folder, "sitecustomize.py").write_text(COUNTER)
        log = Path(folder, "calls")
        with contextlib.closing(way(command, {"PYTHONPATH": folder, "FERRMES_CALLS": str(log)})) as person:
            person.start()
            time.sleep(3)  # the work after the start
            of_start = collections.Counter(log.read_text().splitlines())
            person.talk()
            for number in range(messages + 1):
                person.ask(number)
                time.sleep(1)  # the work after an answer
                if number == 0:
                    before = len(log.read_text().splitlines())
            count = collections.Counter(log.read_text().splitlines()[before:])
    for what, count, times, least in ("the start", of_start, 1, 20), ("one answer", count, messages, 1):
        print(f"{count.total() / times:8.1f} for {what}")
        for name, number in count.most_common():
            if number >= least * times:
                print(f"{number / times:8.1f} {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("-n", type=int, default=3, help="the runs of each command")
    parser.add_argument("-m", type=int, default=20, help="the messages after the first one")
    parser.add_argument("commands", nargs="+", type=os.path.abspath)
    parser.add_argument("--calls", action="store_true", help="print what goes between Python and Rust")
    parser.add_argument("--telegram", dest="way", action="store_const", const=InTelegram, default=Command)
    parser.add_argument("--http", dest="way", action="store_const", const=OverHttp, default=Command)
    options = parser.parse_args()
    if options.calls:
        return calls(options.way, options.commands[0], options.m)
    runs = {command: [] for command in options.commands}
    for _ in range(options.n):
        for command, results in runs.items():
            results.append(run(options.way, command, options.m))
    for command, results in runs.items():
        print(command)
        for name in dict.fromkeys(name for result in results for name in result):
            print(f"  {name:32} {statistics.median(result.get(name, 0) for result in results):10.2f}")


if __name__ == "__main__":
    main()
