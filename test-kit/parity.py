#!/usr/bin/env python3
"""Give each gateway and storage test of Hermes one mark, from its run on Hermes and its run on Rust.

usage: parity.py RUST_RESULTS.jsonl [--write]
       parity.py --tests plain|chat [RUST_RESULTS.jsonl]    prints tests still needing a mark with these packages

`results/hermes.json.gz` has each run of each test on the original Hermes. The marks are in `results/parity.tsv.gz`.
`--write` replaces them. Without it, a test that passed before and does not pass now is an error. The marks:

passes       each run passes on Hermes, and passes on Rust with every call answered by Rust
fails        the test reached Rust code, and Rust did something else than Hermes
not ported   the test asks for a part of Hermes that Rust does not have. It proves nothing yet
no rust part the test judges a thing that no Rust program has: a Python import, the test suite itself, a shell script
needs oracle the layer cannot send to Rust what the test judges, so it needs an oracle test
not judged   the test does not pass on Hermes here, for example because it is only for Windows

`lists/marked_by_hand.tsv` gives the marks "no rust part" and "needs oracle", with the reason.
A mark by hand counts only if no case of the test asked Rust for a function of the gateway or the storage.
Result rows after a {"tests": [...]} record replace earlier cases of those test functions.
Completeness uses only the latest attempt; an earlier failure in Rust remains a failure once complete.
"""
import argparse
import collections
import gzip
import json
import sys
from pathlib import Path

KIT = Path(__file__).parent
MARKS = KIT / "results" / "parity.tsv.gz"
ORDER = ["fails", "not ported", None, "passes"]  # a test gets the first mark that one of its runs has


def mark(run):
    if run.get("rust_missing"):
        return "not ported", run["rust_missing"][0]
    if not (run.get("rust_calls") or run.get("gateways_started") or run.get("gateways_shared")):
        return None, f"{run['result']} without a call to Rust: {run['why']}"
    return ("passes", "") if run["result"] == "passed" else ("fails", run["why"])


def reached_scope(run):
    return (run.get("gateways_started") or run.get("gateways_shared")
            or not run.get("rust_other_part") and (run.get("rust_calls") or run.get("rust_missing")))


def read_results(file, hermes):
    results, failures = {}, {}
    for row in map(json.loads, file):
        if "tests" in row:
            for test in row["tests"]:
                results[test] = {}
            continue
        test = row["id"].partition("[")[0]
        results.setdefault(test, {})[row["id"]] = row
        if (row["id"] not in hermes or hermes[row["id"]]["result"] == "passed") \
                and reached_scope(row) and mark(row)[0] == "fails":
            failures.setdefault(test, row["why"])
    return {name: run for cases in results.values() for name, run in cases.items()}, failures


def marks(hermes, rust, by_hand, failures=None):
    tests = collections.defaultdict(list)
    results = collections.defaultdict(dict)
    for name in hermes:
        tests[name.partition("[")[0]].append(name)
    for name, run in rust.items():
        results[name.partition("[")[0]][name] = run
    for test, names in sorted(tests.items()):
        good = [name for name in names if hermes[name]["result"] == "passed"]
        if not good:
            yield test, "not judged", hermes[names[0]]["why"]
            continue
        runs = results[test]
        extra = [run for name, run in runs.items() if name not in names]
        missing = [name for name in good if name not in runs]
        if len(missing) > len(extra):
            yield test, None, "no result"
            continue
        if failures and test in failures:
            yield test, "fails", failures[test]
            continue
        found = [mark(runs[name]) for name in good if name in runs] + [mark(run) for run in extra[:len(missing)]]
        worst = min(found, key=lambda f: ORDER.index(f[0]))
        called = any(reached_scope(run) for run in runs.values())
        yield test, *(by_hand.get(test, worst) if not called else worst)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rust_results", nargs="?")
    parser.add_argument("--tests", choices=("plain", "chat"))
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    with gzip.open(KIT / "results" / "hermes.json.gz", "rt") as file:
        hermes = json.load(file)
    rust, failures = {}, {}
    if args.rust_results:
        with open(args.rust_results) as file:
            rust, failures = read_results(file, hermes)
    elif not args.tests:
        parser.error("rust_results is required without --tests")
    with open(KIT / "lists" / "marked_by_hand.tsv") as file:
        by_hand = {test: rest for test, *rest in (line.rstrip("\n").split("\t") for line in file)}
    if args.tests:
        pending = {test for test, found, _ in marks(hermes, rust, by_hand, failures) if not found}
        for test in sorted({name.partition("[")[0] for name, run in hermes.items()
                            if run["result"] == "passed" and run["packages"] == args.tests} & pending):
            print(test)
        return
    rows = [(test, found, " ".join(why.replace(f"{KIT}/", "").split())[:200])  # without the place of this kit
            for test, found, why in marks(hermes, rust, by_hand, failures)]
    unknown = [(test, why) for test, found, why in rows if not found]
    for test, why in unknown:
        print("no mark:", test, why)
    count = collections.Counter(found for _, found, _ in rows if found)
    print(f"{len(rows)} gateway and storage tests of Hermes")
    for name in ("passes", "fails", "not ported", "no rust part", "needs oracle", "not judged"):
        print(f"{count[name]:6} {name}")
    with gzip.open(MARKS, "rt") as file:
        before = dict(line.split("\t")[:2] for line in file)
    after = {test: found for test, found, _ in rows}
    for test in sorted(before.keys() | after.keys()):
        if before.get(test) != after.get(test):
            print("mark changed:", test, f"{before.get(test) or 'no mark'} -> {after.get(test) or 'no mark'}")
    worse = [test for test, found, _ in rows if before.get(test) == "passes" != found]
    for test in worse:
        print("passed before:", test)
    if unknown:
        sys.exit(1)
    if args.write:
        with gzip.GzipFile(MARKS, "w", mtime=0) as file:
            file.write("".join("\t".join(row) + "\n" for row in rows).encode())
    elif worse:
        sys.exit(1)


if __name__ == "__main__":
    main()
