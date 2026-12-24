"""The package tool of Hermes on real files, without a function that a test replaces.

Each case writes what it got to a file. `test-kit/pm_compare.py` runs this file on Hermes and on Hermes with the
functions in Rust, and compares both files."""
import json
import os
import re
import stat
import subprocess
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

import pm
from pm import client, environments, generation_retirement, index_config, install, lock, paths, plugins_state, receipt, runtime
from pm import user_facing
from pm.registry import all_packages, get_package
from pm.store import current_target

OUT = Path(os.environ["PM_COMPARE"])
# The guard of the Hermes tests is a class over the real one. The test kit takes it for a replaced part, and then it
# runs Python. The programs here are harmless, so the tests use the real class.
POPEN = next(base for base in subprocess.Popen.__mro__ if base.__module__ == "subprocess")
TOOLS = ("uv", "python", "ripgrep", "node", "npm", "ffmpeg", "git", "chromium")


def give_early_modules_to_rust():
    """The settings of the Hermes tests import some modules before the test kit is ready, so it does not see them."""
    layer = sys.modules["hkit_layer"]
    table = layer.BRIDGE.rules
    for name in list(table.of_modules):
        if name.startswith("pm.") and name in sys.modules and table.python.keys().isdisjoint(table.of_modules[name]):
            module = sys.modules[name]
            for function, python, rust in table.install(name, vars(module)):
                layer.ported[function] = python, rust
                layer.hkit_replaced.originals[function] = function.__code__ = python
            layer.hkit_replaced.remember(module)


if "hkit_layer" in sys.modules:
    give_early_modules_to_rust()


@pytest.fixture
def note(request, tmp_path):
    seen = {}

    def note(name, function, *args, **named):
        try:
            result = function(*args, **named)
        except Exception as error:
            result = {"error": type(error).__qualname__, "text": str(error),
                      **{key: value for key, value in vars(error).items() if isinstance(value, str)}}
        text = json.dumps(plain(result), sort_keys=True).replace(str(tmp_path), "TMP").replace(sys.prefix, "PREFIX")
        text = re.sub(r'"HKIT_TEST_PROCESS": "\d+", ', "", text)
        text = re.sub(r"(pm_\S+?-)\d+-", r"\1*-", text)
        text = re.sub(r"\d{8}T\d{6}Z|\b[0-9a-f]{32}\b|\d{4}-\d\d-\d\dT[\d:.]+\+00:00", "*", text)
        seen[f"{len(seen)} {name}"] = text
        return result

    yield note
    with OUT.open("a") as file:
        for name, text in seen.items():
            file.write(json.dumps([request.node.name, name, text]) + "\n")


def plain(value):
    if isinstance(value, dict):
        return {str(key): plain(item) for key, item in value.items()}
    if isinstance(value, (list, tuple, set, frozenset)):
        items = [plain(item) for item in value]
        return [type(value).__name__, *(sorted(items, key=str) if isinstance(value, (set, frozenset)) else items)]
    if isinstance(value, (str, int, float, type(None))):
        return value
    if isinstance(value, Path):
        return {"path": str(value)}
    if isinstance(value, install.InstalledPackage):
        return ["InstalledPackage", plain(value.path), value.version, plain(value.binary)]
    if type(value).__name__ == "Runner":
        return ["Runner", value.name, plain(value.env)]
    return type(value).__name__


@pytest.fixture
def home(tmp_path, monkeypatch):
    home = tmp_path / "home"
    (home / "tools").mkdir(parents=True)
    for name in [name for name in os.environ if name.startswith(("UV_", "PIP_", "HERMES_"))]:
        monkeypatch.delenv(name)
    monkeypatch.setattr(subprocess, "Popen", POPEN)
    monkeypatch.setenv("HERMES_HOME", str(home))
    monkeypatch.setenv("HOME", str(tmp_path / "user"))
    monkeypatch.setenv("PATH", "/usr/bin:/bin")
    (tmp_path / "user").mkdir()
    return home


def fill(store, names=TOOLS, version=None):
    """Puts false programs into a store, with the facts that a real installation writes."""
    pins, target = lock.Lockfile(paths.lockfile_path()), current_target()
    facts = lock.Facts(store / "facts.json")
    for name in names:
        package = get_package(name)
        wanted = version or pins.version(name)
        identity = install._identity(pins, name, target)
        if wanted is None or identity is None:
            continue
        entry = store / package.store_entry(wanted, target)
        entry.mkdir(parents=True, exist_ok=True)
        binary = package.binary(entry, target)
        if name == "chromium":
            binary = entry / "chrome-linux64" / "chrome"
        if binary is not None:
            binary.parent.mkdir(parents=True, exist_ok=True)
            binary.write_text("#!/bin/sh\necho hello\n")
            binary.chmod(0o755)
        facts.record(name, wanted, entry.name, package.env(entry, target), store, target=target,
                     artifacts=list(identity[1]), digest="0" * 64)


def look(note):
    names = sorted({str(getattr(package, "name", package)) for package in all_packages()} | {"nothing"})
    for name in names:
        note(f"installed_package {name}", install.installed_package, name)
        note(f"installed_package old {name}", install.installed_package, name, allow_outdated=True)
        note(f"is_installed {name}", install.is_installed, name)
    base = {"PATH": "/own", "A": "b"}
    note("env_for", install.env_for, "npm", "ripgrep", "nothing", base_env=base)
    note("env_for chromium", install.env_for, "chromium", base_env={})
    note("env_for own", install.env_for, "node")
    note("dirs", install._store_path_dirs)
    note("store_first", install.store_first_path, "/usr/bin::/bin:/usr/bin")
    for path in ("/usr/bin:/bin", "", ":".join(install._store_path_dirs()[:1] + ["/x", "/x"])):
        note("user_facing", user_facing.user_facing_path, path)
    note("runtime", runtime._resident_runtime)
    note("is_runtime", runtime.is_runtime)
    note("environment", runtime.runtime_environment)
    note("target", current_target)
    note("sealed", install.sealed)


def test_empty_store(note, home):
    look(note)


def test_full_store(note, home):
    fill(home / "tools")
    look(note)
    note("npm", user_facing.npm_command)
    note("npm", user_facing.npm_command, {"PATH": "/own", "X": "1"}, explicit=True)
    note("ensure", client.ensure, "node", base_env={"PATH": "/z"})


def test_facts_of_other_installations(note, home):
    store = home / "tools"
    fill(store, ("node", "ripgrep"), version="0.0.1")
    look(note)
    fill(store, ("ripgrep",))
    look(note)
    fill(store, ("ripgrep",), version="0.0.2")
    look(note)
    facts = json.loads((store / "facts.json").read_text())
    facts["packages"]["node"].pop("digest")
    facts["packages"]["npm"] = "text"
    facts["packages"]["uv"] = {"stamp": "a", "extras": ["b"]}
    (store / "facts.json").write_text("\ufeff" + json.dumps(facts))
    look(note)


def test_programs_that_cannot_start(note, home):
    store = home / "tools"
    fill(store, ("node", "ripgrep", "uv"))
    facts = lock.Facts(store / "facts.json")
    target = current_target()
    get = lambda name: get_package(name).binary(store / facts.get(name)["entry"], target)
    get("ripgrep").chmod(0o644)
    get("node").unlink()
    look(note)
    note("mode", lambda: stat.S_IMODE(get("ripgrep").stat().st_mode))


@pytest.mark.parametrize("text", ["", "{", "[]", '{"schema": 2, "packages": {}}', '{"schema": 1, "packages": []}'])
def test_broken_facts(note, home, text):
    store = home / "tools"
    (store / "facts.json").write_text(text)
    note("facts", lambda: lock.Facts(store / "facts.json")._packages)
    note("files", lambda: sorted(path.name for path in store.iterdir()))
    note("installed", install.is_installed, "node")
    note("strict", lambda: lock.Facts(store / "facts.json", strict=True)._packages)


def test_lazy_installs(note, home, monkeypatch):
    note("allowed", install.lazy_installs_allowed)
    note("git", client._missing_or_refuse, "git")
    for text in ("security: {allow_lazy_installs: false}", "security: {allow_lazy_installs: 'yes'}", "a: [", ""):
        (home / "config.yaml").write_text(text)
        note(text, install.lazy_installs_allowed)
        token = receipt.begin("sync")
        note("missing", client._missing_or_refuse, "node" if text else "nothing")
        note("receipt", receipt.snapshot)
        receipt.finalize("failed", 1, token=token)
    monkeypatch.setenv("HERMES_DISABLE_LAZY_INSTALLS", " True ")
    note("variable", install.lazy_installs_allowed)
    note("ensure", client.ensure, "npm")
    note("sync", client.sync_venv, ["matrix"])


def test_environments(note, home, tmp_path, monkeypatch):
    def all_of(root):
        for name in ("install_key", "install_state_dir", "own_install_state_dir", "runtime_facts_path", "owning_home_root",
                     "payload_root", "payload_venv", "payload_command_dir", "cli_command_name", "base_venv", "store_root",
                     "selected_venv", "committed_venv", "own_state_committed_venv", "project_python",
                     "running_from_selected_environment"):
            note(name, getattr(environments, name), root)
        note("under", environments.committed_venv_under, root, home)
        note("under text", environments.committed_venv_under, root, str(home / "profiles" / "work"))
        note("without", environments.store_root, root, honor_runtime_override=False)
        note("manifest", environments._payload_manifest, Path(root).resolve())
        for name in ("dependency_home_root", "installs_root", "named_install_state_dir", "refuse_dependency_change",
                     "own_cli_command_name", "cli_launcher_names", "inherited_path"):
            note(name, getattr(environments, name))

    project = tmp_path / "part" / "app"
    project.mkdir(parents=True)
    all_of(project)
    all_of(str(project) + "/../app")
    (project / ".venv").mkdir()
    all_of(project)
    state = environments.install_state_dir(project)
    venv = state / "environments" / "one" / "venv"
    (venv / "lib" / "python3.13").mkdir(parents=True)
    state.joinpath("facts.json").write_text(json.dumps({"schema": 1, "packages": {"venv": {"environment": str(venv)}}}))
    all_of(project)
    note("version", environments.venv_python_version, venv)
    for text in ("version = 3.12.4\n", "home = /x\nversion_info = 3.11.1.final.0\n", "\ufeffversion=3.x\n", "version\n"):
        (venv / "pyvenv.cfg").write_text(text)
        note("version", environments.venv_python_version, venv)
        note("packages", environments.site_packages, venv)
    all_of(project)
    for venv_fact in (3, None, "/elsewhere"):
        state.joinpath("facts.json").write_text(json.dumps({"packages": {"venv": {"environment": venv_fact}}}))
        note(f"fact {venv_fact}", environments.committed_venv, project)
    for text in ("[]", "{", '{"packages": 3}', '{"packages": {"venv": 3}}', '{"packages": {}}'):
        state.joinpath("facts.json").write_text(text)
        note(f"facts {text}", environments.committed_venv, project)
    # An installation that belongs to another home.
    launcher = project / ".hermes" / "bin" / "hermes"
    launcher.parent.mkdir(parents=True)
    python = project.parent / "tools" / "python" / "bin" / "python3"
    python.parent.mkdir(parents=True)
    python.write_text("")
    launcher.write_text(f"#!/bin/sh\nexec '{python}' -I -c '\nimport sys'\n")
    key = environments.install_key(project)
    (project.parent / "installs" / key).mkdir(parents=True)
    (project.parent / "installs" / key / "facts.json").write_text("{}")
    all_of(project)
    for stamp in ("{}", '{"runtimeDir": "/a/../b"}', '{"runtimeDir": 3}', '{"runtimeDir": [1.5]}', '{"runtimeDir": true}',
                  '{"runtimeDir": 1.5}', '{"runtimeDir": {"a": 1}}', '{"runtimeDir": 0}', "[", "[]"):
        (project / "install-stamp.json").write_text(stamp)
        note(f"store {stamp}", environments.store_root, project)
        note(f"store below {stamp}", environments.store_root, project / "deeper")
        note(f"stamp {stamp}", runtime._install_stamp, project)
    # One that a package brought.
    payload = project.parent / "manifest.json"
    for manifest in ({"repo": "app"}, {"repo": "app", "venv": "venv", "store": "store", "runtime": {"commands": {"hermes": "bin/hermes2.exe"}}},
                     {"repo": "app", "venv": "../venv", "store": "../../x", "runtime": {"commands": {"hermes": "../bin/hermes"}}},
                     {"repo": "other"}, {"repo": "app", "venv": 3}, {"repo": "app", "runtime": {"commands": []}}, []):
        payload.write_text(json.dumps(manifest))
        all_of(project)
    payload.unlink()
    monkeypatch.setenv("HERMES_INSTALL_STATE_DIR", f" {tmp_path / 'named'} ")
    monkeypatch.setenv("HERMES_RUNTIME_DIR", f"{tmp_path}/x/../named-store")
    all_of(project)
    note("remember", environments.remember_inherited_path)
    monkeypatch.setenv("PATH", "/later")
    note("inherited", environments.inherited_path)


def test_generations(note, home):
    root = paths.repo_root()
    state = environments.install_state_dir(root)
    old, new = (state / "environments" / name for name in ("old", "new"))
    for folder in (old, new):
        (folder / "venv").mkdir(parents=True)
        (folder / ".lease-managed").touch()
        (folder / "venv" / "pyvenv.cfg").write_text("version = 3.14.6")
    from hermes_cli.runtime_state import lease_directory
    note("nothing", generation_retirement.superseded_reason, root)
    release = lease_directory(old), lease_directory(new)
    facts = state / "facts.json"
    facts.write_text(json.dumps({"packages": {"venv": {"environment": str(new / "venv")}}}))
    note("old", generation_retirement.superseded_generations, root)
    note("reason", generation_retirement.superseded_reason, root)
    (state / "publication.json").touch()
    note("changes now", generation_retirement.superseded_reason, root)
    (state / "publication.json").unlink()
    facts.write_text("{")
    note("broken", generation_retirement.superseded_reason, root)
    for end in release:
        end()


def test_receipts(note, home, monkeypatch):
    folder = home / "logs" / "update_receipts"
    files = lambda: sorted(path.read_text() if path.name != ".pm-write.lock" else "" for path in folder.glob("*"))
    note("nothing", receipt.finalize, "ok")
    note("snapshot", receipt.snapshot)
    outer = receipt.begin("sync")
    receipt.record_step("one", True)
    inner = receipt.begin("plugin-check")
    receipt.record_step("two ä", False, "why")
    receipt.record_refusal("lazy-install", "no")
    receipt.record_venv_rebuild(True, "why")
    receipt.record_feature_list(["a", "b"])
    receipt.record_feature_list(None)
    receipt.record_platform("linux-x64")
    receipt.record_plugin_checks([{"a": 1}, SimpleNamespace(to_json=lambda: {"b": [2]}), None])
    receipt.record_warning("ü")
    receipt.record_warning("two")
    note("inner", receipt.snapshot)
    note("end inner", receipt.finalize, "failed", 3, token=inner)
    note("outer", receipt.snapshot)
    note("end outer", receipt.finalize, "ok")
    note("files", files)
    note("last", receipt.last_completed)
    note("wrong", receipt.accept_worker_receipt, {"update_id": "a"}, "b")
    note("right", receipt.accept_worker_receipt, {"update_id": "a", "x": [1.5]}, "a")
    note("right", receipt.accept_worker_receipt, {"update_id": None}, None)
    note("for update", receipt.last_for_update, "a", consume=True)
    note("no more", receipt.last_for_update, "a")
    for id in (None, "", "b"):
        note(f"for update {id}", receipt.last_for_update, id)
    with receipt.worker_context("of worker"):
        note("in worker", receipt.last_completed)
        receipt.begin("sync")
        receipt._record(lambda open: open.update(more="x"))
        note("worker receipt", receipt.finalize, "ok")
        note("worker last", receipt.last_completed)
    note("after worker", receipt.last_completed)
    with pytest.raises(KeyError), receipt.worker_context(None):
        raise KeyError("a")
    note("latest", receipt.latest)
    for number in range(23):
        path = folder / f"pm_{number:02}.json"
        path.write_text(str(number))
        os.utime(path, (100 - number, 100 - number))
    note("rotate time", receipt.rotate_receipts, folder, "pm_*.json", keep=5, by_mtime=True)
    note("names", lambda: len(list(folder.glob("pm_*"))))
    note("rotate", receipt.rotate_receipts, folder, keep=2)
    note("rotate all", receipt._rotate, folder)
    for index, text in enumerate(("", "[]", "{", '{"a": 1.50}', "null")):
        (folder / f"read{index}").write_text(text)
        note(f"read {text}", receipt.read_receipt_file, folder / f"read{index}")
    note("read none", receipt.read_receipt_file, folder / "none")
    note("read folder", receipt.read_receipt_file, folder)
    note("pointers", receipt.publish_pointers, (folder, folder / "new"), b"x\n", pointers=("p.json", "q.json"))
    note("pointer", (folder / "new" / "p.json").read_bytes().decode)
    note("names", lambda: len(list(folder.glob("pm_*"))))
    with receipt.receipt_lock(folder):
        with receipt.receipt_lock(folder):
            note("publish", receipt.publish_receipt, folder, {"a": None}, archive_path=folder / "sub" / "x.json", pointers=("p.json", "q.json"),
                 rotate_pattern="pm_*.json", keep=0)
    note("files", lambda: sorted(str(path.relative_to(folder)) for path in folder.rglob("*")))
    monkeypatch.setenv("HERMES_HOME", "/dev/null/home")
    receipt.begin("sync")
    note("no folder", receipt.finalize, "ok")


def test_package_servers(note, home, tmp_path):
    user = tmp_path / "user"
    env = {"XDG_CONFIG_DIRS": f"{tmp_path}/a::{tmp_path}/b", "XDG_CONFIG_HOME": f"{tmp_path}/c"}
    note("files", index_config.pip_config_candidates, env)
    note("files", index_config.pip_config_candidates, {"PIP_CONFIG_FILE": os.devnull})
    for text in ("[global]\nindex-url = https://u:p%20@one/simple ; not a comment\n", "[global]\nINDEX-URL: https://two\n  /more\n",
                 "[DEFAULT]\nindex-url=https://three\n[global]\ntimeout=3\n", "[DEFAULT]\nindex-url=https://three\n", "index-url=https://four\n",
                 "[Global]\nindex-url=https://five\n", "# note\n[global]\n; note\nindex-url =\n", "[global]\nindex-url\n", "[install]\nno-binary = x\n"):
        (user / ".pip").mkdir(exist_ok=True)
        (user / ".pip" / "pip.conf").write_text(text)
        note(text, index_config.pip_conf_index_url, env)
    (tmp_path / "a" / "pip").mkdir(parents=True)
    (tmp_path / "a" / "pip" / "pip.conf").write_text("[global]\nindex-url = https://first\n")
    note("two files", index_config.pip_conf_index_url, env)
    note("own file", index_config.pip_config_candidates, {**env, "PIP_CONFIG_FILE": str(tmp_path / "a" / "pip" / "pip.conf")})
    note("no file", index_config.pip_config_candidates, {**env, "PIP_CONFIG_FILE": str(tmp_path / "none")})
    for more in ({}, {"UV_INDEX_URL": "https://uv", "UV_PYTHON": "3"}, {"PIP_INDEX_URL": " https://pip "}, {"UV_INDEX": ""},
                 {"PIP_EXTRA_INDEX_URL": "x", "PIP_TRUSTED_HOST": "y", "UV_INSECURE_HOST": "z", "UV_INDEX_A_PASSWORD": "p"}):
        note(str(more), index_config.bridged_index_settings, {**env, **more})
    from pm.environment import _base_environment
    note("base", _base_environment, {"PYTHONPATH": "a", "VIRTUAL_ENV": "b", "UV_CACHE_DIR": "c", "UV_INDEX": "d", "E": "f"})


def test_homes(note, home):
    note("none", plugins_state.dependency_homes)
    for name in ("work", "default", "Bad", ".work.staging-1", "b_2", "gone", "x" * 65):
        folder = home / "profiles" / name
        folder.mkdir(parents=True)
        if name != "gone":
            (folder / "config.yaml").touch()
    (home / "profiles" / "file").touch()
    note("some", plugins_state.dependency_homes)


WORKER = r'''#!{python}
import json, os, sys
send = lambda **row: print(json.dumps(row), flush=True)
message = json.loads(sys.stdin.readline())
sys.stderr.write("")
with open({log!r}, "a") as log:
    env = {{key: os.environ.get(key) for key in ("HERMES_HOME", "HERMES_RUNTIME_DIR", "HERMES_DISABLE_LAZY_INSTALLS", "PYTHONPATH", "UV_CACHE_DIR")}}
    print(json.dumps([sys.argv[1:4], sys.argv[5:], {{**message, "id": 0}}, env]), file=log)
    for row in json.loads({rows!r}):
        if row == "wait":
            row = json.loads(sys.stdin.readline())
            print(json.dumps({{**row, "id": 0}}), file=log)
        elif isinstance(row, int):
            sys.exit(row)
        else:
            send(**{{"id": message["id"], **row}})
    print("left:", len(sys.stdin.read()), file=log)
'''


@pytest.fixture
def worker(home, tmp_path, monkeypatch):
    folder = tmp_path / "runtime"
    (folder / "site").mkdir(parents=True)
    (folder / "pm-runtime.json").write_text('{"python": "python", "sitePackages": "site"}')
    (tmp_path / "root").mkdir()
    (tmp_path / "root" / "install-stamp.json").write_text(json.dumps({"distribution": "nix", "pmRuntime": str(folder)}))
    monkeypatch.setenv("HERMES_INSTALL_ROOT", str(tmp_path / "root"))
    log = tmp_path / "log"

    def answers(*rows):
        log.write_text("")
        program = folder / "python"
        program.unlink(missing_ok=True)
        program.write_text(WORKER.format(python=sys.executable, log=str(log), rows=json.dumps(rows)))
        program.chmod(0o755)
        return lambda: [json.loads(line) if line[0] in "[{" else line for line in log.read_text().splitlines()]

    return answers


DONE = {"type": "result", "result": None}


def test_worker_answers(note, worker, monkeypatch):
    monkeypatch.setenv("PYTHONPATH", "x")
    monkeypatch.setenv("UV_CACHE_DIR", "x")
    note("resident", runtime._resident_runtime)
    note("command", runtime.runtime_command, Path("/a/script.py"), ["b", "c"])
    note("command", runtime.runtime_command, Path("/a/script.py"), bootstrap=False)
    note("python", runtime.runtime_python)
    log = worker(DONE)
    note("ensure", client.ensure, "ripgrep")
    note("log", log)
    log = worker({**DONE, "receipt": {"update_id": None, "kind": "sync"}})
    note("ensure", client.ensure, "chromium", explicit=True, verify=False, base_env={"A": "b"})
    note("log", log)
    log = worker(DONE)
    note("sync", client.sync_venv, ["matrix"], explicit=True, automatic=["a"], carried=[])
    note("log", log)
    log = worker(DONE)
    note("lazy", client.sync_venv, ["matrix"])
    note("sync", client.sync_venv, None, project_root=Path("other"), evict_incompatible_plugins=True)
    note("log", log)
    from pm.plugin_inputs import Candidates, Members
    for plugins in (Members([Path("a")]), Members({Path("/a"): Path("b")}), Candidates(["/c"])):
        log = worker(DONE)
        note("plugins", client.sync_venv, plugins=plugins, repair=True)
        note("log", log)


@pytest.mark.parametrize("rows", [
    [{"type": "result", "error": {"type": kind, "message": "text"}}] for kind in
    ("ValueError", "TypeError", "KeyError", "OSError", "FileNotFoundError", "PermissionError", "Strange", "DownloadPaused", "SelectionChanged")
] + [
    [{"type": "result", "error": {"type": kind, "message": "m", "package": "venv", "cause": "c", "remedy": remedy}}]
    for kind, remedy in (("ResolutionConflict", "r"), ("InstallError", ""), ("BuildFailure", "r"))
] + [[0], [3], [{**DONE, "id": "other"}], [DONE, 4], [{**DONE, "receipt": {"update_id": "other"}}]])
def test_worker_errors(note, worker, rows):
    log = worker(*rows)
    note("ensure", client.ensure, "ripgrep")
    note("log", log)


def test_worker_calls(note, worker):
    log = worker({"type": "callback", "callback": "progress", "call": 1, "args": ["text", 2]}, "wait",
                 {"type": "callback", "callback": "download_progress", "call": 2, "args": [1, 9, {"a": [[0, 4], [6, 8]]}]}, "wait",
                 {"type": "callback", "callback": "progress", "call": 3, "args": []}, "wait", DONE)
    seen = []

    def progress(*args):
        seen.append(args)
        if not args:
            raise LookupError("no args")

    note("ensure", client.ensure, "ripgrep", progress=progress, download_progress=lambda *args: seen.append(args))
    note("seen", lambda: seen)
    note("log", log)


def test_worker_stops(note, worker):
    import threading
    pause = threading.Event()
    log = worker({"type": "callback", "callback": "progress", "call": 1, "args": []}, "wait", "wait",
                 {"type": "result", "error": {"type": "DownloadPaused", "message": "paused"}})
    note("ensure", client.ensure, "ripgrep", pause_event=pause, progress=lambda: threading.Timer(0.3, pause.set).start())
    note("log", log)
    note("paused before", client.ensure, "ripgrep", pause_event=pause)


@pytest.mark.parametrize("stamp", [{"distribution": "docker"}, {"distribution": "nix", "pmRuntime": "relative"}, {"distribution": "nix", "pmRuntime": "/none"},
                                   {"distribution": "git"}, {"payload": "full"}, {"payload": "bootstrap"}, [], "text"])
def test_stamps(note, home, tmp_path, monkeypatch, stamp):
    monkeypatch.setenv("HERMES_INSTALL_ROOT", str(tmp_path))
    (tmp_path / "install-stamp.json").write_text(json.dumps(stamp) if stamp != "text" else "{")
    note("resident", runtime._resident_runtime)
    note("command", runtime.runtime_command, Path("/x.py"), bootstrap=False)
    note("lazy sync", client.sync_venv, [], repair=False)
    note("receipts", lambda: sorted(path.read_text() for path in (home / "logs").rglob("*.json")))
