"""Asks Hermes v1.0.8 which chats may work at the same time.

    active_sessions_oracle.py HERMES CASES > NEW CASES

`limits` has settings, and Hermes says how many chats may work at once and what it writes to its log about them.

`claims` has the file `runtime/active_sessions.json` before (`before`, with the rights `mode`) and turns that begin. A step
with `ends` ends the turn of that step, and one with `writes` is another program that changes the file. The answer of a step is the refusal, or nothing. `after` is the file after each
step, and `rights` has its rights and those of its folder. These words stand for what is different in each run: OWN and
OWN_START are the program that asks, OTHER and OTHER_START another one that runs, DEAD one that has ended, AGO_90 is the
time 90 seconds ago, NOW the time of the step, and LEASE the number of a turn.
"""

import json
import logging
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERMES, CASES = sys.argv[1:]
os.environ["HERMES_HOME"] = HOME = tempfile.mkdtemp()
os.umask(0o022)
sys.path.insert(0, HERMES)

from gateway.config import load_gateway_config  # noqa: E402
from hermes_cli import active_sessions  # noqa: E402


class Lines(logging.Handler):
    def __init__(self):
        super().__init__(logging.INFO)
        self.lines = []

    def emit(self, record):
        self.lines.append(f"{record.levelname} {record.name}: {record.getMessage()}")

    def take(self):
        lines, self.lines = self.lines, []
        return lines


LOG = Lines()
for name in ("gateway.config", "hermes_cli.active_sessions"):
    logging.getLogger(name).addHandler(LOG)
    logging.getLogger(name).setLevel(logging.INFO)


def limit(case):
    Path(HOME, "config.yaml").write_text(case["config"])
    LOG.take()
    most = load_gateway_config().max_concurrent_sessions
    return {**case, "most": most, "log": LOG.take()}


OTHER = subprocess.Popen(["sleep", "600"])
DEAD = subprocess.Popen(["true"])
DEAD.wait()
WORDS = {
    "OWN_START": repr(active_sessions._own_start_time()), "OWN": str(os.getpid()),
    "OTHER_START": repr(active_sessions._process_start_time(OTHER.pid)), "OTHER": str(OTHER.pid), "DEAD": str(DEAD.pid),
}


def with_numbers(text):
    text = re.sub(r"\bAGO_(\d+)\b", lambda found: repr(time.time() - int(found[1])), text)
    return re.sub(r"\b(OWN_START|OWN|OTHER_START|OTHER|DEAD)\b", lambda found: WORDS[found[1]], text)


def word_of(number):
    return next((word for word, known in WORDS.items() if known == number), number)


def with_words(text):
    def word(found):
        name, quote, value = found.groups()
        if name in ("started_at", "updated_at"):
            ago = time.time() - float(value)
            return f'"{name}": ' + ("NOW" if ago < 5 else f"AGO_{int(ago)}")
        return f'"{name}": {quote}{word_of(value)}{quote}'

    text = re.sub(r'"(started_at|updated_at|pid|process_start_time)": ("?)([0-9.]+)\2', word, text)
    return re.sub(r'"lease_id": "[0-9a-f]{32}"', '"lease_id": "LEASE"', text)


def rights(path):
    return f"{path.stat().st_mode & 0o7777:o}" if path.exists() else None


def claim(case):
    home = Path(tempfile.mkdtemp(dir=HOME))
    file = home / "runtime" / "active_sessions.json"
    if "before" in case:
        file.parent.mkdir()
        file.write_text(with_numbers(case["before"]))
        file.chmod(int(case.get("mode", "644"), 8))
    leases, steps = [], []
    LOG.take()
    for step in case["steps"]:
        lease = answer = None
        if "ends" in step:
            leases[step["ends"]].release()
        elif "writes" in step:
            file.write_text(with_numbers(step["writes"]))
        else:
            lease, answer = active_sessions.try_acquire_active_session(
                session_id=step["route"], surface="gateway:telegram", config={"max_concurrent_sessions": case.get("most")},
                registry_home=home, metadata={
                    "platform": "telegram", "chat_id": step["chat"], "user_id": step.get("user", ""),
                    "live_session_id": step["route"]})
        leases.append(lease)
        steps.append({
            **step, "refusal": answer and str(answer).replace(str(home), "HOME"),
            "after": with_words(file.read_text()) if file.exists() else None,
            "rights": [rights(file), rights(file.parent)],
            "log": [re.sub(r"\bpid=(\d+)", lambda found: "pid=" + word_of(found[1]), line) for line in LOG.take()],
        })
    return {**case, "steps": steps}


try:
    cases = json.loads(Path(CASES).read_text())
    answers = {"limits": [limit(case) for case in cases["limits"]], "claims": [claim(case) for case in cases["claims"]]}
finally:
    OTHER.kill()
    OTHER.wait()
json.dump(answers, sys.stdout, indent=1, ensure_ascii=False)
print()
