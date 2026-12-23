#!/usr/bin/env python3
"""Oracle tests: the same steps with the gateway of Hermes and with another gateway, and the same result.

usage: oracle.py record|check GATEWAY_COMMAND [-k NAME] [-j N]

record   runs each case that is not in golden.json two times with Hermes, and adds it if both results are the same
check    runs each case one time, and compares it with golden.json. Exit code 1 if something is different

The cases are in the files `cases_*.py`. They are for the behavior that the tests of Hermes check only inside Python.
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
from world import CASES  # noqa: E402

GOLDEN = HERE / "golden.json"
# The differences that are known and still open. `check` names each one that it meets.
OPEN = {
    "capabilities": "the Rust gateway names only what it can do, and some of it is missing",
    "sessions_only": "the Rust gateway has no chat apps and no timed jobs yet, so it always says that it serves only chats",
    "code_sha": "the Rust gateway is not made from a commit of Hermes",
    "state_db_integrity": "the Rust gateway does not check the database after a crash",
    "gateway.pid": "Hermes makes this file executable, and nobody needs that",
    # Saved chats.
    "last_sequence": "Hermes sends some more events, such as the state of its tools and the title of the chat",
    "_db_row_snapshot": "a check sum that only the Python agent reads",
    # Requests to the control socket.
    "supported_verbs": "the verbs of the cases below, `cron-fire`, `cron-run-now`, `relay-link` and the two for the identity of a profile are missing",
    "find another profile": "`resolve-profile` is missing",
    "find nothing": "`resolve-profile` is missing",
    "find the profile": "`resolve-profile` is missing",
    "look for profiles": "`rescan-profiles` is missing",
    "serve a profile": "`serve-profile` is missing",
    "do not serve a profile": "`unserve-profile` is missing",
    "load the plugins": "`reload-plugins` is missing",
    "look at the chat apps": "`reconcile-platforms` is missing",
    "for a login": "tickets for a person who signed in to the dashboard are missing",
    "for a worker": "tickets for the worker processes of Hermes are missing",
}


def cases():
    for file in sorted(HERE.glob("cases_*.py")):
        importlib.import_module(file.stem)
    return CASES


def run(case, command):
    try:
        return json.loads(json.dumps(case(command)))
    except Exception:
        return {"failed": traceback.format_exc().splitlines()}


def without_open(expected, found, met):
    """The found result with the expected value in each place of a known difference. Their names go to `met`."""
    if type(expected) is dict and type(found) is dict:
        same = {}
        for key in expected.keys() | found.keys():
            if key in OPEN and expected.get(key) != found.get(key):
                met.add(key)
                if key in expected:
                    same[key] = expected[key]
            elif key in found:
                same[key] = without_open(expected.get(key), found[key], met)
        return same
    if type(expected) is list and type(found) is list and len(expected) == len(found):
        return [without_open(*pair, met) for pair in zip(expected, found)]
    return found


def shown(result):
    return json.dumps(result, indent=1, ensure_ascii=False, sort_keys=True).splitlines()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("action", choices=("record", "check"))
    parser.add_argument("command", type=shlex.split)
    parser.add_argument("-k", default="", help="only the cases with this text in the name")
    parser.add_argument("-j", type=int, default=3)
    args = parser.parse_args()
    args.command[0] = str(Path(args.command[0]).absolute())
    golden = json.loads(GOLDEN.read_text()) if GOLDEN.exists() else {}
    chosen = {name: case for name, case in cases().items() if args.k in name and not (args.action == "record" and name in golden)}
    assert chosen, "no case has this name"
    bad, met = 0, set()
    with cf.ThreadPoolExecutor(args.j) as pool:
        times = 2 if args.action == "record" else 1
        runs = {name: [pool.submit(run, case, args.command) for _ in range(times)] for name, case in chosen.items()}
        for name, results in runs.items():
            result, *again = [each.result() for each in results]
            expected = again[0] if again else golden.get(name)
            if args.action == "check":
                result = without_open(expected, result, met)
            is_same = result == expected and not (type(result) is dict and "failed" in result)
            print("same     " if is_same else "DIFFERENT", name, flush=True)
            if not is_same:
                bad += 1
                print(*difflib.unified_diff(shown(expected), shown(result), "expected", "found", lineterm="", n=2), sep="\n")
            elif again:
                golden[name] = result
                GOLDEN.write_text(json.dumps(dict(sorted(golden.items())), indent=1, ensure_ascii=False) + "\n")
    print(f"{len(chosen) - bad} of {len(chosen)} are the same")
    for name in sorted(met):
        print(f"still open: {name}: {OPEN[name]}")
    return bool(bad)


if __name__ == "__main__":
    sys.exit(main())
