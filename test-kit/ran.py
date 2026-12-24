#!/usr/bin/env python3
"""Records which functions of Hermes run in a real gateway, and writes them into `lists/ran.tsv`.

usage: ran.py [-k NAME] [-j N] [FERRMES]

This runs the cases of `oracle/` and the requests below with the gateway of Hermes. In each program of Hermes the module
`sys.monitoring` of Python reports the first call of each function of the gateway. The list has one line for each
function that ran, with the number of the cases in which it ran, so it shows what each gateway needs and what is rare.

A function that is not in the list can still run in a gateway. `not_reached.py` finds those that cannot.
With a ferrmes program, the cases run with it in the place of the gateway, and `lists/ran_in_python.tsv` gets the
functions that Python still runs. The others of `lists/ran.tsv` are in Rust, alone or as a part of a larger function.
`-k` runs only the cases with this text in the name, and prints the list. It does not write it.
"""
import argparse
import ast
import collections
import concurrent.futures as cf
import contextlib
import sys
import tempfile
from pathlib import Path

from pieces import HERMES, KIT, method

sys.path.insert(0, str(KIT / "oracle"))
import oracle  # noqa: E402
import world as worlds  # noqa: E402

LIST = KIT / "lists" / "ran.tsv"
HEAD = "# test-kit/ran.py writes this list: the functions that ran in real gateways, and in how many of {} cases.\n"
LEFT = KIT / "lists" / "ran_in_python.tsv"
HEAD_OF_LEFT = "# test-kit/ran.py FERRMES writes this list: the functions that Python still ran with ferrmes, and in how many of {} cases.\n"
FOLDERS = ("gateway", "tui_gateway", "plugins/platforms")
# Python loads this in each program of Hermes, and then the module with the same name that it hides.
RECORDER = '''
import importlib.util, os, sys
from pathlib import Path

HERE = Path(__file__).parent
FOLDERS = tuple(f"{os.environ['RAN_HERMES']}/{folder}/" for folder in %r)
log = open(f"{os.environ['RAN_INTO']}/{os.getpid()}", "a", buffering=1)


def started(code, _):
    # Python has a function with this name for the types of the parameters of each function. `inspect` calls it.
    if code.co_filename.startswith(FOLDERS) and code.co_name != "__annotate__":
        log.write(f"{code.co_filename}\\t{code.co_firstlineno}\\n")
    return sys.monitoring.DISABLE


sys.monitoring.use_tool_id(4, "ran")
sys.monitoring.register_callback(4, sys.monitoring.events.PY_START, started)
sys.monitoring.set_events(4, sys.monitoring.events.PY_START)
for folder in map(Path, sys.path):
    if folder != HERE and (folder / "sitecustomize.py").exists():
        spec = importlib.util.spec_from_file_location("hidden_sitecustomize", folder / "sitecustomize.py")
        spec.loader.exec_module(importlib.util.module_from_spec(spec))
        break
''' % (FOLDERS,)
# What a terminal asks for, and no case of `oracle/` has it: before the first message, and after it.
BEFORE = (
    ("billing.state", {}), ("usage.bars", {}), ("subscription.state", {}), ("subscription.preview", {}),
    ("subscription.change", {}), ("subscription.upgrade", {}), ("billing.charge", {}), ("billing.charge_status", {}),
    ("billing.auto_reload", {}), ("billing.keep_going_on_credits", {}), ("browser.manage", {"action": "status"}),
    ("connectors.list", {}), ("connectors.accounts", {}), ("connectors.accounts.rename", {}),
    ("connectors.accounts.remove", {}), ("delegation.status", {}), ("i18n.languages", {}),
    ("i18n.catalog", {"lang": "de"}), ("image.render", {"path": "/none.png", "cols": 10, "rows": 5}),
    ("learning.frames", {}), ("learning.detail", {"id": "x"}), ("learning.edit", {"id": "x", "content": "y"}),
    ("learning.delete", {"id": "x"}), ("model.save_key", {}), ("model.disconnect", {}),
    ("paste.collapse", {"text": "a\nb"}), ("pet.cells", {}), ("pet.gallery", {"localOnly": True}), ("pet.info", {}),
    ("pet.info.meta", {}), ("pet.select", {}), ("plugins.manage", {"action": "list"}), ("session.most_recent", {}),
    ("shared_metrics.slash_command", {"command": "help"}),
    ("shared_metrics.startup_latency", {"elapsed_ms": 5, "launch_id": "a"}), ("skills.manage", {"action": "list"}),
    ("spawn_tree.save", {"session_id": "a", "subagents": [{"id": "1"}]}), ("spawn_tree.list", {"session_id": "a"}),
    ("spawn_tree.load", {"path": "/none"}), ("system.battery", {}), ("tools.configure", {"action": "list"}),
    ("reload.env", {}), ("agents.list", {}), ("complete.path", {"word": "./"}),
)
AFTER = (
    ("terminal.resize", {"cols": 100}), ("session.history", {}), ("session.status", {}), ("session.usage", {}),
    ("session.context_breakdown", {}), ("session.list", {}), ("session.title", {"title": "T"}), ("commands.catalog", {}),
    ("complete.slash", {"text": "/mo"}), ("complete.path", {"word": "@"}), ("config.get", {"key": "full"}),
    ("config.set", {"key": "details_mode", "value": "full"}), ("model.options", {}), ("slash.exec", {"command": "/help"}),
    ("slash.exec", {"command": "/status"}), ("slash.exec", {"command": "/tools"}), ("slash.exec", {"command": "/skills"}),
    ("command.dispatch", {"name": "help", "arg": ""}),
    ("plugins.manage", {"action": "toggle", "name": "none", "enabled": True}),
    ("skills.manage", {"action": "inspect", "query": "docx"}), ("tools.configure", {"action": "disable", "names": ["web"]}),
    ("tools.configure", {"action": "enable", "names": ["web"]}),
    ("model.save_key", {"slug": "openrouter", "api_key": "test-key-not-real"}), ("model.disconnect", {"slug": "openrouter"}),
    ("session.undo", {}), ("session.compress", {}), ("session.branch", {}), ("shell.exec", {"command": "true"}),
    ("process.list", {}), ("rollback.list", {}), ("browser.manage", {"action": "disconnect"}), ("session.interrupt", {}),
    ("session.close", {}),
)


def what_a_terminal_asks(command):
    with contextlib.closing(worlds.World(command, {"Hello": {"text": "Hi."}})) as world:
        client = world.start().connect()
        chat = client.chat()
        for name, params in BEFORE:
            client.call(name, **params)
        client.ask(chat, "Hello")
        client.event("message.complete")
        for name, params in AFTER:
            client.call(name, **{"session_id": chat, **params})


def names(path):
    """The functions of a module, by the line where each one begins. A function in a function is a part of the outer one."""
    todo, found = [("", node) for node in ast.parse(path.read_text()).body], {}
    while todo:
        owner, node = todo.pop()
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            line = min(part.lineno for part in (node, *node.decorator_list))
            found[line] = owner + (node.name if node.name != "_" else method(node))
        elif isinstance(node, (ast.ClassDef, ast.If, ast.Try)):
            owner += f"{node.name}." if isinstance(node, ast.ClassDef) else ""
            todo += [(owner, part) for part in node.body]
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("-k", default="", help="only the cases with this text in the name")
    parser.add_argument("-j", type=int, default=3)
    parser.add_argument("ferrmes", nargs="?")
    options = parser.parse_args()
    command = [str(Path(options.ferrmes).absolute() if options.ferrmes else worlds.HERMES / "hermes")]
    cases = {**oracle.cases(), "what_a_terminal_asks": what_a_terminal_asks}
    cases = {name: case for name, case in cases.items() if options.k in name}
    assert cases, "no case has this name"
    ran = collections.Counter()
    with tempfile.TemporaryDirectory(prefix="ran.") as top, cf.ThreadPoolExecutor(options.j) as pool:
        top = Path(top)
        (top / "sitecustomize.py").write_text(RECORDER)
        of_world, now = worlds.World.env, worlds.threading.local()

        def env(world):
            old = of_world(world)
            path = ":".join(filter(None, (str(top), old.get("PYTHONPATH"))))
            return {**old, "PYTHONPATH": path, "RAN_HERMES": str(HERMES.resolve()), "RAN_INTO": str(world.recorded)}

        def run(name, case):
            now.folder = top / name
            now.folder.mkdir()
            result = oracle.run(case, command)
            return result["failed"][-1] if type(result) is dict and "failed" in result else None

        start = worlds.World.__init__

        def init(world, *args, **more):
            world.recorded = now.folder
            start(world, *args, **more)

        worlds.World.env, worlds.World.__init__ = env, init
        for name, job in [(name, pool.submit(run, name, case)) for name, case in cases.items()]:
            if problem := job.result():
                print(f"{name} failed: {problem}", file=sys.stderr)
            ran.update({line for file in (top / name).iterdir() for line in file.read_text().splitlines()})
    lines, modules = [], {}
    for place, count in ran.items():
        path, line = place.split("\t")
        if path not in modules:
            modules[path] = names(Path(path))
        if name := modules[path].get(int(line)):
            module = Path(path).relative_to(HERMES.resolve()).with_suffix("").as_posix().removesuffix("/__init__")
            lines.append(f"{module.replace('/', '.')}:{name}\t{count}\n")
    text = (HEAD_OF_LEFT if options.ferrmes else HEAD).format(len(cases)) + "".join(sorted(lines))
    if options.k:
        print(text, end="")
    else:
        (LEFT if options.ferrmes else LIST).write_text(text)
    print(f"{len(lines)} functions ran", file=sys.stderr)


if __name__ == "__main__":
    main()
