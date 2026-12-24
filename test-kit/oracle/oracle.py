#!/usr/bin/env python3
"""Oracle tests: the same steps with the gateway of Hermes and with another gateway, and the same result.

usage: oracle.py record|again|check GATEWAY_COMMAND [-k NAME] [-j N]

record   runs each case that is not in golden.json two times with Hermes, and adds it if both results are the same
again    runs each saved case one more time with Hermes. If Hermes itself gives another result, it adds it as "NAME (2)".
         Two messages from two tasks of Hermes can change their order when the computer is busy
check    runs each case one time, and compares it with golden.json. Exit code 1 if it is like no result of Hermes

The cases are in the files `cases_*.py`. They are for the behavior that the tests of Hermes check only inside Python.
With FERRMES_ALL_FUNCTIONS=1 before the command, ferrmes also uses the functions of `crates/base/src/rules/often.rs`, which
it leaves to Python for speed.
"""
import argparse
import concurrent.futures as cf
import difflib
import importlib
import json
import shlex
import sys
import traceback
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import closed  # noqa: E402
from world import CASES  # noqa: E402

GOLDEN = HERE / "golden.json"


def cases():
    for file in sorted(HERE.glob("cases_*.py")):
        importlib.import_module(file.stem)
    return CASES


def run(case, command):
    try:
        return json.loads(json.dumps(case(command)))
    except Exception:
        return {"failed": traceback.format_exc().splitlines()}


def shown(result):
    return json.dumps(result, indent=1, ensure_ascii=False, sort_keys=True).splitlines()


def save(golden, name, result):
    golden[name] = result
    GOLDEN.write_text(json.dumps(dict(sorted(golden.items())), indent=1, ensure_ascii=False) + "\n")


def nearest(golden, name, result):
    """The saved result of Hermes that is most like this one."""
    saved = [golden[name]] if name in golden else [None]
    while f"{name} ({len(saved) + 1})" in golden:
        saved.append(golden[f"{name} ({len(saved) + 1})"])
    if result in saved:
        return result
    return min(saved, key=lambda one: len([*difflib.unified_diff(shown(one), shown(result), n=0)]))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("action", choices=("record", "again", "check"))
    parser.add_argument("command", type=shlex.split)
    parser.add_argument("-k", default="", help="only the cases with this text in the name")
    parser.add_argument("-j", type=int, default=3)
    args = parser.parse_args()
    closed.close()
    args.command[0] = str(Path(args.command[0]).absolute())
    golden = json.loads(GOLDEN.read_text()) if GOLDEN.exists() else {}
    chosen = {name: case for name, case in cases().items() if args.k in name and not (args.action == "record" and name in golden)}
    assert chosen, "no case has this name"
    bad = 0
    with cf.ThreadPoolExecutor(args.j) as pool:
        times = 2 if args.action == "record" else 1
        runs = {name: [pool.submit(run, case, args.command) for _ in range(times)] for name, case in chosen.items()}
        for name, results in runs.items():
            result, *again = [each.result() for each in results]
            expected = again[0] if again else nearest(golden, name, result)
            is_same = result == expected and not (type(result) is dict and "failed" in result)
            print("same     " if is_same else "DIFFERENT", name, flush=True)
            if not is_same:
                bad += 1
                print(*difflib.unified_diff(shown(expected), shown(result), "expected", "found", lineterm="", n=2), sep="\n")
            elif again:
                save(golden, name, result)
            if args.action == "again" and not is_same and "failed" not in result:
                count = sum(saved.startswith(f"{name} (") for saved in golden)
                save(golden, f"{name} ({count + 2})", result)
    print(f"{len(chosen) - bad} of {len(chosen)} are the same")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
