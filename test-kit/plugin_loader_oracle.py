#!/usr/bin/env python3
"""Records how the plugin loader of Hermes v1.0.8 handles the homes in `crates/plugins/tests/hermes/cases.json`.

    python plugin_loader_oracle.py HERMES CASES > ANSWERS

Each case is a temporary home without an account. It gets a new Python process, no plugin of Hermes and no network. The
answer has the list of plugins, the number of functions for each hook, the lines in the log, and what the plugins wrote
in the file `ran` of their home. `context` has the public names of the `ctx` that a plugin gets.
"""

import json
import logging
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path


def record(home: Path, case: dict) -> dict:
    lines = []

    class Handler(logging.Handler):
        def emit(self, line: logging.LogRecord) -> None:
            lines.append([line.levelname, line.getMessage()])

    logger = logging.getLogger("hermes_cli.plugins")
    logger.setLevel(logging.INFO)
    logger.addHandler(Handler())
    from hermes_cli.plugins import PluginManager

    manager = PluginManager()
    try:
        manager.discover_and_load()
        error = None
    except BaseException as raised:
        error = type(raised).__name__
    if case.get("late"):  # a plugin that took too long goes on now
        (home / "go").touch()
        while not (home / "done").exists():
            time.sleep(0.01)
    ran = home / "ran"
    return {
        "error": error,
        "plugins": manager.list_plugins(),
        "hooks": {name: len(callbacks) for name, callbacks in sorted(manager._hooks.items())},
        "log": lines,
        "ran": ran.read_text().splitlines() if ran.exists() else [],
    }


def main() -> None:
    hermes, cases = Path(sys.argv[1]).resolve(), json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
    answers = {}
    for name, case in cases.items():
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder).resolve() / "home"
            for path, text in case["files"].items():
                file = home / path
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(text, encoding="utf-8")
            closed = home / case["closed"] if "closed" in case else None
            if closed:
                closed.chmod(0)
            (Path(folder) / "none").mkdir()
            environment = {
                "PATH": os.environ["PATH"], "HOME": folder, "HERMES_HOME": str(home), "PYTHONPATH": str(hermes),
                "HERMES_BUNDLED_PLUGINS": f"{folder}/none", "HERMES_MANAGED_DIR": f"{folder}/none",
                "PYTHONDONTWRITEBYTECODE": "1",
            }
            if "safe_mode" in case:
                environment["HERMES_SAFE_MODE"] = case["safe_mode"]
            result = subprocess.run(
                [sys.executable, __file__, "case", json.dumps(case)], env=environment, cwd=folder, text=True,
                stdout=subprocess.PIPE, check=True)
            if closed:
                closed.chmod(0o700)
            answers[name] = json.loads(result.stdout.replace(str(home), "<home>"))
    context = subprocess.run(
        [sys.executable, "-c", "import json; from hermes_cli.plugins import PluginContext as c;"
         "print(json.dumps([name for name in dir(c) if not name.startswith('_')]))"],
        env=environment, text=True, stdout=subprocess.PIPE, check=True)
    print(json.dumps({"context": json.loads(context.stdout), "cases": answers}, indent=1, ensure_ascii=False))


if sys.argv[1] == "case":
    # A plugin that hangs would keep the process.
    print(json.dumps(record(Path(os.environ["HERMES_HOME"]), json.loads(sys.argv[2]))), flush=True)
    os._exit(0)
main()
