#!/usr/bin/env python3
"""Runs the package tool on real files, on Hermes and on Hermes with the functions in Rust, and shows each difference.

usage: pm_compare.py [NAME]

`changed/test_pm_store.py` has the cases. NAME takes only the cases with this word."""
import collections
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import rules

FOLDER = Path(tempfile.gettempdir(), "ferrmes-pm-compare")
PLACE = rules.HERMES / "tests" / "test_ferrmes_store.py"  # the settings of `tests/pm` replace functions


def run(environment, more, words):
    # Hermes makes check sums of paths, so both runs have the same ones.
    shutil.rmtree(FOLDER, ignore_errors=True)
    for part in ("home", "t"):
        (FOLDER / part).mkdir(0o700, parents=True)
    env = {"PATH": f"{environment}/bin:/usr/local/bin:/usr/bin:/bin", "HOME": f"{FOLDER}/home", "TMPDIR": f"{FOLDER}/t", "TZ": "UTC",
           "LANG": "C.UTF-8", "PYTHONHASHSEED": "0", "HKIT_MIXED": "1", "HKIT_HELPERS": "1", "PM_COMPARE": f"{FOLDER}/out"}
    subprocess.run([environment / "bin" / "python", "-m", "pytest", PLACE, "-q", "--tb=short", "-m", "", "-p", "no:cacheprovider",
                    *more, *words, f"--basetemp={FOLDER}/p"], cwd=rules.HERMES, env=env, timeout=300, check=True)
    rows = map(json.loads, Path(FOLDER, "out").read_text().splitlines())
    return {(test, name): text for test, name, text in rows}


def main():
    words = [word for name in sys.argv[1:] for word in ("-k", name)]
    results = rules.make_environment()
    results.write_text("")
    shutil.copy(rules.KIT / "changed" / "test_pm_store.py", PLACE)
    try:
        python = run(rules.KIT / "venv", [], words)
        rust = run(rules.VENV, ["-p", "hkit_pytest", "-p", "hkit_record"], words)
    finally:
        PLACE.unlink()
    others = [key for key in sorted(python | rust) if python.get(key) != rust.get(key)]
    for test, name in others:
        print(f"OTHER {test}: {name}\n  Python {python.get((test, name))}\n  Rust   {rust.get((test, name))}")
    in_rust, in_python = collections.Counter(), collections.Counter()
    for row in map(json.loads, results.read_text().splitlines()):
        in_rust.update(row.get("rust_names", {}))
        in_python.update(row.get("python_names", {}))
    for name in sorted(in_rust | in_python):
        if name.startswith("pm"):
            print(f"{in_rust[name]:7} times in Rust {in_python[name]:7} times in Python  {name}")
    print(f"{len(python)} answers of Python, {len(python.keys() - set(others))} the same in Rust, {len(others)} others")
    sys.exit(bool(others))


if __name__ == "__main__":
    main()
