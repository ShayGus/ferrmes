#!/usr/bin/env python3
"""Records how the plugin loader of Hermes v1.0.8 handles the homes in `crates/plugins/tests/hermes/cases.json`.

    python plugin_loader_oracle.py HERMES CASES > ANSWERS

Each case is a temporary home without an account. It gets a new Python process, no plugin of Hermes and no network. The
answer has the list of plugins, the number of functions for each hook, the lines in the log, and what the plugins wrote
in the file `ran` of their home. `moves` has the answers for a profile whose folder moves. `context` has the public names of the `ctx` that a plugin gets.
`hooks` has what the handlers in the homes of `profile_hooks.json` wrote for each event of a gateway with many profiles.
"""

import json
import logging
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path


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


def record(home: Path, case: dict) -> dict:
    # The handler of the log files of Hermes. A line that has no UTF-8 form is not in the file.
    from hermes_logging import _ManagedRotatingFileHandler

    log = home.parent / "log"
    handler = _ManagedRotatingFileHandler(str(log), encoding="utf-8")
    handler.setFormatter(logging.Formatter("%(levelname)s\x1f%(message)s"))
    handler.terminator = "\x1e"
    logger = logging.getLogger("hermes_cli.plugins")
    logger.setLevel(logging.INFO)
    logger.addHandler(handler)
    from hermes_cli.plugins import PluginManager

    manager = PluginManager()
    try:
        manager.discover_and_load()
        error = None
    except BaseException as raised:
        error = type(raised).__name__
    if case.get("late"):  # a plugin that took too long goes on now
        (home / "go").touch()
        deadline = time.monotonic() + 30
        while not (home / "done").exists():
            assert time.monotonic() < deadline, "the late plugin did not go on"
            time.sleep(0.01)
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
        "log": [line.split("\x1f") for line in log.read_text(encoding="utf-8").split("\x1e")[:-1]],
        "ran": ran.read_text().splitlines() if ran.exists() else [],
    }


def record_moves(place: Path) -> list:
    """What a process does with a profile whose name leads to another folder than before."""
    from hermes_cli.plugins import get_plugin_manager
    from hermes_constants import reset_hermes_home_override, set_hermes_home_override

    profiles, ran = place / "root" / "profiles", place / "ran"
    profiles.mkdir(parents=True)
    for name in ("old", "other"):
        plugin = place / name / "plugins" / name
        plugin.mkdir(parents=True)
        (plugin / "plugin.yaml").write_text(f"name: {name}\n")
        (plugin / "__init__.py").write_text(
            "from pathlib import Path\nfrom hermes_constants import get_hermes_home\n\n\ndef register(ctx):\n"
            "    Path(__file__).parents[3].joinpath('ran').write_text(str(get_hermes_home()))\n")
        (place / name / "config.yaml").write_text("plugins: {enabled: [old, other]}\n")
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
    return answers


def record_hooks(place: Path, case: dict) -> list:
    import asyncio

    from gateway.hooks import ProfileHookRegistries
    from hermes_constants import reset_hermes_home_override, set_hermes_home_override

    for home, files in case["homes"].items():
        (place / home).mkdir()
        for path, text in files.items():
            file = place / home / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(text, encoding="utf-8")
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


def main() -> None:
    hermes, cases = Path(sys.argv[1]).resolve(), json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
    answers = {}
    for name, case in cases.items():
        with tempfile.TemporaryDirectory() as folder:
            home = Path(folder).resolve() / "home"
            for path, text in case["files"].items():
                file = home / real_path(path)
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
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder).resolve()
        (place / "none").mkdir()
        moves_environment = environment | {
            "HOME": folder, "HERMES_HOME": str(place / "root"), "HERMES_BUNDLED_PLUGINS": f"{folder}/none",
            "HERMES_MANAGED_DIR": f"{folder}/none"}
        moves = subprocess.run(
            [sys.executable, __file__, "moves", folder], env=moves_environment, cwd=folder, text=True,
            stdout=subprocess.PIPE, check=True).stdout.replace(str(place), "<place>")
    with tempfile.TemporaryDirectory() as folder:
        place = Path(folder).resolve()
        hooks = subprocess.run(
            [sys.executable, __file__, "hooks", folder, str(Path(sys.argv[2]).resolve().with_name("profile_hooks.json"))],
            env=environment | {"HOME": folder, "HERMES_HOME": str(place / "main")}, cwd=folder, text=True,
            stdout=subprocess.PIPE, check=True).stdout.splitlines()[-1]
    context = subprocess.run(
        [sys.executable, "-c", "import json; from hermes_cli.plugins import PluginContext as c;"
         "print(json.dumps([name for name in dir(c) if not name.startswith('_')]))"],
        env=environment, text=True, stdout=subprocess.PIPE, check=True)
    print(json.dumps({"context": json.loads(context.stdout), "moves": json.loads(moves),
                      "hooks": json.loads(hooks), "cases": answers}, indent=1, ensure_ascii=False))


if sys.argv[1] == "case":
    # A plugin that hangs would keep the process.
    print(json.dumps(plain(record(Path(os.environ["HERMES_HOME"]), json.loads(sys.argv[2])))), flush=True)
    os._exit(0)
if sys.argv[1] == "moves":
    print(json.dumps(record_moves(Path(sys.argv[2]).resolve())), flush=True)
    os._exit(0)
if sys.argv[1] == "hooks":
    print(json.dumps(record_hooks(Path(sys.argv[2]).resolve(), json.loads(Path(sys.argv[3]).read_text(encoding="utf-8")))))
    sys.exit()
main()
