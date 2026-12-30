"""Asks Hermes v1.0.8 what a local viewer shows about a tool call, for `display.rs` of the Rust package `ferrmes-tools`.

    tools_display_oracle.py HERMES CASES      prints CASES with new answers

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder. CASES is `crates/tools/tests/hermes/display.json`.

The file has lists of cases. The name of a list says which function answers its cases, and this program writes the
answer of a case to its "expected". To add a case, write it without one. In a text, `%{line %n|300}` is the text
`line %n` 300 times, and `%n` in it is the number of the repeat, from 1.

"inline_diff" has whole edits. Each one runs in a new folder, which its texts name `$T`. The folder of the chat is
`$T/work`, and the home of the person `$T/home`.

    "files"      the files before the edit by their path, relative to `$T/work`. A file is its text, or an object with
                 "text" or "hex", "link" (a link to this path), "folder" (true) or "pipe" (true)
    "tool"       the name of the tool, with its "args"
    "runs"       if true, the real tool of Hermes runs. This program writes its answer to "result", and what it did to
                 "after".
    "reads"      if true, the model reads the file with `read_file` before the call. Without this, `write_file` does not
                 change a file that is there.
    "result"     the answer of the tool
    "after"      the files that are new, changed or gone (null) when the tool is done
    "chat"       the folder of the chat, if it is another one
    "process"    the folder of the gateway, if it is not `$T/work`

"diff_colors" has the colors of skins: the name of a "skin" of Hermes, or the "colors" themselves. This program writes
the colors of a skin of Hermes to "colors". The answer is one short diff with these colors.

The cases are the ones of the tests of Hermes (MIT, see HERMES-LICENSE) and some more.
"""

import json
import logging
import os
import re
import shutil
import sys
import tempfile
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

HERMES, CASES = sys.argv[1:]
sys.path.insert(0, HERMES)

from agent import display
from gateway.local_viewer_events import complete_fields, note_tool_start
from gateway.session_tool_events import bounded_args, bounded_result
from hermes_cli.skin_engine import SkinConfig, load_skin
from tools import terminal_tool
from tools.builtin.files import tool as _file_tools  # brings the tools into the registry
from tools.registry import registry

SOURCE = {
    "source": "NousResearch/hermes-agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE)",
    "commit": "a6a705983d77be85fa50121eb5f7768f4f6c321d",
}
REPEAT = re.compile(r"%\{([^{|}]+)\|(\d+)\}")
SKIN_COLORS = ("banner_dim", "session_label", "session_border", "ui_error", "ui_ok")
SMALL_DIFF = "--- a/app.py\n+++ b/app.py\n@@ -1,2 +1,2 @@\n import os\n-DEBUG = True\n+DEBUG = False\n"


def each_text(value, change):
    if isinstance(value, str):
        return change(value)
    if isinstance(value, list):
        return [each_text(item, change) for item in value]
    if isinstance(value, dict):
        return {change(key): each_text(item, change) for key, item in value.items()}
    return value


def filled(value):
    """The value with each repeated text in full."""

    def repeated(found):
        return "".join(found[1].replace("%n", str(number)) for number in range(1, int(found[2]) + 1))

    return each_text(value, lambda text: REPEAT.sub(repeated, text))


def shortened(value):
    """The value with `%{…|N}` for each text that comes 50 times or more."""

    def short(text):
        found = re.sub(r"([^{|}]{1,60}?)\1{49,}", lambda row: f"%{{{row[1]}|{len(row[0]) // len(row[1])}}}", text)
        assert filled(found) == text
        return found

    return each_text(value, short)


# --- Whole edits ---


def write(path, file):
    if file is None:
        path.unlink()
        return
    file = {"text": file} if isinstance(file, str) else file
    path.parent.mkdir(parents=True, exist_ok=True)
    if "link" in file:
        path.symlink_to(file["link"])
    elif "folder" in file:
        path.mkdir()
    elif "pipe" in file:
        os.mkfifo(path)
    else:
        path.write_bytes(bytes.fromhex(file["hex"]) if "hex" in file else file["text"].encode())


def texts_of(root):
    """The text of each file of the case."""
    files = [path for path in Path(root).rglob("*") if path.is_file()]
    return {os.path.relpath(path, f"{root}/work"): path.read_bytes().decode() for path in sorted(files)}


def run_tool(name, args, session_id):
    return registry.get_entry(name).handler(args, task_id=session_id)


def inline_diff(case):
    root = os.path.realpath(tempfile.mkdtemp())
    here = each_text(filled(case), lambda text: text.replace("$T", root))
    work, home = Path(root, "work"), Path(root, "home")
    session_id = Path(root).name
    turn = SimpleNamespace(_ctx=SimpleNamespace(session_id=session_id))
    try:
        for folder in (work, home, Path(root, "other")):
            folder.mkdir()
        for path, file in here.get("files", {}).items():
            write(work / path, file)
        os.chdir(here.get("process", work))
        terminal_tool.record_session_cwd(session_id, here.get("chat", str(work)))
        with mock.patch.dict(os.environ, {"HOME": str(home)}):
            if case.get("reads"):
                run_tool("read_file", {"path": here["args"]["path"]}, session_id)
            note_tool_start(turn, "call_1", here["tool"], here["args"])
            if case.get("runs"):
                old = texts_of(root)
                result = run_tool(here["tool"], here["args"], session_id)
                new = texts_of(root)
                changed = {name: new.get(name) for name in sorted(old | new) if old.get(name) != new.get(name)}
                done = each_text([result, changed], lambda text: text.replace(root, "$T"))
                case["result"], case["after"] = shortened(done)
                here["result"] = result
            else:
                for path, file in here.get("after", {}).items():
                    write(work / path, file)
            fields = complete_fields(turn, "call_1", here["tool"], here["args"], here["result"])
    finally:
        os.chdir("/")
        terminal_tool.cleanup_all_environments()  # the next case has a shell of its own
        shutil.rmtree(root)
    return each_text(fields["inline_diff"], lambda text: text.replace(root, "$T"))


def diff_colors(case):
    if "skin" in case:
        colors = load_skin(case["skin"]).colors
        case["colors"] = {name: colors[name] for name in SKIN_COLORS if name in colors}
    turn, result = SimpleNamespace(), json.dumps({"success": True, "diff": SMALL_DIFF})
    with (
        mock.patch.object(display, "_get_skin", lambda: SkinConfig(name="", colors=case["colors"])),
        mock.patch.object(display, "_diff_colors_cached", None),
    ):
        return complete_fields(turn, "call_1", "patch", {}, result)["inline_diff"]


# --- The answers ---


def preview(case):
    return display.build_tool_preview(case["tool"], filled(case["args"]), case.get("max_len", 0))


ANSWERS = {
    "bounded_args": lambda case: bounded_args(filled(case["args"])),
    "bounded_result": lambda case: bounded_result(filled(case["result"]), case["is_error"]),
    "build_tool_preview": preview,
    "terminal_preview": lambda case: preview({"tool": "terminal", "args": case}),
    "inline_diff": inline_diff,
    "diff_colors": diff_colors,
}


def answered(name, case):
    case = {key: value for key, value in case.items() if key != "expected"}
    expected = shortened(ANSWERS[name](case))
    return case | {"expected": expected}


def main():
    logging.disable()
    parts = [f'"_meta": {json.dumps(SOURCE)}']
    for name, cases in json.loads(Path(CASES).read_text("utf-8")).items():
        if name != "_meta":
            # One line for each case keeps the difference between two versions of the file short.
            lines = [json.dumps(answered(name, case), ensure_ascii=False) for case in cases]
            parts.append(f'"{name}": [\n' + ",\n".join(lines) + "\n]")
    text = "{\n" + ",\n".join(parts) + "\n}\n"
    # A file can have half of a surrogate pair only as `\\ud83d`.
    text = re.sub("[\ud800-\udfff]", lambda half: f"\\u{ord(half[0]):04x}", text)
    # The file is public.
    for folder in (str(Path.home()), tempfile.gettempdir()):
        assert folder not in text, f"an answer has the path {folder}"
    sys.stdout.write(text)


if __name__ == "__main__":
    CASES = os.path.abspath(CASES)
    main()
