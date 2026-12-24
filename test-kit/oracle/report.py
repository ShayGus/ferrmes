#!/usr/bin/env python3
"""Runs the cases of the oracle one by one, and writes a list with the result and the first fault of each.

usage: report.py GATEWAY LIST.tsv [-j N] [-t SECONDS] [-k NAME] [--logs FOLDER]

The list has these columns: case, result, seconds, first fault. With FERRMES_LIVE=1 before the command, it judges the
gateway without the Python gateway. A case that is in the list already does not run again: delete its line first.
"""
import argparse
import concurrent.futures as cf
import json
import os
import re
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

import closed
import oracle
import world

FAULT = re.compile(r"\b(ERROR|CRITICAL)\b|panicked at|^\w*(Error|Exception)\b: |ferrmes: ")


def one(name, gateway, logs):
    """This runs in its own process, because a case that hangs must not stop the others."""
    close = world.World.close

    def close_and_keep(self):
        top = Path(self.top.name)
        with open(logs / f"{name}.log", "a") as out:
            for log in [top / "log", *sorted(top.rglob("*.log"))]:
                if log.is_file():
                    out.write(f"===== {log}\n{log.read_text(errors='replace')}\n")
        close(self)

    world.World.close = close_and_keep
    result = oracle.run(oracle.cases()[name], [gateway])
    expected = oracle.nearest(json.loads(oracle.GOLDEN.read_text()), name, result)
    is_same = result == expected and not (type(result) is dict and "failed" in result)
    with open(logs / f"{name}.log", "a") as out:
        out.write("===== result\n" + "\n".join(oracle.difflib.unified_diff(
            oracle.shown(expected), oracle.shown(result), "expected", "found", lineterm="", n=2)) + "\n")
    return is_same


def first_fault(log):
    if not log.exists():
        return ""
    for line in log.read_text(errors="replace").splitlines():
        if FAULT.search(line):
            return re.sub(r"\s+", " ", line).strip()[:400]
    return ""


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("gateway"), parser.add_argument("list", type=Path)
    parser.add_argument("-j", type=int, default=2)
    parser.add_argument("-t", type=float, default=600)
    parser.add_argument("-k", default="")
    parser.add_argument("--logs", type=Path, default=Path("oracle-logs"))
    parser.add_argument("--one", help=argparse.SUPPRESS)
    args = parser.parse_args()
    closed.close()
    args.logs.mkdir(parents=True, exist_ok=True)
    gateway = str(Path(args.gateway).absolute())
    if args.one:
        return not one(args.one, gateway, args.logs)
    done = {line.split("\t")[0] for line in args.list.read_text().splitlines()} if args.list.exists() else set()
    writes = threading.Lock()

    def run(name):
        (args.logs / f"{name}.log").unlink(missing_ok=True)
        start = time.time()
        process = subprocess.Popen(
            [sys.executable, __file__, gateway, str(args.list), "--logs", str(args.logs), "--one", name],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        try:
            result = "different" if process.wait(args.t) else "same"
        except subprocess.TimeoutExpired:
            os.killpg(process.pid, signal.SIGKILL)
            result = "no end"
        fault = "" if result == "same" else first_fault(args.logs / f"{name}.log")
        with writes, open(args.list, "a") as out:
            out.write(f"{name}\t{result}\t{time.time() - start:.0f}\t{fault}\n")

    names = [name for name in oracle.cases() if args.k in name and name not in done]
    with cf.ThreadPoolExecutor(args.j) as pool:
        list(pool.map(run, names))


if __name__ == "__main__":
    sys.exit(main())
