"""Record the real `hermes pairing` command in temporary homes.

    pairing_cli_oracle.py HERMES tests/fixtures/pairing_cli.json > NEW

A case has the files of a home and the arguments of each command. It gets `answers` (the exit code, stdout and stderr of
each) and `files` (what the home has at the end: the mode, and the text without the times and the random ids). In a
file, "@-300" is the time 300 seconds ago, and {"code": "ABCDEFGH"} in place of a hash is the hash of that code with
the salt of the entry. The script opens no connection.
"""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

OFFLINE = """
import runpy, sys
def local(event, args):
    if event in ("socket.getaddrinfo", "socket.connect"):
        raise PermissionError("no network in this script")
sys.addaudithook(local)
runpy.run_module("hermes_cli.main", run_name="__main__")
"""
root, source = sys.argv[1:]


def fill(value):
    if isinstance(value, str) and value.startswith("@"):
        return time.time() + float(value[1:])
    if isinstance(value, dict):
        value = {name: fill(inner) for name, inner in value.items()}
        if isinstance(value.get("hash"), dict):
            code = value["hash"]["code"].encode()
            value["hash"] = hashlib.sha256(bytes.fromhex(value["salt"]) + code).hexdigest()
    return value


def without_times(text):
    return re.sub(r"\b1[6-9]\d{8}(\.\d+)?\b|\b[2-9]\d{9}(\.\d+)?\b", "TIME", text)


def run(case):
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder) / ".hermes"
        home.mkdir()
        for name, data in case.get("files", {}).items():
            file = home / name
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(data if isinstance(data, str) else json.dumps(fill(data)))
        env = {"HOME": folder, "HERMES_HOME": str(home), "PATH": os.environ["PATH"], "COLUMNS": "80",
               "NO_COLOR": "1", "LANG": "C.UTF-8", "HERMES_DISABLE_LAZY_INSTALLS": "1",
               "HERMES_MANAGED_DIR": f"{folder}/none", "PYTHONPATH": str(Path(root).resolve()), **case.get("env", {})}
        answers = []
        for words in case["commands"]:
            done = subprocess.run([sys.executable, "-B", "-c", OFFLINE, "pairing", *words], env=env, cwd=folder,
                                  capture_output=True, text=True, timeout=120)
            text = [out.replace(folder, "HOME") for out in (done.stdout, done.stderr)]
            answers.append([done.returncode, *text])
        files = {}
        for file in sorted(home.rglob("*")):
            name = str(file.relative_to(home))
            if file.is_file() and (name == ".env" or "pairing" in name):
                text = None if ".lock" in name else without_times(file.read_text())
                files[name] = [oct(file.stat().st_mode & 0o777), text]
        return {**case, "answers": answers, "files_after": files}


cases = json.loads(Path(source).read_text())
with ThreadPoolExecutor(min(8, os.cpu_count() or 1)) as pool:
    print("[\n" + ",\n".join(json.dumps(case) for case in pool.map(run, cases)) + "\n]")
