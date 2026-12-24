#!/usr/bin/env python3
"""Run original Hermes test files, each file in its own pytest process, and save one result per test.

usage: run_files.py HERMES_CHECKOUT PYTHON OUT.json [-j N] [-t SECONDS] FILE_OR_ID...
"""
import argparse, collections, concurrent.futures as cf, json, os, re, shutil, signal, subprocess, sys, tempfile, time
import xml.etree.ElementTree as ET
from pathlib import Path

ap = argparse.ArgumentParser()
ap.add_argument("checkout"); ap.add_argument("python"); ap.add_argument("out")
ap.add_argument("-j", type=int, default=4); ap.add_argument("-t", type=float, default=300)
ap.add_argument("items", nargs="*")
ap.add_argument("--list", help="file with one test file or test id per line")
a = ap.parse_args()
sys.path.insert(0, str(Path(__file__).resolve().parent / "oracle"))
import closed  # noqa: E402
closed.close()
a.checkout, a.python = os.path.abspath(a.checkout), os.path.abspath(a.python)
items = a.items + (Path(a.list).read_text().split("\n") if a.list else [])
groups = collections.OrderedDict()
for i in filter(None, map(str.strip, items)):
    groups.setdefault(i.split("::")[0], []).append(i)
tmp = Path(tempfile.mkdtemp(prefix="hkit."))
KEEP = {"PATH", "LANG"}  # no proxy variables: the tests talk to servers on this computer

def leftovers(folder):
    """Processes that a test left behind: their environment or folder is inside the test's own temporary folder."""
    out = []
    for d in Path("/proc").iterdir():
        if d.name.isdigit():
            try:
                if folder.encode() + b"/" in (d / "environ").read_bytes() or str((d / "cwd").readlink()).startswith(folder + "/"):
                    out.append(int(d.name))
            except OSError:
                pass
    return out

def run(n, file, ids):
    xml = tmp / f"{n}.xml"
    env = {k: v for k, v in os.environ.items() if k in KEEP or k.startswith("HKIT_")}
    (tmp / f"b{n}" / "home").mkdir(parents=True, mode=0o700)
    env.update(HOME=f"{tmp}/b{n}/home", TMPDIR=f"{tmp}/b{n}/t", TZ="UTC", LANG="C.UTF-8", PYTHONHASHSEED="0")
    cmd = [a.python, "-m", "pytest", *ids, "-q", "-ra", "--tb=short", "-p", "no:cacheprovider", f"--junitxml={xml}", f"--basetemp={tmp}/b{n}/p"]
    os.makedirs(tmp / f"b{n}" / "t")
    if (Path(a.python).parent.parent / "hkit.json").exists():
        cmd += ["-p", "hkit_pytest"]
    t = time.time(); rows = []
    p = subprocess.Popen(cmd, cwd=a.checkout, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace", start_new_session=True)
    try:
        out, _ = p.communicate(timeout=a.t)
        code = p.returncode
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL); out, _ = p.communicate(); code = "timeout"
    if xml.exists():
        for c in ET.parse(xml).iter("testcase"):
            kids = {k.tag: k for k in c}
            st = next((s for s in ("error", "failure", "skipped") if s in kids), "passed")
            rows.append({"file": file, "name": f"{c.get('classname')}::{c.get('name')}", "result": st, "s": float(c.get("time") or 0),
                         "gateways": sum(int(q.get("value")) for q in c.iter("property") if str(q.get("name")).startswith("gateways_")),
                         "why": (kids[st].get("message") or "")[:400] if st != "passed" else ""})
    if not rows or code == "timeout":
        rows.append({"file": file, "name": "(file)", "result": "timeout" if code == "timeout" else "not collected", "s": time.time() - t, "why": out[-600:]})
    left = leftovers(f"{tmp}/b{n}")
    for pid in left:
        try:
            os.kill(pid, signal.SIGKILL)
        except OSError:
            pass
    for r in rows:
        r["left"] = len(left)
    shutil.rmtree(tmp / f"b{n}", ignore_errors=True)
    return file, code, time.time() - t, rows

t0 = time.time(); allrows = []
with cf.ThreadPoolExecutor(a.j) as ex:
    for f in cf.as_completed([ex.submit(run, n, k, v) for n, (k, v) in enumerate(groups.items())]):
        file, code, s, rows = f.result(); allrows += rows
        c = collections.Counter(r["result"] for r in rows)
        print(f"{s:6.1f}s {file} {dict(c)}", flush=True)
        Path(a.out).write_text(json.dumps(allrows))
shutil.rmtree(tmp, ignore_errors=True)
print("TOTAL", dict(collections.Counter(r["result"] for r in allrows)), f"{time.time()-t0:.0f}s", f"{len(groups)} files")
