#!/usr/bin/env python3
"""Compare a test run with the baseline of Python Hermes. usage: compare.py BASELINE.json RUN.json [--list]

Only tests that pass on Python Hermes count. A test that fails there can't judge a port."""
import collections
import json
import re
import sys

base, run = ({(r["file"], re.sub(r"pid=\d+", "pid", r["name"])): r for r in json.load(open(p))} for p in sys.argv[1:3])
good = {k for k, r in base.items() if r["result"] == "passed" and k[0] in {f for f, _ in run}}
bad = [(k, run.get(k, {"result": "missing", "why": ""})) for k in sorted(good) if run.get(k, {}).get("result") != "passed"]
print(f"{len(good)} tests pass on Python Hermes. {len(good) - len(bad)} of them pass here, {len(bad)} do not: {dict(collections.Counter(r['result'] for _, r in bad))}")
if "--list" in sys.argv:
    for (f, n), r in bad:
        print(f"{r['result']:10} {f} {n.split('::')[-1]}  {r['why'][:160]!r}")
sys.exit(1 if bad else 0)
