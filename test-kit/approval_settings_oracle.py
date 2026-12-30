"""Records how Hermes v1.0.8 writes the choices about permissions into config.yaml.

    approval_settings_oracle.py HERMES CASES   prints CASES with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md). CASES is
`tests/gateway/agent/approval_settings.json`.

Each case has a home of its own:

    "config"    the text of config.yaml, or null for no file. Its mode is 640
    "mode"      the word after `/approvals`, or
    "always"    what a person allowed for all later chats in this process
    "other_layout"  true if Hermes also changes lines that have nothing to do with the choice. ferrmes leaves them

The answer has the text and the mode of config.yaml after it, and "text", which is what `/approvals` says.
"""

import json
import multiprocessing
import os
import sys
import tempfile
from pathlib import Path


def answer(case):
    from approval import gate
    from hermes_cli.approval_mode import run_approval_mode_command

    if "always" in case:
        gate.load_permanent_allowlist()
        gate.save_permanent_allowlist(gate.load_permanent_allowlist() | set(case["always"]))
        return {}
    return {"text": run_approval_mode_command(case["mode"]).message}


def run(source, case, home):
    os.environ["HERMES_HOME"] = os.environ["HOME"] = home
    sys.path.insert(0, source)
    config = Path(home, "config.yaml")
    if case["config"] is not None:
        config.write_bytes(case["config"].encode())
        config.chmod(0o640)
    result = answer(case)
    return result | {"config": config.read_bytes().decode(), "mode": f"{config.stat().st_mode & 0o7777:o}"}


def main():
    source, path = sys.argv[1:]
    file = json.loads(Path(path).read_text())
    # Hermes reads the home once for each process.
    context = multiprocessing.get_context("spawn")
    with context.Pool(8, maxtasksperchild=1) as pool, tempfile.TemporaryDirectory() as folder:
        jobs = []
        for number, case in enumerate(file["cases"]):
            home = Path(folder, str(number))
            home.mkdir()
            jobs.append(pool.apply_async(run, (os.path.abspath(source), case, str(home))))
        for case, job in zip(file["cases"], jobs):
            case["answer"] = job.get()
    print(json.dumps(file, indent=1, ensure_ascii=False))


if __name__ == "__main__":
    main()
