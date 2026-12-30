"""Records which rules Hermes v1.0.8 adds to the results of tools that touch a folder below the work folder.

    subdirectory_hints_oracle.py HERMES CASES   prints CASES with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md). CASES is
`crates/prompt/tests/hermes/subdirectory_hints.json`.

Each case has a folder of its own, FOLDER in its texts, and a real `SubdirectoryHintTracker`:

    "files"     what is in the folder. `user` is the home of the person, `home` the one of Hermes, `work` the work folder.
                A value is a text, null for an empty folder, or a map with "link" (its target), "bytes" (as hex), or a
                "text" with "times" and "after" (its end), and maybe its "mode"
    "work", "user"   other names for the work folder and the home of the person
    "calls"     the calls of the model: the name of the tool and its arguments as JSON. A map between them has "files" that
                come later

"answers" has the texts for each call. Hermes takes the folders of one call in a random order, so they are sorted. A long
run of one letter is written as `<COUNT LETTER>`. "log" has the warnings of Hermes.

"homes" has paths, and whether Hermes takes each one for the home of a person or of a container and not for a project. The
home of the person is `/home/me/own`.
"""

import json
import logging
import os
import re
import sys
import tempfile
from pathlib import Path

SOURCE, CASES = os.path.abspath(sys.argv[1]), Path(sys.argv[2])
START = "\n\n[Subdirectory context discovered: "


def write(folder, files):
    for name, about in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        about = {"text": about} if isinstance(about, str) else about
        if about is None:
            path.mkdir(exist_ok=True)
        elif "link" in about:
            path.symlink_to(about["link"].replace("FOLDER", str(folder)))
        elif "bytes" in about:
            path.write_bytes(bytes.fromhex(about["bytes"]))
        elif "text" in about:
            path.write_bytes((about["text"] * about.get("times", 1) + about.get("after", "")).encode())
        if about and "mode" in about:
            path.chmod(int(about["mode"], 8))


def clean(folder, text):
    text = text.replace(str(folder), "FOLDER").replace(str(folder)[1:], "FOLDER")
    return re.sub(r"(.)\1{99,}", lambda run: f"<{len(run[0])} {run[1]}>", text)


def play(folder, case):
    from agent.subdirectory_hints import SubdirectoryHintTracker

    for name in ("user", "home", "work"):
        (folder / name).mkdir()
    write(folder, case["files"])
    os.environ["HOME"] = str(folder / case.get("user", "user"))
    os.environ["HERMES_HOME"] = str(folder / "home")
    log = []
    handler = logging.Handler(logging.WARNING)
    handler.emit = lambda line: log.append(clean(folder, line.getMessage()))
    logging.getLogger().addHandler(handler)
    try:
        tracker = SubdirectoryHintTracker(working_dir=str(folder / case.get("work", "work")))
        answers = []
        for call in case["calls"]:
            if isinstance(call, dict):
                write(folder, call["files"])
                continue
            name, arguments = call
            text = tracker.check_tool_call(name, json.loads(arguments.replace("FOLDER", str(folder)))) or ""
            first, *rest = text.split(START)
            assert not first
            answers.append(sorted(clean(folder, START + one) for one in rest))
    finally:
        logging.getLogger().removeHandler(handler)
        for path in folder.rglob("*"):
            if path.is_dir() and not path.is_symlink():
                path.chmod(0o700)
    return {"answers": answers} | ({"log": log} if log else {})


def main():
    sys.path.insert(0, SOURCE)
    file = json.loads(CASES.read_text())
    for case in file["cases"]:
        with tempfile.TemporaryDirectory(prefix="hints-") as folder:
            case.pop("log", None)
            case.update(play(Path(folder).resolve(), case))
    os.environ["HOME"] = "/home/me/own"
    from agent.subdirectory_hints import _is_home_like_working_dir

    file["homes"] = {path: _is_home_like_working_dir(Path(path)) for path in file["homes"]}
    print(json.dumps(file, indent=1, ensure_ascii=False))


if __name__ == "__main__":
    main()
