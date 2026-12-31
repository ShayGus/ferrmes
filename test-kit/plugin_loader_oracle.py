#!/usr/bin/env python3
"""Records how the plugin loader of Hermes v1.0.8 handles the homes in `crates/plugins/tests/hermes/cases.json`.

    python plugin_loader_oracle.py HERMES CASES > ANSWERS
    python plugin_loader_oracle.py runtime > RUNTIME

Each case is a temporary home without an account. It gets a new Python process, no plugin of Hermes and no network. The
answer has the list of plugins, the number of functions for each hook, the lines in the log, and what the plugins wrote
in the file `ran` of their home. A line of another logger than `hermes_cli.plugins` has the name of that logger as its
third value. `moves` has the answers for a profile whose folder moves, `words` what turns the plugins of a project on, and
`notices` what the gateway says about them. `context` has the names of the `ctx` that a plugin gets.
`hooks` has what the handlers in the homes of `profile_hooks.json` wrote for each event of a gateway with many profiles.

`files` of a case are in its home. `bundled` are the plugins that come with the program, `project` the files of the folder
where it runs, `packages` the files of a folder where Python looks for modules, `links` the links in the home,
`environment` more variables, where `<place>` is the folder of the case, and `closed` a folder of the home that nobody can read.

`lives` has the answers for `lives.json`, which is beside CASES. A life is a list of steps in one process. A step first
changes files: `plugins` has the code of plugins, by home and key, `files` other files, `links` links, and `remove` what
goes. `listen` names a home whose manager tells what it loaded and what it loaded again, from then on. Then the step
searches the plugins of a home with `discover`, does it again by force with `reload`, or unloads with `unload` all of them
or the one in `plugin`. `safe_mode` is the variable for this step only, and `goes_on` lets a plugin go on that took too long.

`calls` has the answers for `calls.json`: what the rest of Hermes calls in the plugins, and what the plugins do with their `ctx`.
Its steps change files as those of a life do. `variables` changes variables of the process, where `<place>` is the folder of all
homes. `do` has the name of a function and its arguments, and `values` the arguments with a name. The function is one of
`hermes_cli.plugins` or of `calls.py`. It runs in a context of its own, or in the one of an earlier step with the same `turn`.
`copy_of` copies the context of another turn. `in` is the home, or else `home`. `event` adds an object that is the same for each
step with this name. Nobody can write in the folders of `closed`. The answer has the files and folders of `show`.

`commands` has the answers for `commands.json`: the slash commands that the plugins of a home register, and what a chat gets when
somebody calls one. A step changes files, then searches, reloads or unloads as in a life, or calls the command in `run`, a name
and the text after it. `source` is the place and the writer of the message, and `session` the key and the number of the chat.

`stops` has what the watchdog of a stop does, for one that ends in time and for one that takes too long: the exit code, the
steps before the end, the lines in the log, the lines on stderr that name the process, and the first line of its record.

`no_threads` has what the loader does when the system gives it no new thread: `search` for the search at the start of a
program, and `plugins` for the plugins after `first`, which sets that limit. Root has no such limit.
"""

import asyncio
import contextvars
import json
import logging
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, redirect_stdout
from pathlib import Path
from types import SimpleNamespace

LOGGERS = ("hermes_cli.plugins", "hermes_cli.plugin_capabilities", "hermes_cli.plugins_overrides",
           "hermes_cli.plugin_catalog", "hermes_cli.plugins_cmd", "hermes_cli.plugins_cmd_catalog")
LOGGERS_OF_CALLS = (*LOGGERS, "hermes_cli.config", "hermes_cli.config_read_errors", "hermes_cli.config_backend",
                    "hermes_cli.managed_scope", "hermes_cli.middleware", "utils", "asyncio")
# A step calls them in a turn of ferrmes. Any other name is a function in `calls.py`.
CALLS = ("invoke_hook", "ainvoke_hook", "has_hook", "has_middleware", "hook_unused_nowait")
# The time of a stop in `stops`. A gateway has more than one minute.
STOP_SECONDS = 0.5


def plain(value: object) -> object:
    """JSON for a value of a plugin. A text with half of a surrogate pair and a value that is no text get a map."""
    if value is None or isinstance(value, bool | int):
        return value
    if isinstance(value, dict):
        return {name: plain(one) for name, one in value.items()}
    if isinstance(value, list | tuple):
        return [plain(one) for one in value]
    text = str(value)
    escaped = text.encode("utf-8", "backslashreplace").decode("utf-8")
    return text if text == escaped else {"escaped": escaped}


def typed(value: object) -> object:
    return plain(value) if isinstance(value, str) else {"class": type(value).__name__, "text": plain(str(value))}


def real_path(path: str) -> str:
    """`%FF` is a byte that is no text."""
    return os.fsdecode(path.encode().replace(b"%FF", b"\xff"))


class Lines(logging.Formatter):
    """The level, the name of the logger, and the text. Of an error below the text, only the last line."""

    def __init__(self):
        super().__init__("%(levelname)s\x1f%(name)s\x1f%(message)s")

    def formatException(self, ei: tuple) -> str:
        return super().formatException(ei).splitlines()[-1]


def begin_log(log: Path, loggers: tuple[str, ...] = LOGGERS) -> None:
    # The handler of the log files of Hermes. A line that has no UTF-8 form is not in the file.
    from hermes_logging import _ManagedRotatingFileHandler

    handler = _ManagedRotatingFileHandler(str(log), encoding="utf-8")
    handler.setFormatter(Lines())
    handler.terminator = "\x1e"
    for name in loggers:
        logger = logging.getLogger(name)
        # hermes_logging.py takes only the warnings of asyncio.
        logger.setLevel(logging.WARNING if name == "asyncio" else logging.DEBUG)
        logger.addHandler(handler)


def lines_in(log: str) -> list:
    lines = [line.split("\x1f") for line in log.split("\x1e")[:-1]]
    return [[level, text] if name == "hermes_cli.plugins" else [level, text, name] for level, name, text in lines]


def let_go_on(home: Path) -> None:
    (home / "go").touch()
    deadline = time.monotonic() + 30
    while not (home / "done").exists():
        assert time.monotonic() < deadline, "the late plugin did not go on"
        time.sleep(0.01)


def record(home: Path, case: dict) -> dict:
    log = home.parent / "log"
    begin_log(log)
    from hermes_cli.plugins import PluginManager

    manager = PluginManager()
    try:
        manager.discover_and_load()
        error = None
    except BaseException as raised:
        error = type(raised).__name__
    if case.get("late"):  # a plugin that took too long goes on now
        let_go_on(home)
    ran = home / "ran"
    try:
        plugins = [plugin | {name: typed(plugin[name]) for name in ("name", "key", "description")}
                   for plugin in manager.list_plugins()]
    except TypeError as raised:
        plugins = f"TypeError: {raised}"
    return {
        "error": error,
        "plugins": plugins,
        "hooks": [[typed(name), len(callbacks)] for name, callbacks in manager._hooks.items()],
        "log": lines_in(log.read_text(encoding="utf-8")),
        "ran": ran.read_text().splitlines() if ran.exists() else [],
    }


def change_the_files(place: Path, step: dict, start_of_plugins: str) -> None:
    for path in step.get("remove", []):
        shutil.rmtree(place / path)
    for path, target in step.get("links", {}).items():
        (place / path).unlink(missing_ok=True)
        (place / path).parent.mkdir(parents=True, exist_ok=True)
        if target:
            (place / path).symlink_to(place / target)
    for name, code in step.get("plugins", {}).items():
        home, _, key = name.partition("/")
        write(place / home / "plugins" / key, {"plugin.yaml": f"name: {key.rpartition("/")[2]}\n",
                                               "__init__.py": start_of_plugins + code})
    write(place, step.get("files", {}))


def record_life(place: Path, steps: list, start_of_plugins: str) -> list:
    """What each step of a life does. `modules` has the modules of plugins that Python knows, without the part of a name
    that comes from the path of the home, and `events` what the listeners got."""
    from hermes_cli.plugins import get_plugin_manager
    from hermes_constants import reset_hermes_home_override, set_hermes_home_override

    log, ran, answers, heard = place / "log", place / "ran", [], []
    begin_log(log)
    shared: dict = {}
    exec(start_of_plugins, shared)
    start_of_plugins += ("def for_the_process(ctx, kind, key, release):\n"
                         "    ctx._track(kind, key, release, persistent=True)\n\n\n"
                         "def search_in(home):\n"
                         "    from hermes_cli.plugins import discover_plugins\n"
                         "    from hermes_constants import reset_hermes_home_override, set_hermes_home_override\n"
                         "    token = set_hermes_home_override(home)\n"
                         "    discover_plugins()\n"
                         "    reset_hermes_home_override(token)\n\n\n")

    def of(home: str, method: str, *arguments: object) -> object:
        token = set_hermes_home_override(place / home)
        try:
            return getattr(get_plugin_manager(), method)(*arguments)
        finally:
            reset_hermes_home_override(token)

    for step in steps:
        change_the_files(place, step, start_of_plugins)
        if listens := step.get("listen"):
            fails = step.get("listeners_fail", False)
            of(listens, "on_plugin_loaded", shared["Listener"]("loaded", heard, fails))
            of(listens, "on_plugins_reloaded", shared["Listener"]("reloaded", heard, fails))
        os.environ["HERMES_SAFE_MODE"] = step.get("safe_mode", "")
        result = error = None
        try:
            if home := step.get("unload"):
                result = of(home, "unload", step.get("plugin"))
            elif home := step.get("discover"):
                of(home, "discover_and_load")
            else:
                home = step["reload"]
                of(home, "discover_and_load", True)
        except BaseException as raised:
            error = f"{type(raised).__name__}: {raised}"
        if late := step.get("goes_on"):
            let_go_on(place / late)
        modules = [name for name, module in list(sys.modules.items())
                   if name.startswith("hermes_plugins.") and str(getattr(module, "__file__", "")).startswith(f"{place}/")]
        answers.append({
            "error": error, "result": result,
            "plugins": [[plugin["key"], plugin["enabled"], plugin["error"]] for plugin in of(home, "list_plugins")],
            "hooks": [[name, len(functions)] for name, functions in of(home, "__getattribute__", "_hooks").items()],
            "log": lines_in(log.read_text(encoding="utf-8")), "ran": ran.read_text().splitlines() if ran.exists() else [],
            "modules": sorted(re.sub("__home_.{12}", "", name) for name in modules), "events": list(heard),
        })
        heard.clear()
        log.write_text("")
        ran.unlink(missing_ok=True)
    return answers


def record_calls(place: Path, steps: list, start_of_plugins: str) -> list:
    """What each step gets from Hermes. Only what is there is in the answer: the result or the error, the lines of the log,
    what the plugins wrote, and the files in `show`."""
    from hermes_cli import plugins
    from hermes_constants import set_hermes_home_override

    os.umask(0o022)
    log, ran, answers = place / "log", place / "ran", []
    begin_log(log, LOGGERS_OF_CALLS)
    shared: dict = {"__file__": str(place / "home" / "plugins" / "steps")}
    exec(start_of_plugins, shared)
    loop = asyncio.new_event_loop()
    threading.Thread(target=loop.run_forever, daemon=True).start()
    turns: dict[str | None, contextvars.Context] = {}
    events: dict[str, SimpleNamespace] = {}
    for step in steps:
        change_the_files(place, step, start_of_plugins)
        for name, value in step.get("variables", {}).items():
            os.environ[name] = value.replace("<place>", str(place))
        turn = step.get("turn")
        if earlier := step.get("copy_of"):
            turns[turn] = turns[earlier].copy()
        elif turn is None or turn not in turns:
            turns[turn] = contextvars.Context()
            turns[turn].run(set_hermes_home_override, place / step.get("in", "home"))
        name, *arguments = step["do"]
        values = dict(step.get("values", {}))
        if "event" in step:
            values["event"] = events.setdefault(step["event"], SimpleNamespace(words=[]))
        closed = [place / folder for folder in step.get("closed", [])]
        for folder in closed:
            folder.chmod(0o500)
        answer: dict = {}
        try:
            if name == "ainvoke_hook":
                async def call(context: contextvars.Context = turns[turn], arguments: list = arguments, values: dict = values):
                    return await loop.create_task(plugins.ainvoke_hook(*arguments, **values), context=context)

                result = asyncio.run_coroutine_threadsafe(call(), loop).result()
            else:
                function = getattr(plugins, name) if name in CALLS else shared[name]
                result = turns[turn].run(function, *arguments, **values)
            answer["result"] = shared["plain"](result)
        except BaseException as raised:
            answer["error"] = f"{type(raised).__name__}: {raised}"
        for folder in closed:
            folder.chmod(0o700)
        if lines := lines_in(log.read_text(encoding="utf-8")):
            # A copy of a file with a mistake has the time in its name. The test of ferrmes changes it too.
            answer["log"] = [[re.sub(r"\.corrupt\.\d{8}-\d{6}", ".corrupt.TIME", part) for part in line] for line in lines]
        if ran.exists():
            answer["ran"] = ran.read_text().splitlines()
            ran.unlink()
        if files := files_below(place, step.get("show", [])):
            answer["files"] = files
        answers.append(answer)
        log.write_text("")
    return answers


def files_below(place: Path, paths: list) -> list:
    """The path and the permissions of each file, and of all that is in a folder. Of a file with settings also the text, and
    of another one the number of bytes."""
    found = []
    for path in paths:
        for file in sorted((place / path).rglob("*")) if (place / path).is_dir() else [place / path]:
            row = [str(file.relative_to(place)), f"{file.lstat().st_mode:o}"]
            if file.is_file():
                row.append(file.read_bytes().decode() if file.suffix == ".yaml" else file.stat().st_size)
            found.append(row)
    return found


def record_commands(place: Path, steps: list, start_of_plugins: str) -> list:
    """Only what is there is in an answer. `commands` has the name, the description, the hint, and whether the command runs
    beside a turn."""
    from types import MethodType

    from gateway.run import GatewayRunner
    from gateway.session import SessionSource
    from hermes_cli import plugins
    from hermes_constants import set_hermes_home_override

    set_hermes_home_override(place / "home")
    log, ran, answers = place / "log", place / "ran", []
    begin_log(log)

    async def run(step: dict) -> str | None:
        name, words = step["run"]
        source, (key, number) = SessionSource.from_dict(step["source"]), step["session"]

        async def lookup(_: str) -> SimpleNamespace:
            return SimpleNamespace(session_key=key, session_id=number, created_at=None, updated_at=None)

        runner = object.__new__(GatewayRunner)
        runner.config = SimpleNamespace(get_connected_platforms=lambda: [], get_home_channel=lambda _: None)
        runner.adapters = {}
        runner.session_store, runner._running_agents = object(), {}
        runner._async_session_store = SimpleNamespace(lookup_by_session_key=lookup)
        type(runner).async_session_store = property(lambda self: self._async_session_store)
        runner._session_key_for_source = MethodType(lambda self, _: key, runner)
        event = SimpleNamespace(get_command_args=lambda: words)
        return await runner._hm_run_plugin_handler(plugins.get_plugin_command_handler(name), event, source)

    for step in steps:
        change_the_files(place, step, start_of_plugins)
        answer: dict = {}
        try:
            if "run" in step:
                answer["says"] = asyncio.run(run(step))
            else:
                manager = plugins.get_plugin_manager()
                if "unload" in step:
                    manager.unload(step["unload"])
                else:
                    manager.discover_and_load(True)
                answer["commands"] = [[name, one["description"], one["args_hint"], one["busy_policy"] == "dispatch"]
                                      for name, one in manager._plugin_commands.items()]
        except BaseException as raised:
            answer["error"] = f"{type(raised).__name__}: {raised}"
        if lines := [line for line in lines_in(log.read_text(encoding="utf-8")) if line[0] != "DEBUG"]:
            answer["log"] = lines
        if ran.exists():
            answer["ran"] = ran.read_text().splitlines()
            ran.unlink()
        answers.append(answer)
        log.write_text("")
    return answers


def record_moves(place: Path) -> list:
    """What a process does with a profile whose name leads to another folder than before."""
    from hermes_cli.plugins import get_plugin_manager
    from hermes_constants import reset_hermes_home_override, set_hermes_home_override

    profiles, ran = place / "root" / "profiles", place / "ran"
    profiles.mkdir(parents=True)
    homes = {"old": place / "old", "other": place / "other", "first": place / "first", "second": place / "second",
             "plain": profiles / "plain", "here": place / "here" / ".hermes", "there": place / "there" / ".hermes"}
    for name, home in homes.items():
        plugin = home / "plugins" / name
        plugin.mkdir(parents=True)
        (plugin / "plugin.yaml").write_text(f"name: {name}\n")
        (plugin / "__init__.py").write_text(
            "from pathlib import Path\nfrom hermes_constants import get_hermes_home\n\n\ndef register(ctx):\n"
            f"    Path({str(ran)!r}).write_text(str(get_hermes_home()))\n")
        (home / "config.yaml").write_text(f"plugins: {{enabled: [{', '.join(homes)}]}}\n")
    link = profiles / "ops"
    answers = []

    def load(step: str, home: Path) -> None:
        ran.unlink(missing_ok=True)
        token = set_hermes_home_override(home)
        try:
            manager = get_plugin_manager()
            manager.discover_and_load(force=True)
            answer = [plugin["name"] for plugin in manager.list_plugins() if plugin["enabled"]]
        except Exception as error:
            answer = f"{type(error).__name__}: {error}"
        finally:
            reset_hermes_home_override(token)
        answers.append([step, answer, ran.read_text() if ran.exists() else None])

    def lead_to(name: str) -> None:
        link.unlink(missing_ok=True)
        link.symlink_to(place / name)

    lead_to("old")
    load("a link", link)
    lead_to("other")
    load("the link leads to another home", link)
    load("that other home", place / "other")
    lead_to("old")
    load("the link leads back", link)
    link.rename(profiles / "ops2")
    load("the link has a new name", link)
    (profiles / "ops2").unlink()
    load("the link is gone", link)
    (place / "old").rename(place / "older")
    load("the home is gone", place / "old")
    load("a home that never was", place / "none-yet")

    known, new = profiles / "known", profiles / "new"
    known.symlink_to(place / "second")
    load("another profile", known)
    new.symlink_to(place / "first")
    load("a new link", new)
    new.unlink()
    known.unlink()
    known.symlink_to(place / "first")
    load("the only link is the name of another profile", new)

    load("a folder", profiles / "plain")
    (profiles / "plain").rename(place / "plain")
    (profiles / "plain").symlink_to(place / "other")
    load("a link in the place of the folder", profiles / "plain")

    before = os.getcwd()
    for folder in ("here", "there"):
        os.chdir(place / folder)
        load(f"a relative name from the folder {folder}", Path(".hermes"))
    os.chdir(before)
    return answers


def record_hooks(place: Path, case: dict) -> list:
    from gateway.hooks import ProfileHookRegistries
    from hermes_constants import reset_hermes_home_override, set_hermes_home_override

    for home, files in case["homes"].items():
        (place / home).mkdir()
        write(place / home, files)
    for name, home in case["names"].items():
        (place / name).symlink_to(place / home)
    registries, ran = ProfileHookRegistries(), place / "ran"

    async def send() -> list:
        answers = []
        for home, event, context in case["events"]:
            ran.write_text("")
            token = set_hermes_home_override(place / home)
            try:
                await registries.emit(event, context)
            finally:
                reset_hermes_home_override(token)
            answers.append(ran.read_text().splitlines())
        return answers

    return asyncio.run(send())


def record_words(home: Path) -> list:
    """Which values of the variable turn the plugins of a project on. The home has the plugin in both places."""
    from hermes_cli.plugins_discovery import collect_directory_manifests

    answers = []
    for word in (None, "", "0", "1", "false", "FALSE", "False", "true", "TRUE", "no", "yes", "YES", "off", "on", " On ", "2"):
        os.environ.pop("HERMES_ENABLE_PROJECT_PLUGINS", None)
        if word is not None:
            os.environ["HERMES_ENABLE_PROJECT_PLUGINS"] = word
        answers.append([word, [manifest.source for manifest in collect_directory_manifests(home)]])
    return answers


def record_notices(place: Path) -> list:
    """What the gateway says to a client on this computer whose shell asks for the plugins of a project."""
    from gateway.session_local import project_plugins_warning

    (place / "full" / ".hermes" / "plugins" / "mine").mkdir(parents=True)
    (place / "empty" / ".hermes" / "plugins").mkdir(parents=True)
    (place / "file" / ".hermes").mkdir(parents=True)
    (place / "file" / ".hermes" / "plugins").touch()
    closed = place / "closed" / ".hermes" / "plugins"
    (closed / "mine").mkdir(parents=True)
    closed.chmod(0)

    def notice(folder: str, word: str | None) -> list:
        environment = {} if word is None else {"HERMES_ENABLE_PROJECT_PLUGINS": word}
        policy = SimpleNamespace(client_env=lambda: environment, client_env_remote=False, cwd=str(place / folder))
        return [folder, word, project_plugins_warning(policy)]

    answers = [notice("full", word) for word in (None, "", "0", "1", "true", " YES ", "no")]
    answers += [notice(folder, "1") for folder in ("empty", "file", "closed", "gone")]
    closed.chmod(0o700)
    return answers


def record_stop(place: Path, in_time: bool) -> None:
    """Arms the watchdog of a stop as `GatewayRunner.stop` does. The answer is in files, because this process can end."""
    import gateway.shutdown_watchdog as watchdog
    import gateway.status as status

    def step(text: str) -> None:
        with open(place / "steps", "a", encoding="utf-8") as steps:
            steps.write(f"{text}\n")

    begin_log(place / "log", ("gateway.shutdown_watchdog",))
    status.remove_pid_file = lambda: step("remove_process_file")
    watchdog._drain_log_queue_quietly = lambda: step("drain_log")
    watchdog._mark_exited_quietly = lambda code, reason: step(f"mark_exited {code} {reason}")
    done = watchdog.arm_shutdown_watchdog(STOP_SECONDS, snapshot_fn=lambda: {"draining": True}, exit_code=7)
    if in_time:
        done.set()
    time.sleep(STOP_SECONDS + 1)


def record_no_threads(place: Path) -> dict:
    import resource

    from hermes_cli.main import _prepare_agent_startup
    from hermes_cli.plugins import get_plugin_manager

    log = place / "log"
    begin_log(log, (*LOGGERS, "hermes_cli.main"))
    limit = ("import resource\n_, most = resource.getrlimit(resource.RLIMIT_NPROC)\n"
             "resource.setrlimit(resource.RLIMIT_NPROC, (0, most))\n")
    for name, start in {"first": limit, "second": "", "third": ""}.items():
        write(place / "home" / "plugins" / name, {"plugin.yaml": f"name: {name}\n",
                                                  "__init__.py": f"{start}def register(ctx):\n    pass\n"})
    write(place / "home", {"config.yaml": "plugins: {enabled: [first, second, third]}\n"})
    limits = resource.getrlimit(resource.RLIMIT_NPROC)
    resource.setrlimit(resource.RLIMIT_NPROC, (0, limits[1]))
    _prepare_agent_startup(SimpleNamespace(command="gateway", gateway_command="run"))
    resource.setrlimit(resource.RLIMIT_NPROC, limits)
    search = lines_in(log.read_text(encoding="utf-8"))
    log.write_text("")
    manager = get_plugin_manager()
    manager.discover_and_load()
    return {"search": search, "plugins": [[plugin["key"], plugin["enabled"], plugin["error"]] for plugin in manager.list_plugins()],
            "log": lines_in(log.read_text(encoding="utf-8"))}


def run_stop(hermes: Path, name: str) -> dict:
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder).resolve()
        result = subprocess.run([sys.executable, __file__, "stop", str(place), name], env=environment_of(hermes, place),
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        texts = {name: (place / name).read_text(encoding="utf-8") if (place / name).exists() else ""
                 for name in ("steps", "log", "home/logs/gateway-shutdown-watchdog.log")}
        steps, log, record = (text.replace(str(place), "<place>") for text in texts.values())
        header = json.loads(record.splitlines()[0]) if record else {}
        return {"code": result.returncode, "steps": steps.splitlines(),
                "log": [line.split("\x1f") for line in log.split("\x1e")[:-1]],
                "stderr": [re.sub(r"pid=\d+", "pid=<n>", line) for line in result.stderr.splitlines() if "pid=" in line],
                "record": {name: value for name, value in header.items() if name not in ("pid", "fired_at")}}


def write(folder: Path, files: dict) -> None:
    for path, text in files.items():
        file = folder / real_path(path)
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")


def environment_of(hermes: Path, place: Path) -> dict:
    (place / "none").mkdir()
    return {
        "PATH": os.environ["PATH"], "HOME": str(place), "HERMES_HOME": str(place / "home"), "PYTHONPATH": str(hermes),
        "HERMES_BUNDLED_PLUGINS": f"{place}/none", "HERMES_MANAGED_DIR": f"{place}/none",
        "PYTHONDONTWRITEBYTECODE": "1",
    }


def answer(arguments: list[str], environment: dict, folder: Path, home: str = "<home>") -> object:
    result = subprocess.run([sys.executable, *arguments], env=environment, cwd=folder, text=True,
                            stdout=subprocess.PIPE, check=True)
    text = result.stdout.replace(environment["HERMES_HOME"], home)
    return json.loads(text.replace(environment["HOME"], "<place>"))


def run_case(hermes: Path, case: dict) -> object:
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder).resolve()
        home = place / "home"
        environment = environment_of(hermes, place)
        write(home, case["files"])
        for path, target in case.get("links", {}).items():
            (home / path).symlink_to(target)
        if "bundled" in case:
            write(place / "bundled", case["bundled"])
            environment["HERMES_BUNDLED_PLUGINS"] = str(place / "bundled")
        if "packages" in case:
            write(place / "packages", case["packages"])
            environment["PYTHONPATH"] += f"{os.pathsep}{place / 'packages'}"
        if "safe_mode" in case:
            environment["HERMES_SAFE_MODE"] = case["safe_mode"]
        for variable, value in case.get("environment", {}).items():
            environment[variable] = value.replace("<place>", str(place))
        project = place / "project"
        project.mkdir()
        write(project, case.get("project", {}))
        closed = home / case["closed"] if "closed" in case else None
        if closed:
            closed.chmod(0)
        try:
            return answer([__file__, "case", json.dumps(case)], environment, project)
        finally:
            if closed:
                closed.chmod(0o700)


def run_steps(hermes: Path, kind: str, steps: list, start_of_plugins: str) -> object:
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder).resolve()
        environment = environment_of(hermes, place) | {
            "HERMES_HOME": str(place / "root"), "HERMES_BUNDLED_PLUGINS": str(place / "bundled")}
        return answer([__file__, kind, str(place), json.dumps(steps), start_of_plugins], environment, place, "<place>/root")


def main() -> None:
    hermes, cases = Path(sys.argv[1]).resolve(), json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
    with ThreadPoolExecutor(8) as pool:
        answers = dict(zip(cases, pool.map(lambda case: run_case(hermes, case), cases.values())))
        lives, life, calls, start_of_calls, commands = (
            Path(sys.argv[2]).with_name(name).read_text(encoding="utf-8")
            for name in ("lives.json", "life.py", "calls.json", "calls.py", "commands.json"))
        lives, calls, commands = json.loads(lives), json.loads(calls), json.loads(commands)
        lives = dict(zip(lives, pool.map(lambda steps: run_steps(hermes, "life", steps, life), lives.values())))
        calls = dict(zip(calls, pool.map(lambda steps: run_steps(hermes, "calls", steps, life + start_of_calls), calls.values())))
        commands = dict(zip(commands, pool.map(lambda steps: run_steps(hermes, "commands", steps, life), commands.values())))
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder).resolve()
        environment = environment_of(hermes, place)
        moves = answer([__file__, "moves", str(place)], environment | {"HERMES_HOME": str(place / "root")}, place, "<place>/root")
        write(place, {f"{folder}/plugins/mine/plugin.yaml": "name: mine\n" for folder in ("home", "project/.hermes")})
        words = answer([__file__, "words"], environment, place / "project")
        notices = answer([__file__, "notices", str(place)], environment, place)
        context = answer(["-c", "import json; from hermes_cli.plugins import PluginContext as c;"
                          "print(json.dumps([name for name in dir(c(None, None)) if not name.startswith('__')]))"],
                         environment, place)
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder).resolve()
        hooks = answer([__file__, "hooks", str(place), str(Path(sys.argv[2]).resolve().with_name("profile_hooks.json"))],
                       environment_of(hermes, place) | {"HERMES_HOME": str(place / "main")}, place)
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder).resolve()
        no_threads = answer([__file__, "no_threads", str(place)], environment_of(hermes, place), place, "<place>/home")
    stops = {name: run_stop(hermes, name) for name in ("in time", "too late")}
    recorded = {"stops": stops, "no_threads": no_threads, "context": context, "moves": moves, "words": words, "notices": notices,
                "lives": lives, "calls": calls, "commands": commands, "hooks": hooks, "cases": answers}
    print(json.dumps(recorded, indent=1, ensure_ascii=False))


if sys.argv[1] == "runtime":
    import platform
    import sqlite3

    with closing(sqlite3.connect(":memory:")) as database:
        foreign_keys, = database.execute("PRAGMA foreign_keys").fetchone()
    print(json.dumps({"python": platform.python_version(), "foreign_keys": foreign_keys}, indent=1))
    sys.exit()
if sys.argv[1] == "case":
    # A plugin that hangs would keep the process.
    print(json.dumps(plain(record(Path(os.environ["HERMES_HOME"]), json.loads(sys.argv[2])))), flush=True)
    os._exit(0)
if sys.argv[1] == "life":
    print(json.dumps(record_life(Path(sys.argv[2]), json.loads(sys.argv[3]), sys.argv[4])), flush=True)
    os._exit(0)
if sys.argv[1] == "calls":
    print(json.dumps(record_calls(Path(sys.argv[2]), json.loads(sys.argv[3]), sys.argv[4])), flush=True)
    os._exit(0)
if sys.argv[1] == "commands":
    print(json.dumps(record_commands(Path(sys.argv[2]), json.loads(sys.argv[3]), sys.argv[4])), flush=True)
    os._exit(0)
if sys.argv[1] == "moves":
    print(json.dumps(record_moves(Path(sys.argv[2]).resolve())), flush=True)
    os._exit(0)
if sys.argv[1] == "stop":
    record_stop(Path(sys.argv[2]), sys.argv[3] == "in time")
    sys.exit()
if sys.argv[1] == "no_threads":
    print(json.dumps(record_no_threads(Path(sys.argv[2]))), flush=True)
    os._exit(0)
if sys.argv[1] == "words":
    print(json.dumps(record_words(Path(os.environ["HERMES_HOME"]))), flush=True)
    os._exit(0)
if sys.argv[1] == "notices":
    print(json.dumps(record_notices(Path(sys.argv[2]))), flush=True)
    os._exit(0)
if sys.argv[1] == "hooks":
    with redirect_stdout(sys.stderr):  # Hermes prints a line for each hook.
        hooks = record_hooks(Path(sys.argv[2]), json.loads(Path(sys.argv[3]).read_text(encoding="utf-8")))
    print(json.dumps(hooks), flush=True)
    os._exit(0)
main()
