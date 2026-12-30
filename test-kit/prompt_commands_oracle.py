"""Records what Hermes v1.0.8 answers to the commands that show or change the system text of a chat.

    prompt_commands_oracle.py HERMES hints        prints the texts of its plugins about their channels
    prompt_commands_oracle.py HERMES size CASES   prints CASES with new answers of `hermes prompt-size`

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. The hints go to `crates/prompt/src/plugin_hints.json`, and CASES is
`tests/fixtures/prompt_size.json`.

A case of `size` runs the real command in a home of its own:

    "args"      the words after `prompt-size`
    "config"    more sections of config.yaml. The usual ones are in "config" of the file.
    "files"     the files of the person by their path. The command runs in the folder `work`, and `.hermes` is the home of
                Hermes. A file is its text, or a pair of a line and how many times the file has it
    "env"       more variables
    "cwd"       the folder that the system text must name, if it is not `work`

The answer has the exit code and both outputs. The system text names the day and the computer. So the answer has the size
of the rest of the text, and `x` for the size where the output is not JSON.
"""

import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}
# A new home of Hermes starts programs that get its tools from the network and stay. No case needs them.
ENTRY = """
from hermes_cli import boot_bootstrap, main
boot_bootstrap.maybe_run_boot_bootstrap = lambda *_: None
main._recover_update_debts_on_startup = lambda: None
main.main()
"""
OWN_PART = """
import time
from agent.prompt_builder import build_environment_hints
print(build_environment_hints() + time.strftime("%A, %B %d, %Y"), end="")
"""
# The system text names some folders, so the path of the person's folder has this size on each computer.
PATH_SIZE = 100
# Each case is a whole Hermes, and the computer has other work.
AT_ONCE = 4


def hints(hermes):
    sys.path.insert(0, hermes)
    from gateway.platform_registry import platform_registry
    from hermes_cli.plugins import discover_plugins

    discover_plugins()
    return {
        entry.name: {"hint": entry.platform_hint, "notes": dict(entry.platform_hint_tool_notes or {})}
        for entry in sorted(platform_registry.all_entries(), key=lambda entry: entry.name)
    }


def end_programs(home):
    """Ends each program that Hermes left running for this home."""
    word = f"HERMES_HOME={home}".encode()

    def left():
        for folder in Path("/proc").glob("[0-9]*"):
            try:
                if word in (folder / "environ").read_bytes().split(b"\0"):
                    yield int(folder.name)
            except OSError:
                continue

    for number in [signal.SIGTERM, signal.SIGKILL]:
        for process in left():
            os.kill(process, number)
        for _ in range(50):
            if not any(left()):
                return
            time.sleep(0.1)


def size(hermes, usual, case):
    with tempfile.TemporaryDirectory() as folder:
        user = Path(folder).resolve()
        user /= "u" * (PATH_SIZE - len(str(user)) - 1)
        home = user / ".hermes"
        files = {".hermes/config.yaml": json.dumps({**usual, **case.get("config", {})}), **case.get("files", {})}
        for name, text in files.items():
            path = user / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text if isinstance(text, str) else text[0] * text[1])
        work = user / "work"
        work.mkdir(exist_ok=True)
        environment = {
            "HOME": str(user), "HERMES_HOME": str(home), "PATH": os.environ["PATH"], "LANG": "C.UTF-8", "TZ": "UTC",
            "COLUMNS": "80", "PYTHONPATH": hermes, "PYTHONDONTWRITEBYTECODE": "1",
        }

        def run(entry, args, more):
            command = [sys.executable, "-c", entry, *args]
            return subprocess.run(command, cwd=work, env=environment | more, capture_output=True, text=True, timeout=120)

        try:
            answer = run(ENTRY, ["prompt-size", *case["args"]], case.get("env", {}))
            part = run(OWN_PART, [], {"TERMINAL_CWD": str(user / case.get("cwd", "work"))}).stdout
        finally:
            end_programs(home)
    return {"code": answer.returncode, "stdout": without(answer.stdout, part), "stderr": answer.stderr}


def without(text, part):
    """The output for a system text without this part of it."""
    start = text.find("{\n")
    if start < 0:
        return re.sub(r"(?m)^(  System prompt total :|    volatile .*:).*", r"\1 x", text)
    answer = json.loads(text[start:])
    chars, size = len(part), len(part.encode())
    volatile = answer["sections"][2]
    answer["sections"][2] = [volatile[0], volatile[1] - chars, volatile[2] - size]
    total = answer["system_prompt"]
    answer["system_prompt"] = {"chars": total["chars"] - chars, "bytes": total["bytes"] - size}
    return text[:start] + json.dumps(answer, indent=2, ensure_ascii=False) + "\n"


def sizes(hermes, path):
    data = json.loads(Path(path).read_text())
    with ThreadPoolExecutor(AT_ONCE) as pool:
        answers = pool.map(lambda case: size(hermes, data["config"], case), data["cases"])
        cases = [{**case, "answer": answer} for case, answer in zip(data["cases"], answers)]
    return SOURCE | {"config": data["config"], "cases": cases}


if __name__ == "__main__":
    hermes, part, *cases = sys.argv[1:]
    answers = {"hints": hints, "size": sizes}[part](str(Path(hermes).resolve()), *cases)
    print(json.dumps(answers, indent=1, ensure_ascii=False))
