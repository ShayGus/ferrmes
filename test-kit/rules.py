#!/usr/bin/env python3
"""Runs original tests of Hermes with the functions that Rust has. All other functions run in Python.

usage: rules.py [--strict] [-j JOBS] FILE_OR_TEST_OR_MODULE...

A name such as `gateway.chat_mute` takes all test files that name this module. The environment `venv` and the checkout
`hermes` must be there (see README.md). A test is right when it ends as it ended on Hermes. The list at the end shows
which functions Rust answered, how often Python had to answer for them, and which ones no test called.

`rules.py changed` runs our own tests in `changed/`. Each of them must pass.

With `--strict` no Python code of the gateway or the storage runs, as in parity.sh. Only a test that passes so counts
as ported.
"""
import argparse
import collections
import concurrent.futures
import gzip
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

KIT = Path(__file__).resolve().parent
HERMES, VENV = KIT / "hermes", KIT / "venv-rules"
CHANGED = "tests/gateway/test_in_another_way.py"  # its place in the checkout, for the fixtures of that folder
LIMIT = 900  # seconds for one file


def make_environment():
    build = subprocess.run(
        ["cargo", "test", "--locked", "--lib", "--no-run", "--message-format=json", "--manifest-path", KIT.parent / "Cargo.toml"],
        stdout=subprocess.PIPE, check=True, text=True)
    program = next(line["executable"] for line in map(json.loads, build.stdout.splitlines())
                   if line.get("executable") and line["profile"]["test"])
    command = [program, "--ignored", "--exact", "gateway::bridge::answer_the_calls_of_a_hermes_test"]
    subprocess.run([KIT / "make_env.sh", KIT / "venv", VENV, HERMES], check=True, stdout=subprocess.DEVNULL,
                   env={**os.environ, "HKIT_BRIDGE_COMMAND": json.dumps(command)})
    return VENV / "results.jsonl"


def files_of(names):
    """The tests to run: for each file its name, or the names of single tests."""
    files = collections.defaultdict(list)
    for name in names:
        if "/" in name:
            files[name.partition("::")[0]].append(name)
            continue
        found = subprocess.run(["grep", "-rlE", "--include=test_*.py", rf"\b{name.replace('.', '[.]')}\b|{'import '.join(name.rsplit('.', 1)).replace('import', ' import ')}\b", "tests"],
                               cwd=HERMES, stdout=subprocess.PIPE, text=True).stdout.split()
        for file in found:
            files[file] = [file]
    return files


def run(names, strict, helpers):
    with tempfile.TemporaryDirectory(prefix="hkr.", ignore_cleanup_errors=True) as folder:
        for part in ("home", "t"):
            os.mkdir(os.path.join(folder, part), 0o700)
        env = {"PATH": f"{VENV}/bin:/usr/local/bin:/usr/bin:/bin", "HOME": f"{folder}/home", "TMPDIR": f"{folder}/t",
               "TZ": "UTC", "LANG": "C.UTF-8", "PYTHONHASHSEED": "0", "HKIT_MIXED": "0" if strict else "1"}
        if helpers:
            env["HKIT_HELPERS"] = "1"
        command = [VENV / "bin" / "python", "-m", "pytest", *names, "-q", "--tb=short", "-m", "", "-p", "no:cacheprovider",
                   "-p", "hkit_pytest", "-p", "hkit_record", f"--basetemp={folder}/p"]
        try:
            return subprocess.run(command, cwd=HERMES, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
                                  errors="replace", timeout=LIMIT, start_new_session=True).stdout
        except subprocess.TimeoutExpired as error:
            return f"{(error.stdout or b'')[-2000:].decode(errors='replace')}\nmore than {LIMIT} seconds: {' '.join(names)}"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("names", nargs="+")
    parser.add_argument("--strict", action="store_true")
    parser.add_argument("--helpers", action="store_true", help="also the helpers that the agent uses too (crates/helpers)")
    parser.add_argument("-j", type=int, default=4)
    options = parser.parse_args()
    results = make_environment()
    results.write_text("")
    files = files_of(name for name in options.names if name != "changed")
    if "changed" in options.names:
        shutil.copy(KIT / "changed" / Path(CHANGED).name, HERMES / CHANGED)
        files[CHANGED] = [CHANGED]
    with gzip.open(KIT / "results" / "hermes.json.gz", "rt") as file:
        hermes = json.load(file)
    try:
        with concurrent.futures.ThreadPoolExecutor(options.j) as pool:
            outputs = dict(zip(files, pool.map(lambda names: run(names, options.strict, options.helpers), files.values())))
    finally:
        (HERMES / CHANGED).unlink(missing_ok=True)
    rows = {row["id"]: row for row in map(json.loads, results.read_text().splitlines())}
    known = {test: hermes[test]["result"] for test in rows if test in hermes}
    expected = {test for test in hermes if any(test == name or test.startswith((f"{name}::", f"{name}["))
                                               for names in files.values() for name in names)}
    other = [test for test, result in known.items() if result == "passed" and rows[test]["result"] != "passed"]
    other += sorted(expected - set(rows))
    other += [test for test, row in rows.items() if test.startswith(CHANGED) and row["result"] != "passed"]
    for test in other:
        print(f"OTHER {test}\n      {rows.get(test, {'why': 'it did not run'})['why'][:400]}")
    for file, output in outputs.items():
        if not any(test.startswith(file) for test in rows):
            print(f"{file} has no result:\n{output[-1500:]}")
    rust, python = collections.Counter(), collections.Counter()
    for row in rows.values():
        rust.update(row.get("rust_names", {}))
        python.update(row.get("python_names", {}))
    print(f"{len(files)} files, {len(rows)} tests: {len(known) - len(other)} as on Hermes, {len(other)} other, "
          f"{len(rows) - len(known)} that have no result from Hermes")
    for name in sorted(rust | python):
        print(f"{rust[name]:7} times in Rust {python[name]:7} times in Python  {name}")
    sys.exit(bool(other))


if __name__ == "__main__":
    main()
