"""Asks the file tools of Hermes v1.0.8 what is right for the Rust package `ferrmes-file-tools`.

    file_tools_oracle.py HERMES RIPGREP answers FILE    prints FILE with new answers

HERMES is the folder with the source of Hermes, and RIPGREP the ripgrep that it uses (`ripgrep.sh` of the package prints
its path). Run it with the Python of the test environment (see README.md). FILE is one of
`crates/file-tools/tests/hermes/*.json`.

Each case runs in a new folder, which its texts name `$T`. It has the folder of the chat, `$T/work`, and the home of the
person, `$T/home`. This program writes what Hermes did to "expected": "answers" has the text of each call (of a long one
only the start, the end and the SHA-256), or the error that the tool raised, and "files" has each file that is new,
changed or gone (null) at the end. To add a case, write it without "expected". Its JSON is that of Python: a text can have
half of a surrogate pair, such as `\\ud800`, and a number can be `NaN` or very large. An error of Python that says where such
a half stands in a path counts from the end of the folder: `$T+5`. In a search without ripgrep it counts from the start of
the script around the command. That script has the folder of the chat too, so give such a search no other path below `$T`.
It also has the numbers of three open files, which have two digits here, as in a Hermes with a gateway.

    "files"      the files of the case by their path, relative to `$T/work`. Each one is one second newer than the one
                 before it. A file is its text, or an object with
                 "text", "hex", "link" (a link to this path), "folder" or "pipe" (true)
                 "times"   how often the text repeats
                 "mode"    the permissions, such as "755"
    "env"        variables of the environment. One with the value null does not exist.
    "config"     the configuration of Hermes
    "person"     what the person says to each question: "yes", "no" or "late" (no answer in time). With "unreachable",
                 the question cannot be sent to a chat, and with "gone" something takes it back before the answer. "cause"
                 says why then. Without "person", there is nobody to ask.
    "platform"   where the person is, such as "telegram". Without it, in a terminal.
    "ripgrep"    false if the computer has none
    "any_order"  a search runs on many threads, so the order of the lines in its answers is by chance
    "steps"      what happens, in this order:
                 "tool", "args"    a call. "task" is the chat, if it is not the usual one. After "stop" seconds, the
                                   person stops it.
                 "feed", "texts"   from now on, another program waits a second before it writes each of these texts into
                                   this pipe. It opens the pipe again for each one. With "first", it opens the pipe at
                                   once and the next step comes a second later.
                 "describe"        no call: the answer is what a model reads about this tool
                 "attach"          no call: the person sends this message, which has references such as `@file:a.txt`. The
                                   answer is the text for the model, or null if nothing changes, or what the person reads
                                   as "refused". "tokens" is how many of them the model takes, if not 200,000. "chat" is
                                   the folder of the chat, if it is not `$T/work`. "open" is a database that Hermes has
                                   open.
                 "write", "text"   another program writes this file, and sets its time to "at" seconds after the last one
                 "remove"          another program deletes this file
                 "other_tool"      a tool that is no file tool runs in this chat
                 "compressed"      this chat is made shorter
                 "forget"          this chat is over
                 "new_shell"       the shell of the chats was quiet for so long that Hermes closes it

The cases follow the tests of Hermes (MIT, see HERMES-LICENSE).
"""

import hashlib
import json
import logging
import mimetypes
import multiprocessing
import os
import re
import shutil
import stat
import sys
import tempfile
import threading
from pathlib import Path
from time import sleep, tzset

START = 1_767_225_600  # 2026-01-01
LONGEST_TEXT = 4000
LONGEST_CASE = 60  # seconds


def write(path: Path, file, time: int) -> None:
    file = {"text": file} if isinstance(file, str) else file
    path.parent.mkdir(parents=True, exist_ok=True)
    if "link" in file:
        path.symlink_to(file["link"])
        return
    if file.get("folder"):
        path.mkdir(exist_ok=True)
    elif file.get("pipe"):
        os.mkfifo(path)
    else:
        content = bytes.fromhex(file["hex"]) if "hex" in file else file["text"].encode()
        path.write_bytes(content * file.get("times", 1))
        os.utime(path, (time, time))
    if "mode" in file:
        path.chmod(int(file["mode"], 8))


def feed(pipe: Path, step: dict) -> None:
    for number, text in enumerate(step["texts"]):
        sleep(0 if number == 0 and step.get("first") else 1)
        try:
            pipe.write_text(text)
        except BrokenPipeError:
            return


def tree(root: Path) -> dict:
    """Each file below `root`, as "files" of "expected" has it."""
    found = {}
    for folder, folders, names in os.walk(root):
        for name in folders + names:
            path = Path(folder, name)
            about = path.lstat()
            key = os.fsencode(path.relative_to(root)).decode(errors="backslashreplace")
            if stat.S_ISLNK(about.st_mode):
                found[key] = {"link": os.readlink(path)}
            elif stat.S_ISREG(about.st_mode):
                mode = f"{stat.S_IMODE(about.st_mode):o}"
                try:
                    content = path.read_bytes()
                except PermissionError:
                    found[key] = {"mode": mode}
                    continue
                try:
                    text = content.decode()
                    is_short = len(text) <= LONGEST_TEXT
                except UnicodeDecodeError:
                    is_short = False
                found[key] = {"mode": mode} | (
                    {"text": text} if is_short else {"sha256": hashlib.sha256(content).hexdigest()}
                )
            elif stat.S_ISDIR(about.st_mode):
                found[key] = {"folder": True, "mode": f"{stat.S_IMODE(about.st_mode):o}"}
            else:
                found[key] = {"pipe": True}
    return found


def fill(value, root: str):
    """Puts the folder of the case into its texts."""
    if isinstance(value, str):
        return value.replace("$T", root)
    if isinstance(value, list):
        return [fill(item, root) for item in value]
    if isinstance(value, dict):
        return {fill(key, root): fill(item, root) for key, item in value.items()}
    return value


def clean(text: str, root: str) -> str:
    """Takes out what is another text in each run. As in a message for a model, U+FFFD stands for half of a letter."""

    def behind(place: re.Match) -> str:
        # The folder of the case has another length in each run.
        number = int(place[0]) - len(root)
        return place[0] if number < 0 else f"$T+{number}"

    text = re.sub(r"(?<= in position )\d+(-\d+)?(?=: surrogates not allowed)",
                  lambda places: re.sub(r"\d+", behind, places[0]), text)
    text = re.sub("[\ud800-\udfff]", "\N{REPLACEMENT CHARACTER}", text.replace(root, "$T"))
    text = re.sub(r"\.hermes-tmp\.[0-9a-f]{12}", ".hermes-tmp.<random>", text)
    # Each computer has it in another folder.
    text = re.sub(r"\S+/bash(?=: line \d+: )", "bash", text)
    text = re.sub(r"\b\d\d:\d\d:\d\d\b", "<time>", text)
    # The list of a folder. Only a file has the time of the case, and the size of a folder is another one on each disk.
    text = re.sub(r"(?!2026-01-01)\b\d{4}-\d\d-\d\d \d\d:\d\d\b", "<time>", text)
    return re.sub(r" *\d+  (<time>  [^\\]+/)", r"<size>  \1", text)


def short(text: str):
    if len(text) <= LONGEST_TEXT:
        return text
    return {"start": text[:500], "end": text[-500:], "sha256": hashlib.sha256(text.encode()).hexdigest()}


def attach(step: dict, root: str):
    from agent import context_references
    from hermes_cli import sqlite_safe_read

    # The types of Python alone, because each computer has other ones in /etc/mime.types.
    mimetypes._db = mimetypes.MimeTypes()
    if "open" in step:
        sqlite_safe_read.track_connection(step["open"])
    folder = step.get("chat", str(Path(root, "work")))
    result = context_references.preprocess_context_references(
        step["attach"], cwd=folder, allowed_root=folder, context_length=step.get("tokens", 200_000))
    if "open" in step:
        sqlite_safe_read.untrack_connection(step["open"])
    if result.blocked:
        return {"refused": clean("\n".join(result.warnings), root)}
    # The number counts the path of the folder of the case too, which has another length in each run.
    text = re.sub(r"\d+(?= tokens\)\n\$T)", "<number>", clean(result.message, root))
    return short(text) if result.expanded else None


def run(case: dict, root: str) -> dict:
    case = fill({key: value for key, value in case.items() if key != "expected"}, root)
    work, home = Path(root, "work"), Path(root, "home")
    work.mkdir()
    home.mkdir()
    hermes_home = home / ".hermes"
    hermes_home.mkdir()
    (hermes_home / "config.yaml").write_text(json.dumps(case.get("config", {})))
    folders = [path for path in os.environ["PATH"].split(":") if not Path(path, "rg").exists()]
    if case.get("ripgrep", True):
        folders.insert(0, str(Path(RIPGREP).parent))
    os.environ.clear()
    os.environ.update({
        "PATH": ":".join(folders), "HOME": str(home), "HERMES_HOME": str(hermes_home), "TERMINAL_CWD": str(work),
        "TZ": "UTC", "LANG": "C.UTF-8"})
    for name, value in case.get("env", {}).items():
        os.environ.pop(name, None)
        if value is not None:
            os.environ[name] = value
    tzset()
    os.umask(0o022)
    os.chdir(work)
    for _ in range(10):
        os.open(os.devnull, os.O_RDONLY)

    time = START
    for path, file in case.get("files", {}).items():
        write(work / path, file, time)
        time += 1

    from approval import gate
    from approval.prompt import Unanswered
    from hermes_cli import config
    from tools import context, terminal_tool
    from tools.builtin.files import tool as file_tool  # brings the tools into the registry
    from tools.builtin.files import search, state, tracking
    from tools.registry import registry

    search._HOME = str(home)  # the module can be older than this case
    # The first read of the configuration makes folders in the home of Hermes. They belong to other parts.
    config.load_config()
    before = tree(Path(root))
    if person := case.get("person"):
        if "platform" in case:

            def ask(request: dict) -> None:
                if person == "unreachable":
                    raise ConnectionError(case["cause"])
                gate.withdraw_gateway_approval("default", request["request_id"], case["cause"])

            gate.register_gateway_notify("default", ask)
        else:
            os.environ["HERMES_INTERACTIVE"] = "1"
            choices = {"yes": "once", "no": "deny", "late": "timeout"}
            choice = choices[person] if person in choices else Unanswered(case["cause"])
            terminal_tool.set_approval_callback(lambda *_, **__: choice)

    answers = []
    for step in case["steps"]:
        if "tool" in step:
            stop = threading.Timer(step.get("stop", 0), context.set_interrupt, (True, threading.get_ident()))
            if "stop" in step:
                stop.start()
            try:
                answer = registry.get_entry(step["tool"]).handler(step["args"], task_id=step.get("task"))
                answers.append(short(clean(answer, root)))
            except Exception as error:
                answers.append({"raised": clean(f"{type(error).__name__}: {error}", root)})
            context.set_interrupt(False)
        elif "describe" in step:
            answers.extend(registry.get_definitions({step["describe"]}))
        elif "attach" in step:
            answers.append(attach(step, root))
        elif "feed" in step:
            threading.Thread(target=feed, args=(work / step["feed"], step), daemon=True).start()
            sleep(1 if step.get("first") else 0)
        elif "write" in step:
            time += step.get("at", 1)
            write(work / step["write"], step, time)
        elif "remove" in step:
            path = work / step["remove"]
            shutil.rmtree(path) if path.is_dir() else path.unlink()
        elif "other_tool" in step:
            tracking.notify_other_tool_call(step["other_tool"])
        elif "compressed" in step:
            tracking.reset_file_dedup(step["compressed"])
        elif "forget" in step:
            state.get_ledger().forget_task(step["forget"])
            tracking.reset_file_dedup(step["forget"])
            tracking._read_tracker.pop(step["forget"], None)
        elif "new_shell" in step:
            terminal_tool._cleanup_inactive_envs(-1)
            assert not terminal_tool._active_environments
        else:
            raise ValueError(f"unknown step {step}")

    # The terminal makes these folders, and the file tools of Hermes run in its shell.
    cache = os.path.relpath(os.path.realpath(os.environ.get("HERMES_HOME", hermes_home)), root) + "/cache"
    is_scratch = re.compile(re.escape(cache) + "(/(scratch|terminal)(/.*)?)?").fullmatch
    found = tree(Path(root))
    after = {path: file for path, file in found.items() if path in before or not is_scratch(path)}
    if cache in found and any(path.startswith(cache + "/") for path in after):
        after[cache] = found[cache]
    changed = {path: after.get(path) for path in sorted(before | after) if before.get(path) != after.get(path)}
    return {"answers": answers, "files": {clean(path, root): file for path, file in changed.items()}}


def answer(case: dict, folder: str) -> dict:
    logging.disable()
    return case | {"expected": run(case, tempfile.mkdtemp(dir=folder))}


def main() -> None:
    data = json.loads(Path(FILE).read_text())
    # A process of its own for each case, because Hermes keeps much in its modules.
    context = multiprocessing.get_context("forkserver")
    context.set_forkserver_preload(["tools.builtin.files.tool", "tools.terminal_tool", "hermes_cli.config"])
    folder = os.path.realpath(tempfile.mkdtemp(prefix="ferrmes-"))
    # Hermes searches in another way below a hidden folder.
    assert "/." not in folder, f"set TMPDIR to a folder that is not hidden, and not to {folder}"
    try:
        with context.Pool(8, maxtasksperchild=1) as pool:
            running = [(case["name"], pool.apply_async(answer, (case, folder))) for case in data["cases"]]
            data["cases"] = []
            for name, case in running:
                try:
                    data["cases"].append(case.get(LONGEST_CASE))
                except Exception as error:
                    raise RuntimeError(f"the case {name!r} has no answer") from error
    finally:
        # Threads of Hermes can write until their process ends.
        os.system(f"chmod -R u+rwX {folder}")
        shutil.rmtree(folder)
    # One line for each case keeps the difference between two versions of the file short.
    about = {key: value for key, value in data.items() if key != "cases"}
    cases = ",\n".join(json.dumps(case, ensure_ascii=False) for case in data["cases"])
    # The file is public. A search above the folder of a case finds the own files of the person who runs this program.
    assert str(Path.home()) not in cases, "an answer has a path of your home folder"
    text = json.dumps(about, ensure_ascii=False)[:-1] + f', "cases": [\n{cases}\n]}}'
    # An argument can have half of a surrogate pair, and UTF-8 has none.
    print(re.sub("[\ud800-\udfff]", lambda half: f"\\u{ord(half[0]):04x}", text))


HERMES, RIPGREP, ACTION, FILE = sys.argv[1:]
sys.path.insert(0, HERMES)
if __name__ == "__main__" and ACTION == "answers":
    main()
