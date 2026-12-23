#!/usr/bin/env python3
"""Measures a gateway: the time of its start, its memory, and the time and the work for each answer.

usage: measure.py [-n RUNS] [-m MESSAGES] COMMAND...
       measure.py --calls [-m MESSAGES] FERRMES

example: measure.py test-kit/venv/bin/hermes target/release/ferrmes

`--calls` prints which functions cost messages between Python and Rust for one answer. A function that is high in the
list needs `Rule::often`, see `src/gateway/rules/mod.rs`.

The model server answers at once, so the time of an answer is the time of the gateway and of its agent. The memory is
the one of all processes of the gateway (`Pss` of Linux, where a shared page counts once). The commands take turns, so
that a busy computer changes all results. It prints the middle value of all runs. Use the release build of ferrmes.
"""
import argparse
import collections
import contextlib
import os
import statistics
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent / "oracle"))
from world import World  # noqa: E402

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


def run(command, messages):
    with contextlib.closing(World([command], {"Hello": {"text": "An answer with some words."}})) as world:
        begin = time.monotonic()
        world.start()
        found = {"start, s": time.monotonic() - begin}
        time.sleep(5)
        at_rest = memory(world)
        found["memory at rest, MB"] = sum(at_rest.values())
        found |= {f"  {name}": size for name, size in sorted(at_rest.items())}
        before = work(world)
        time.sleep(20)
        found["work at rest, ms each second"] = (work(world) - before) * 1000 / 20
        client = world.connect()
        chat = client.chat()
        times = []
        for number in range(messages + 1):
            before = time.monotonic()
            client.ask(chat, f"Hello {number}")
            client.event("message.complete")
            times.append(time.monotonic() - before)
            if number == 0:
                found["first answer, s"], worked = times.pop(), work(world)
        found["answer, ms"] = statistics.median(times) * 1000
        found["work for each answer, ms"] = (work(world) - worked) * 1000 / messages
        found[f"memory after {messages + 1} answers, MB"] = sum(memory(world).values())
        return found


def calls(command, messages):
    with tempfile.TemporaryDirectory(prefix="hko.") as folder:
        Path(folder, "sitecustomize.py").write_text(COUNTER)
        log = Path(folder, "calls")
        replies = {"Hello": {"text": "An answer with some words."}}
        with contextlib.closing(World([command], replies, env={"PYTHONPATH": folder, "FERRMES_CALLS": str(log)})) as world:
            client = world.start().connect()
            chat = client.chat()
            for number in range(messages + 1):
                client.ask(chat, f"Hello {number}")
                client.event("message.complete")
                if number == 0:
                    before = len(log.read_text().splitlines())
            count = collections.Counter(log.read_text().splitlines()[before:])
    print(f"{count.total() / messages:8.1f} for one answer")
    for name, number in count.most_common(30):
        print(f"{number / messages:8.1f} {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("-n", type=int, default=3, help="the runs of each command")
    parser.add_argument("-m", type=int, default=20, help="the messages after the first one")
    parser.add_argument("commands", nargs="+", type=os.path.abspath)
    parser.add_argument("--calls", action="store_true", help="print what goes between Python and Rust")
    options = parser.parse_args()
    if options.calls:
        return calls(options.commands[0], options.m)
    runs = {command: [] for command in options.commands}
    for _ in range(options.n):
        for command, results in runs.items():
            results.append(run(command, options.m))
    for command, results in runs.items():
        print(command)
        for name in dict.fromkeys(name for result in results for name in result):
            print(f"  {name:32} {statistics.median(result.get(name, 0) for result in results):10.2f}")


if __name__ == "__main__":
    main()
