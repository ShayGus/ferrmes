"""Asks Hermes v1.0.8 about the names that `crates/plugin-library` copies.

    CALLS=FOLDER PYTEST_PLUGINS=plugin_oracle python -m pytest TESTS
        records in FOLDER how the tests of Hermes call the copied functions
    python plugin_oracle.py answers HERMES FILE...
        makes the calls in the files again in Hermes, and prints the answers

A file has recorded calls, or it is a file of answers from before. For each function the second command also tries simple
values. It keeps a call only when its answer is the same each time: no clock, no chance, no network, no other program and
no file of this computer. From those calls it keeps each one that reaches a line of the copied code that no kept
call reached.
"""

import errno
import hashlib
import inspect
import json
import os
import platform
import pwd
import random
import re
import signal
import subprocess
import sys
import tempfile
from collections import defaultdict
from collections.abc import Iterable
from datetime import UTC, datetime
from pathlib import Path

CRATE = Path(__file__).resolve().parents[1] / "crates/plugin-library"
sys.path.insert(0, str(CRATE / "tests"))
import cases  # noqa: E402

LONGEST = 3000  # letters of one call
cases.SECONDS = 3  # A call that takes longer waits for something that is not there.
MONITOR = 4
events = sys.monitoring.events
# These texts look like real keys, and GitHub refuses a push that has one.
SECRET = re.compile(r"sk-[\w-]{12}|gh[pousr]_|github_pat|xox[a-z]-|xapp-|AKIA|ASIA|AIza|ya29|-----BEGIN|eyJ[\w-]{8}|hf_\w{8}|"
                    r"glpat|SG\.|[srp]k_(live|test)|whsec|AC[0-9a-f]{32}|\d{8,}:[\w-]{30}|npm_|pypi-|tskey|dop_v1|xai-\w{8}")
SIMPLE = [None, "", "a", "Two words\nand a line", "https://example.com/a?b=c#d", "/a/b.txt", "1.0.8", 0, 1, -1, 2.5, True, [],
          ["a", "b"], {}, {"a": 1, "b": "c"}, [{"role": "user", "content": "hello"}]]
TRIES = 30
ASKED = ("name", "args", "named", "two_profiles")
FOLDERS = (sys.prefix, sys.base_prefix, pwd.getpwuid(os.getuid()).pw_dir)
# The answer depends on what the other modules of Hermes did when Python imported them, or on the files that are open.
NOT_ALONE = {"hermes_cli.config:_HERMES_HOME_ENSURED", "hermes_cli.config:ensure_hermes_home",
             "hermes_cli._early_recovery:_claim_recovery_lock",
             "hermes_cli.config:_LAST_EXPANDED_CONFIG_BY_PATH", "hermes_cli.config_backend:_BOOTSTRAPPED",
             "hermes_constants:_HOME_KEY_CACHE", "hermes_constants:_default_hermes_root_memo",
             "pm.filesystem:lock_fd", "pm.filesystem:lock_path", "pm.plugin_declarations:_PARSED_MANIFESTS"}
# Copied modules import these from a module where ferrmes has a version of its own, or an own version fills them.
OWN_VERSIONS = {"hermes_cli.config:_env_ref_lookup", "hermes_cli.left_core_migration:legacy_plugin_alias",
                "hermes_cli.left_core_migration:legacy_plugin_keys",
                "hermes_cli.plugins_settings.fields:save_plugin_setting", "pm:ensure", "pm:get_package",
                "pm:lazy_installs_allowed", "pm:sync_venv", "pm.install:get_package", "pm.registry:_packages"}
# These are copied, but they call the plugin manager, the catalog, the settings or the tools of ferrmes, or they name or
# read the folder of the program. The test of the library has none of these.
OWN_BEHIND = {"hermes_cli.middleware:_run_execution_chain", "hermes_cli.middleware:apply_llm_request_middleware",
              "hermes_cli.middleware:run_tool_execution_middleware", "hermes_cli.plugin_identity:_bundled_dirs",
              "hermes_cli.plugins:ainvoke_hook", "hermes_cli.plugins:get_bundled_plugins_dir",
              "hermes_cli.plugins:has_hook", "hermes_cli.plugins:has_middleware", "hermes_cli.plugins:invoke_hook",
              "hermes_cli.plugins:invoke_middleware", "hermes_cli.plugins_cmd:_config_str",
              "hermes_cli.plugins_cmd:_refuse_recalled_entry", "hermes_cli.plugins_cmd_catalog:refuse_if_installed_removed",
              "pm.environments:project_python", "pm.environments:selected_venv", "pm.extras:declined_extras_path",
              "pm.lock:_with_history", "pm.lock:install_owner", "pm.nix_admission:nix_package",
              "pm.paths:runtime_facts_path", "pm.plugin_declarations:_canonical_core_root",
              "pm.plugin_declarations:_core_declared_extras", "pm.plugin_declarations:_resolve_base_closure",
              "pm.registry:_builtins_loaded", "pm.registry:all_packages", "pm.workspace:selected_plugin_dir"}


def copied_names() -> dict[str, set[str]]:
    modules = json.loads((CRATE / "library/names.json").read_text(encoding="utf-8"))["modules"]
    return {name: set(entry.get("copied", "").split()) for name, entry in modules.items() if entry.get("copied")}


# ---------------------------------------------------------------------------------------------------------------------
# Recording


class Recorder:
    def __init__(self, folder: Path, root: Path):
        self.folder, self.root = folder, root
        self.copied = copied_names()
        self.calls: dict[str, dict[str, dict]] = defaultdict(dict)

    def start(self, code, _offset):
        name = self.name_of(code)
        if name is None:
            return sys.monitoring.DISABLE
        known = self.calls[name]
        if len(known) >= 60:
            return sys.monitoring.DISABLE
        frame = sys._getframe(1)
        try:
            call = self.call_of(code, frame.f_locals)
            text = json.dumps(call)
        except Exception:  # a value that cannot be saved
            return None
        if len(text) <= LONGEST and not SECRET.search(text):
            known.setdefault(hashlib.sha256(text.encode()).hexdigest(), {"name": name, **call})
        return None

    def name_of(self, code) -> str | None:
        try:
            path = Path(code.co_filename).relative_to(self.root)
        except ValueError:
            return None
        parts = path.with_suffix("").parts
        module = ".".join(parts[:-1] if parts[-1] == "__init__" else parts)
        return f"{module}:{code.co_qualname}" if code.co_qualname in self.copied.get(module, ()) else None

    @staticmethod
    def call_of(code, values: dict) -> dict:
        count = code.co_argcount
        names = code.co_varnames
        args = [values[name] for name in names[:count]]
        index = count + code.co_kwonlyargcount
        named = {name: values[name] for name in names[count:index]}
        if code.co_flags & inspect.CO_VARARGS:
            args += values[names[index]]
            index += 1
        if code.co_flags & inspect.CO_VARKEYWORDS:
            named |= values[names[index]]
        # The folder of a test has another name each time.
        text = json.dumps({"args": cases.encode(args), "named": cases.encode(named)["dict"]})
        return json.loads(re.sub(r"/tmp/pytest-of-[^/\"]+/pytest-\d+/", "/tmp/test/", text))

    def save(self) -> None:
        self.folder.mkdir(parents=True, exist_ok=True)
        calls = [call for known in self.calls.values() for call in known.values()]
        if calls:
            (self.folder / f"{os.getpid()}-{random.getrandbits(32)}.json").write_text(json.dumps(calls))


def pytest_configure(config) -> None:
    config.recorder = Recorder(Path(os.environ["CALLS"]), Path(config.rootpath))
    sys.monitoring.use_tool_id(MONITOR, "plugin_oracle")
    sys.monitoring.register_callback(MONITOR, events.PY_START, config.recorder.start)
    sys.monitoring.set_events(MONITOR, events.PY_START)


def pytest_unconfigure(config) -> None:
    sys.monitoring.set_events(MONITOR, 0)
    config.recorder.save()


# ---------------------------------------------------------------------------------------------------------------------
# Answers


def simple_calls(name: str) -> list[dict]:
    """Calls with simple values. They reach lines that the tests do not reach, or cannot reach in an empty home."""
    function = cases.find(name)
    if getattr(function, "__module__", None) != name.partition(":")[0]:
        return []
    try:
        parameters = inspect.signature(function).parameters.values()
    except (TypeError, ValueError):
        return []
    needed = [item for item in parameters
              if item.default is item.empty and item.kind not in (item.VAR_POSITIONAL, item.VAR_KEYWORD)]
    chance = random.Random(name)
    tries = [[value] * len(needed) for value in SIMPLE] if needed else [[]]
    if len(needed) > 1:
        tries += [[chance.choice(SIMPLE) for _ in needed] for _ in range(TRIES)]
    calls = []
    for values in tries:
        pairs = [(item, cases.encode(value)) for item, value in zip(needed, values, strict=True)]
        calls.append({"name": name,
                      "args": [value for item, value in pairs if item.kind is not item.KEYWORD_ONLY],
                      "named": [[item.name, value] for item, value in pairs if item.kind is item.KEYWORD_ONLY]})
    return calls


class Lines:
    """The lines of Hermes that a call reaches."""

    def __init__(self, root: Path):
        self.root = str(root) + os.sep
        self.seen: set[str] = set()
        sys.monitoring.use_tool_id(MONITOR, "plugin_oracle")
        sys.monitoring.register_callback(MONITOR, events.LINE, self.line)

    def line(self, code, number):
        if code.co_filename.startswith(self.root):
            self.seen.add(f"{code.co_filename[len(self.root):]}:{number}")
        return sys.monitoring.DISABLE

    def of(self, work) -> tuple[object, list[str]]:
        self.seen.clear()
        sys.monitoring.restart_events()
        sys.monitoring.set_events(MONITOR, events.LINE)
        try:
            result = work()
        finally:
            sys.monitoring.set_events(MONITOR, 0)
        return result, sorted(self.seen)


def useful(calls: list[dict], home: Path, root: Path) -> list[dict]:
    """The calls of one function that reach a line which no call before them reached. All run in one process."""
    fence = cases.Fence(home)

    def work(tell) -> None:
        lines, reached = Lines(root), set()
        sys.addaudithook(fence)
        for index, call in enumerate(calls):
            signal.alarm(cases.SECONDS)
            fence.left.clear()
            try:
                _, seen = lines.of(lambda call=call: cases.answer(call))
            except Exception:  # the values do not fit the function
                continue
            if not fence.left and (index == 0 or set(seen) - reached):
                reached |= set(seen)
                tell(index)

    return [calls[index] for index in cases.in_new_process(home, work)]


def ask(root: Path) -> None:
    """Reads names and calls from stdin, and writes what Hermes answers to stdout."""
    asked, out = json.load(sys.stdin), sys.stdout
    sys.stdout = sys.stderr
    sys.path.insert(0, str(root))
    other = asked["other"]
    with tempfile.TemporaryDirectory(prefix="another-place-" if other else None) as folder:
        home = Path(folder).resolve() / "home"
        home.mkdir()
        cases.set_surroundings(home)
        cases.import_all(asked["all"])
        values = {name: cases.checksum(name) for name in asked["names"]}
        if other:
            import time_machine  # the tests of Hermes run without it

            time_machine.travel(datetime(2031, 5, 6, 7, 8, 9, tzinfo=UTC)).start()
            os.geteuid = os.getuid = lambda: 12345
            hide_this_computer(home)
        answered = []
        for name in asked["names"]:
            calls = asked["calls"].get(name, [])
            if not other:
                calls = useful([*calls, *simple_calls(name)], home, root)
            for call in calls:
                if (result := isolated(call, home, root)) is None:
                    continue
                answered.append({**call, **result})
                if result.pop("asks_for_home") and not other:
                    call = {**call, "two_profiles": True}
                    if result := isolated(call, home, root):
                        answered.append({**call, **result})
    json.dump({"values": values, "calls": answered}, out)


def hide_this_computer(home: Path) -> None:
    """The files of this computer are gone, also for calls that Python does not report to the fence."""
    folders = [os.path.abspath(folder) for folder in cases.Fence(home).readable]

    def without(function, error: bool):
        def hidden(path, *args, **named):
            if isinstance(path, str | bytes | os.PathLike) and named.get("dir_fd") is None:
                full = os.path.abspath(os.fsdecode(path))
                # The folders above a visible folder are there on each computer.
                if not any(os.path.commonpath([full, folder]) in (full, folder) for folder in folders):
                    if error:
                        raise FileNotFoundError(errno.ENOENT, os.strerror(errno.ENOENT), os.fspath(path))
                    return False
            return function(path, *args, **named)
        return hidden

    for name in ("stat", "lstat", "readlink", "statvfs"):
        setattr(os, name, without(getattr(os, name), error=True))
    os.access = without(os.access, error=False)
    os.cpu_count = os.process_cpu_count = lambda: 61
    real = os.uname()
    os.uname = lambda: os.uname_result((real.sysname, "another-computer", "1.2.3", "#1", real.machine))


def isolated(call: dict, home: Path, root: Path) -> dict | None:
    """The answer and the lines of a call in a process of its own."""

    def set_home(folder: str) -> None:
        # What Hermes does before a call for another profile. `ferrmes_library.HOME` stands for it in the library.
        cases.find("hermes_scope:push_state")(home=folder)

    def work(tell) -> None:
        scope, asked = cases.find("hermes_scope"), []
        current_state = scope.current_state
        scope.current_state = lambda: asked.append(True) or current_state()
        answer, lines = Lines(root).of(lambda: cases.fenced_answer(call, home, set_home))
        tell({"answer": answer, "lines": lines, "asks_for_home": bool(asked)})

    result = next(iter(cases.in_new_process(home, work)), None)
    if result is None or {"left", "wrote"} & set(result["answer"]):
        return None
    text = json.dumps(result["answer"])
    return None if len(text) > LONGEST or of_this_computer(text) else result


def of_this_computer(text: str) -> bool:
    return any(folder in text for folder in FOLDERS)


def ask_all(root: Path, names: list[str], calls: dict[str, list[dict]], other: bool) -> tuple[dict, list[dict]]:
    """The same as `ask`, in some processes. `other` asks at another time, as another user, in another place and on
    another computer."""
    count = cases.processes()
    running = []
    for index in range(count):
        mine = names[index::count]
        part = {"all": names, "names": mine, "calls": {name: calls.get(name, []) for name in mine}, "other": other}
        # The order of a set depends on PYTHONHASHSEED. The test of the library uses 0 too.
        surroundings = {**os.environ, "PYTHONHASHSEED": str(int(other)), "PYTHONDONTWRITEBYTECODE": "1"}
        child = subprocess.Popen([sys.executable, __file__, "ask", str(root)], env=surroundings, text=True,
                                 stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        child.stdin.write(json.dumps(part))
        child.stdin.close()
        running.append(child)
    values, answered = {}, []
    for child in running:
        part = json.loads(child.stdout.read())
        values |= part["values"]
        answered += part["calls"]
    return values, answered


def key(call: dict) -> str:
    return json.dumps([call["name"], call["args"], call["named"], call.get("two_profiles", False)])


def by_name(calls: Iterable[dict]) -> dict[str, list[dict]]:
    """The calls of each function, the shortest first."""
    result = defaultdict(list)
    for _, call in sorted({key(call): call for call in calls}.items(), key=lambda item: (len(item[0]), item[0])):
        result[call["name"]].append({part: call[part] for part in ASKED if part in call})
    return result


def answers(root: Path, files: list[str]) -> dict:
    copied = [f"{module}:{name}" for module, names in copied_names().items() for name in sorted(names)
              if f"{module}:{name}" not in NOT_ALONE | OWN_VERSIONS]
    known_types = set(copied)
    recorded = by_name(call for file in files for call in calls_in(Path(file))
                       if "two_profiles" not in call and can_repeat(json.dumps(call), str(root), known_types))
    values, first = ask_all(root, copied, recorded, other=False)
    values_again, second = ask_all(root, copied, by_name(first), other=True)
    same = {key(call): json.dumps(call["answer"]) for call in second}  # as values, 0, 0.0 and False are equal
    for name in copied:
        if values[name] != values_again[name]:
            print(f"The value changes: {name}", file=sys.stderr)

    kept = []
    for two_profiles in (False, True):
        reached, known = set(), set()
        for call in sorted(first, key=lambda call: (call["name"], len(key(call)), key(call))):
            if call["name"] in OWN_BEHIND or call.get("two_profiles", False) != two_profiles:
                continue
            if same.get(key(call)) != json.dumps(call["answer"]):
                continue
            if two_profiles and len({json.dumps(answer) for answer in call["answer"]["answers"]}) == 1:
                continue
            lines = set(call["lines"])
            if lines - reached or call["name"] not in known:
                reached |= lines
                known.add(call["name"])
                kept.append({part: call[part] for part in (*ASKED, "answer") if part in call})
        print(f"Kept {len(kept)} calls, the last of {len(known)} names", file=sys.stderr)
    return {"python": platform.python_version(), "values": {name: values[name] for name in copied if values[name] == values_again[name]}, "calls": kept}


def calls_in(file: Path) -> list[dict]:
    found = json.loads(file.read_text())
    return found["calls"] if isinstance(found, dict) else found


def can_repeat(text: str, root: str, copied: set[str]) -> bool:
    """The values of the call have only types that the library has, and no folder of this computer."""
    types = re.findall(r'"(?:class|enum)": "([^"]+)"', text)
    return root not in text and not of_this_computer(text) and copied.issuperset(types)


def main() -> None:
    match sys.argv[1:]:
        case ["ask", root]:
            ask(Path(root).resolve())
        case ["answers", root, *files] if files:
            found = answers(Path(root).resolve(), files)
            values = [f'"{name}":"{value}"' for name, value in found["values"].items()]
            calls = [json.dumps(call, separators=(",", ":")) for call in found["calls"]]
            print(f'{{"python":"{found["python"]}",\n"values":{{\n' + ",\n".join(values) + '\n},\n"calls":[\n' + ",\n".join(calls) + "\n]}")
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
