"""Cases for the tools, the resolver, the admission and the publication of plugin packages.

`dependency_cases.py <group>` answers for ferrmes. `dependency_cases.py <group> <hermes>` answers for Hermes v1.0.8.
Each case runs in its own process and its own home. A case whose name starts with `own` has no answer of Hermes: the
program folder takes the place of its core-only environment.
"""

import contextlib
import importlib.util
import io
import json
import multiprocessing
import os
from pathlib import Path
import re
import shutil
import stat
import sys
import tempfile
import threading
import traceback
from unittest.mock import patch

from dependency_world import World, archive, plugin, project, start, tree, wheel

GROUPS = {}


def case(function):
    group, _, name = function.__name__.partition("_")
    GROUPS.setdefault(group, {})[name] = function
    return function


def ensure(world, name, **kwargs):
    from pm.client import ensure

    return ensure(name, **kwargs)


def requests(world):
    """The downloads since the last look. The size of an archive follows from the paths of this run."""
    seen, world.server.requests[:] = list(world.server.requests), []
    return [" ".join([method, world.clean(path), re.sub(r"[1-9]\d+", "N", wanted or "")]) for method, path, wanted in seen]


@case
def tools_download_once(world):
    first = ensure(world, "uv")
    downloaded = requests(world)
    again = ensure(world, "uv", explicit=True)
    entry = next((world.home / "tools").glob("uv-*"))
    return {"tool": first.name, "requests": downloaded, "second": [again.name, requests(world)],
            "modes": [oct(stat.S_IMODE(path.stat().st_mode)) for path in (entry, entry / "uv", world.home / "tools/facts.json")],
            "store": sorted(world.clean(path.name) for path in (world.home / "tools").iterdir())}


@case
def tools_need_a_yes(world):
    world.config(world.home, "security:\n  allow_lazy_installs: false\n")
    refused = world.attempt(ensure, world, "uv"), requests(world)
    ensure(world, "uv", explicit=True)
    ensure(world, "uv")
    return {"refused": refused, "after a yes": len(requests(world)) > 0}


@case
def tools_answer_503_first(world):
    world.server.answers["/uv.tar.gz"] = [503]
    ensure(world, "uv")
    return requests(world)


@case
def tools_use_the_copy_when_the_source_is_gone(world):
    del world.server.files["/uv.tar.gz"]
    ensure(world, "uv")
    return requests(world)


@case
def tools_refuse_other_bytes(world):
    world.server.files["/uv.tar.gz"] = b"other bytes"
    digest = world.pins["packages"]["uv"]["artifacts"]
    world.server.files["/mirror/" + next(iter(digest.values()))["sha256"]] = b"other bytes"
    return world.attempt(ensure, world, "uv"), sorted(path.name for path in (world.home / "tools").glob("uv-*"))


@case
def tools_continue_a_cut_download(world):
    world.server.answers["/uv.tar.gz"] = ["cut", "cut"]
    ensure(world, "uv")
    return requests(world)


@case
def tools_pause(world):
    event = threading.Event()
    event.set()
    return world.attempt(ensure, world, "uv", explicit=True, pause_event=event), requests(world)


@case
def tools_repair_a_damaged_entry(world):
    ensure(world, "uv")
    requests(world)
    binary = next((world.home / "tools").glob("uv-*")) / "uv"
    binary.unlink()
    ensure(world, "uv")
    missing = binary.is_file(), requests(world)
    binary.write_text("#!/bin/sh\nexit 1\n", encoding="utf-8")
    ensure(world, "uv", explicit=True)
    return {"missing": missing, "changed": ["exec " in binary.read_text(encoding="utf-8"), requests(world)]}


@case
def tools_refuse_a_program_that_does_not_start(world):
    for name in world.pins["packages"]["uv"]["artifacts"]:
        world.pins["packages"]["uv"]["artifacts"][name] = world.server.put(
            "broken.tar.gz", archive("gz", {"uv": "#!/bin/sh\necho invented >&2; exit 3\n"}))
    world.pin()
    return world.attempt(ensure, world, "uv"), sorted(path.name for path in (world.home / "tools").glob("uv-*"))


@case
def tools_follow_a_new_pin(world):
    ensure(world, "uv")
    world.pins["packages"]["uv"] = {"version": "0.13.6", "artifacts": {
        target: world.server.put("new.tar.gz", archive("gz", {"uv": "#!/bin/sh\necho 'uv 0.13.6'\n"}))
        for target in world.pins["packages"]["uv"]["artifacts"]}}
    world.pin()
    requests(world)
    ensure(world, "uv")
    return requests(world), sorted(
        world.clean(path.name) for path in (world.home / "tools").glob("uv-*"))


@case
def tools_unknown_name(world):
    return world.attempt(ensure, world, "invented-tool")


@case
def tools_settings(world):
    from pm.downloader import _https_required
    from pm.install import lazy_installs_allowed

    answers = {}
    for text in [None, "", "allow_lazy_installs: false", "allow_lazy_installs: 'no'", "allow_lazy_installs: ${LAZY}",
                 "allow_lazy_installs: 1", "require_https_downloads: true", "require_https_downloads: 'true'"]:
        (world.home / "config.yaml").unlink(missing_ok=True)
        if text is not None:
            world.config(world.home, text and f"security:\n  {text}\n")
        answers[str(text)] = [lazy_installs_allowed(), _https_required()]
    for text in ["security: []\n", "a: [\n", "- x\n"]:
        world.config(world.home, text)
        answers[text] = [lazy_installs_allowed(), _https_required()]
    world.config(world.home, "")
    for value in ["Yes", "0", "true "]:
        os.environ["HERMES_DISABLE_LAZY_INSTALLS"] = value
        answers["variable " + value] = lazy_installs_allowed()
    return answers


@case
def tools_node_packages(world):
    from pm.workspace import install_node_sidecar

    def install(folder, **kwargs):
        answer = install_node_sidecar(folder, **kwargs)
        ran = {name: (folder / "node_modules" / name).read_text(encoding="utf-8").strip()
               for name in ("npm-call", "npm-node") if (folder / "node_modules" / name).is_file()}
        return [answer and world.clean(answer), ran, len(requests(world))]

    plain, locked, bad = (world.directory / name for name in ("plain", "locked", "bad"))
    answers = {"no package.json": install(tree(world.directory / "none", {"plugin.yaml": "name: none\n"}))}
    tree(plain, {"package.json": "{}"})
    tree(locked, {"package.json": "{}", "package-lock.json": "{}"})
    tree(bad, {"package.json": "{}", "refuse": ""})
    world.config(world.home, "security:\n  allow_lazy_installs: false\n")
    answers["without a yes"] = install(plain)
    answers["after a yes"] = install(plain, explicit=True)
    answers["with a lock file"] = install(locked, explicit=True)
    answers["npm refuses"] = install(bad, explicit=True)
    return answers


@case
def tools_no_node_to_get(world):
    from pm.workspace import install_node_sidecar

    world.server.files = {name: data for name, data in world.server.files.items() if data is world.uv_archive}
    folder = tree(world.directory / "plain", {"package.json": "{}"})
    with patch("time.sleep", lambda _: None):
        return world.clean(install_node_sidecar(folder, explicit=True)), (folder / "node_modules").exists()


def verbs(calls):
    return [" ".join(word for word in call.split() if word in
                     ("venv", "lock", "sync", "cache", "clean", "pip", "check", "--compile-bytecode")) for call in calls]


def shown(world, call, *args, **kwargs):
    """An answer, and what the person at the terminal sees."""
    output = io.StringIO()
    with contextlib.redirect_stderr(output), patch("time.sleep", lambda _: None):
        answer = call(*args, **kwargs) if call == world.refused else world.attempt(call, *args, **kwargs)
    return answer, [line for line in world.clean(output.getvalue()).splitlines() if "retrying" in line or "again" in line]


def breaks(world, *lines):
    (world.directory / "uv-breaks").write_text("".join(line + "\n" for line in lines), encoding="utf-8")


@case
def resolver_damaged_cache(world):
    plugin(world.home, "alpha", "fixture-dep==1.0")
    plugin(world.home, "beta", "fixture-extra")
    world.enable("alpha")
    world.uv_calls()
    (record,) = (world.home / "cache").rglob("archive-v0/*/fixture_dep-1.0.dist-info/WHEEL")
    # A machine that stops during an install leaves a file with its size and without its text.
    record.unlink()
    record.write_bytes(b"\0" * 60)
    answer, notes = shown(world, world.enable, "beta")
    return {"error": answer, "shown": notes, "calls": verbs(world.uv_calls()), "installed": world.installed()}


@case
def resolver_damaged_cache_each_time(world):
    """Each try finds another damaged package, until the rounds are over."""
    plugin(world.home, "alpha", "fixture-dep==1.0")
    breaks(world, *(f"sync error: Failed to install: other_{letter}-1.0-py3-none-any.whl (other-{letter}==1.0)\\n  "
                    "Caused by: The wheel is invalid: missing RECORD" for letter in "abcdefghij"))
    answer, notes = shown(world, world.refused, world.enable, "alpha")
    return {"error": answer, "shown": notes, "calls": verbs(world.uv_calls())}


@case
def resolver_bytecode_fails(world):
    plugin(world.home, "alpha", "fixture-dep==1.0")
    breaks(world, "sync error: Failed to bytecode-compile Python file in: venv")
    answer, notes = shown(world, world.enable, "alpha")
    return {"error": answer, "shown": notes, "calls": verbs(world.uv_calls()), "installed": world.installed()}


SLOW = "sync error: Failed to download `fixture-dep==1.0`\\n  Caused by: operation timed out"


@case
def resolver_slow_download(world):
    plugin(world.home, "alpha", "fixture-dep==1.0")
    breaks(world, SLOW)
    answer, notes = shown(world, world.enable, "alpha")
    return {"error": answer, "shown": notes, "calls": verbs(world.uv_calls()), "installed": world.installed()}


@case
def resolver_slow_download_twice(world):
    plugin(world.home, "alpha", "fixture-dep==1.0")
    breaks(world, SLOW, SLOW)
    answer, notes = shown(world, world.refused, world.enable, "alpha")
    return {"error": answer, "shown": notes, "calls": verbs(world.uv_calls())}


GIT = "lock error: Git operation failed\\n  fatal: unable to access 'https://host.invalid/a.git/': Connection refused"


@case
def resolver_git_connection(world):
    plugin(world.home, "alpha", "fixture-dep==1.0")
    breaks(world, GIT)
    with patch("time.sleep", lambda _: None):
        world.enable("alpha")
        once = verbs(world.uv_calls())
        plugin(world.home, "beta", "fixture-extra")
        breaks(world, GIT, GIT, GIT)
        never = world.refused(world.enable, "beta")
    return {"once": once, "never": never, "calls": verbs(world.uv_calls())}


@case
def resolver_check_fails(world):
    plugin(world.home, "alpha", "fixture-dep==1.0")
    breaks(world, "pip error: invented failure of the check")
    answer = world.refused(world.enable, "alpha")
    return answer, sorted((world.state() / "environments").glob("*"))


@case
def resolver_conflicts(world):
    answers = {}
    plugin(world.home, "alpha", "fixture-dep==1.0")
    world.enable("alpha")
    for name, requirement in [("core", "fixture-core==2.0"), ("extra-of-core", "fixture-all==2.0"),
                              ("other-plugin", "fixture-dep==2.0"), ("nowhere", "fixture-absent"),
                              ("core-range", "fixture-core>1,<2")]:
        plugin(world.home, name, requirement)
        answers[name] = world.refused(world.enable, name)
    return answers


@case
def resolver_moves_a_package_of_a_package(world):
    """Hermes holds only its own direct packages at their version. What they bring may move for a plugin."""
    wheel(world.wheels, "fixture-base", "2.0")
    plugin(world.home, "alpha", "fixture-base==2.0")
    world.enable("alpha")
    return world.installed()


BACKEND = """import zipfile
from pathlib import Path

def build_wheel(wheel_directory, config_settings=None, metadata_directory=None):
    name = "invented_build-1.0-py3-none-any.whl"
    with zipfile.ZipFile(Path(wheel_directory) / name, "w") as archive:
        archive.writestr("invented_build.py", Path("source.py").read_bytes())
        for part, text in [("METADATA", "Metadata-Version: 2.1\\nName: invented-build\\nVersion: 1.0\\n"),
                           ("WHEEL", "Wheel-Version: 1.0\\nRoot-Is-Purelib: true\\nTag: py3-none-any\\n"), ("RECORD", "")]:
            archive.writestr("invented_build-1.0.dist-info/" + part, text)
    return name

build_editable = build_wheel
"""
BUILD = '[build-system]\nrequires = []\nbuild-backend = "backend"\nbackend-path = ["."]\n'


@case
def resolver_builds_a_plugin(world):
    files = {"pyproject": project("invented-build", ["fixture-dep==1.0"], build=BUILD),
             "backend.py": BACKEND, "source.py": "VALUE = 1\n"}
    for home in (world.home, world.profile):
        plugin(home, "built", **files)
    world.enable("built")
    world.enable("built", home=world.profile)
    both = world.installed()
    broken = plugin(world.home, "broken", pyproject=project("invented-broken", build=BUILD),
                    **{"backend.py": "def build_editable(*args): raise RuntimeError('invented')\n"})
    return both, world.refused(world.enable, broken.name)


def plugins_of(home):
    from pm.plugins_state import read_home_selection

    return (read_home_selection(home) or {}).get("plugins")


@case
def admission_accepts(world):
    """What a person may put in a plugin, and what its environment then holds."""
    answers = {}
    vendored = world.directory / "vendored"
    vendored.mkdir()
    wheel(vendored, "fixture-vendored")
    local = f'[tool.uv.sources]\nfixture-vendored = {{ path = "{vendored}/fixture_vendored-1.0-py3-none-any.whl" }}\n'
    for name, files in {
        "legacy": {"manifest": "name: legacy\npip_dependencies: [fixture-dep==1.0]\n"},
        "modern": {"pyproject": project("modern", ["fixture-dep"])},
        "invented": {"folder": "other-name", "manifest": "name: invented\npython_dependencies: [fixture-dep]\n"},
        "group/inner": {"manifest": "name: inner\npython_dependencies: [fixture-dep]\n"},
        "of-hermes": {"pyproject": project("of-hermes", ["hermes-agent>=1.0", "fixture-dep"])},
        "own-extra": {"pyproject": project("own-extra", ["own-extra[more]"], more=(
            '[project.optional-dependencies]\nmore = ["fixture-extra"]\nunused = ["fixture-absent"]\n'))},
        "for-all": {"pyproject": project("for-all", ["fixture-dep"], more=(
            '[project.optional-dependencies]\nall = ["fixture-extra"]\n'))},
        "groups": {"pyproject": project("groups", ["fixture-dep"], more='[dependency-groups]\ndev = ["fixture-absent"]\n')},
        "sources": {"pyproject": project("sources", ["fixture-vendored"], more=local)},
        "marker": {"manifest": "name: marker\npython_dependencies: [\"fixture-absent; python_version < '3'\", fixture-dep]\n"},
    }.items():
        home = world.home / "profiles" / name.replace("/", "-")
        home.mkdir()
        world.config(home, "plugins:\n  enabled: []\n")
        plugin(home, files.pop("folder", name), **files)
        answers[name] = [world.attempt(world.enable, name, home=home), plugins_of(home), world.installed()]
        # The next one starts with an empty selection.
        world.config(home, "plugins:\n  enabled: []\n")
    return answers


@case
def admission_refuses(world):
    """The refusals before a build: nothing changes and uv is not asked for a solution."""
    answers = {}
    for name, files in {
        "misfit": {"manifest": "name: misfit\nrequires_hermes: '>=999'\npython_dependencies: [fixture-dep]\n"},
        "new-manifest": {"manifest": "name: new-manifest\nmanifest_version: 999\n"},
        "newer-agent": {"pyproject": project("newer-agent", ["hermes-agent>=999", "fixture-dep"])},
        "not-a-list": {"manifest": "name: not-a-list\npython_dependencies: fixture-dep\n"},
        "not-a-name": {"manifest": "name: not-a-name\npython_dependencies: ['no name @@@']\n"},
        "not-yaml": {"manifest": "name: [\n"},
        "not-toml": {"pyproject": "[project\n"},
        "old-python": {"pyproject": project("old-python", ["fixture-dep"], python="<3")},
        "bad-python": {"pyproject": project("bad-python", ["fixture-dep"], python="three")},
    }.items():
        plugin(world.home, name, **files)
        answers[name] = world.refused(world.enable, name)
    return answers, verbs(world.uv_calls())


@case
def admission_with_a_broken_second_profile(world):
    plugin(world.home, "alpha", "fixture-dep==1.0")
    answers = {}
    for text in ["plugins: [invalid]\n", "{ not yaml", "memory: wrong", "plugins:\n  enabled: wrong"]:
        world.config(world.profile, text)
        answers[text] = world.refused(world.enable, "alpha")
    world.config(world.profile, "")
    world.enable("alpha")
    return answers, world.installed()


@case
def admission_writes_the_config(world):
    plugin(world.home, "alpha", "fixture-dep==1.0")
    config = world.home / "config.yaml"
    answers = {}
    for name, text in {
        "text and values": "# comment\nquoted: \"yes\"\nplain: yes\noctal: 010\nplugins:\n  disabled: [beta, alpha]\n  other: 1\n",
        "no plugins": "model: m\n", "empty": "", "none": None,
    }.items():
        config.unlink(missing_ok=True)
        if text is not None:
            world.config(world.home, text)
            config.chmod(0o640)
        answers[name] = [world.attempt(world.enable, "alpha"), config.read_text(encoding="utf-8"),
                         oct(stat.S_IMODE(config.stat().st_mode))]
    config.unlink()
    config.symlink_to(world.directory / "nowhere.yaml")
    answers["dangling link"] = world.attempt(world.enable, "alpha"), config.is_symlink()
    return answers


@case
def admission_with_a_memory_provider(world):
    plugin(world.home, "alpha", "fixture-dep==1.0")
    plugin(world.home, "provider", "fixture-extra")
    world.config(world.home, "memory:\n  provider: provider\nplugins:\n  enabled: []\n")
    world.enable("alpha")
    return world.installed()


def during_the_build(action):
    """Run `action` once, while the change is being prepared and before it is published."""
    from pm.environment import PythonEnvironment

    check, done = PythonEnvironment.check, []

    def edit(self, *args, **kwargs):
        check(self, *args, **kwargs)
        if not done:
            done.append(True)
            action()

    return patch.object(PythonEnvironment, "check", edit)


@case
def admission_while_the_config_changes(world):
    """Another program writes a config.yaml while this one builds."""
    answers = {}
    for name, second, text in [
        ("own selection", False, "plugins:\n  enabled: [other]\n"),
        ("own provider", False, "memory:\n  provider: other\nplugins:\n  enabled: []\n"),
        ("own other key", False, "answer: kept\nplugins:\n  enabled: []\n"),
        ("second selection", True, "plugins:\n  enabled: [other]\n"),
        ("second other key", True, "answer: kept\nplugins:\n  enabled: []\n"),
    ]:
        with inner_world(world, name.replace(" ", "-")) as each:
            plugin(each.home, "alpha", "fixture-dep==1.0")
            home = each.profile if second else each.home
            with during_the_build(lambda each=each, home=home, text=text: each.config(home, text)):
                problem = each.attempt(each.enable, "alpha")
            assert not (each.state() / "publication.json").exists()
            answers[name] = [problem, (home / "config.yaml").read_text(encoding="utf-8"), each.installed()]
    return answers


@case
def admission_while_a_config_appears(world):
    config = world.home / "config.yaml"
    config.unlink()
    plugin(world.home, "alpha", "fixture-dep==1.0")
    with during_the_build(lambda: world.config(world.home, "model: theirs\n")):
        return world.attempt(world.enable, "alpha"), config.read_text(encoding="utf-8")


@case
def admission_without_a_yes(world):
    """A build that nobody asked for."""
    from pm.client import sync_venv
    from pm.plugin_inputs import Selection

    plugin(world.home, "alpha", "fixture-dep==1.0")
    chosen = {"home": str(world.home), "enabled": ["alpha"], "disabled": []}
    world.config(world.home, "security:\n  allow_lazy_installs: false\nplugins:\n  enabled: []\n")
    refused = world.refused(sync_venv, plugins=Selection(chosen))
    world.config(world.home, "plugins:\n  enabled: []\n")
    sync_venv(plugins=Selection(chosen))
    return refused, world.installed()


@case
def admission_while_another_installs(world):
    from hermes_cli import runtime_state
    from pm.client import sync_venv
    from pm.plugin_inputs import Selection

    plugin(world.home, "alpha", "fixture-dep==1.0")
    held, release = os.pipe()
    ready, tell = os.pipe()

    def hold():
        os.close(release)
        with runtime_state.runtime_lock(world.root):
            os.write(tell, b"1")
            os.read(held, 1)

    holder = threading.Thread(target=in_a_process, args=[hold])
    holder.start()
    os.read(ready, 1)
    with patch.object(runtime_state, "INSTALL_LOCK_TIMEOUT_SECONDS", 0.2):
        unasked = world.refused(sync_venv, plugins=Selection({"home": str(world.home), "enabled": ["alpha"], "disabled": []}))
    threading.Timer(0.5, os.write, [release, b"1"]).start()
    asked = world.attempt(world.enable, "alpha")
    holder.join()
    return unasked, asked, world.installed()


@case
def admission_after_the_config_changed(world):
    """The file changes after the command read it, while the installation waits for its lock."""
    from pm import install

    answers = {}
    for name, text in [("selection", "plugins:\n  enabled: [other]\n"), ("other key", "answer: kept\nplugins:\n  enabled: []\n")]:
        with inner_world(world, name.replace(" ", "-")) as each:
            plugin(each.home, "alpha", "fixture-dep==1.0")
            lock = install._venv_install_lock

            def after_the_wait(each=each, text=text, lock=lock, **kwargs):
                each.config(each.home, text)
                return lock(**kwargs)

            with patch.object(install, "_venv_install_lock", after_the_wait):
                problem = each.attempt(each.enable, "alpha")
            answers[name] = [problem, (each.home / "config.yaml").read_text(encoding="utf-8"), each.installed()]
            answers[f"{name}, again"] = each.attempt(each.enable, "alpha"), plugins_of(each.home), each.installed()
    return answers


def staged_update(world, *requirements, active=True, installed=True, **files):
    """An installed plugin with its record, and a new version of it beside the home."""
    target = world.home / "plugins" / "example"
    world.config(world.home, f"plugins:\n  enabled: [{'example' if active else ''}]\n")
    target.parent.mkdir(exist_ok=True)
    (target.parent / ".install-metadata.json").write_text('{"example": {"revision": "old"}}\n', encoding="utf-8")
    if installed:
        plugin(world.home, "example", **{"code.py": "old\n"})
    staged = plugin(world.staging, "example", *requirements, **({"code.py": "new\n"} | files))
    return staged, target


def publish(world, staged, target, **kwargs):
    return world.publish(staged, target, **({"old": {"example": {"revision": "old"}}} | kwargs))


def tree_state(world, target):
    metadata = target.parent / ".install-metadata.json"
    return {"code": (target / "code.py").read_text(encoding="utf-8").strip() if target.is_dir() else None,
            "metadata": json.loads(metadata.read_text(encoding="utf-8")), "installed": world.installed(),
            "beside": sorted(path.name for path in target.parent.iterdir() if path.name.startswith((".previous", ".publish")))}


@case
def publication_of_a_tree(world):
    answers = {}
    for active in (True, False):
        for installed in (True, False):
            with inner_world(world, f"{active}-{installed}") as each:
                staged, target = staged_update(each, "fixture-dep==1.0", active=active, installed=installed)
                publish(each, staged, target)
                answers[f"active={active} installed={installed}"] = tree_state(each, target) | {"staged": staged.exists()}
    return answers


@case
def publication_of_an_inactive_tree(world):
    """No other plugin counts for a tree that is off, unless somebody turns it on in the meantime."""
    from pm import install

    staged, target = staged_update(world, "fixture-dep==1.0", active=False)
    sibling = plugin(world.home, "sibling", manifest="name: [")
    config = "plugins:\n  enabled: [sibling]\n"
    world.config(world.home, config)
    publish(world, staged, target)
    answers = {"with a broken sibling": tree_state(world, target)}
    shutil.rmtree(sibling)
    unbuilt = install._publish_unbuilt

    def turned_on(*args):
        world.config(world.home, "plugins:\n  enabled: [example]\n")
        return unbuilt(*args)

    staged, target = staged_update(world, "fixture-dep==1.0", active=False)
    with patch.object(install, "_publish_unbuilt", turned_on):
        problem = world.attempt(publish, world, staged, target)
    return answers | {"turned on": [problem, tree_state(world, target), staged.exists()]}


@case
def publication_under_the_old_key(world):
    """The config still names a plugin by the key that it had as a part of Hermes."""
    world.config(world.home, "plugins:\n  enabled: [google_meet]\n")
    staged = plugin(world.staging, "google-meet", "fixture-dep==1.0")
    world.publish(staged, world.home / "plugins" / "google-meet")
    return world.installed()


@case
def publication_refuses(world):
    answers = {}
    for name, files in {
        "manifest is not yaml": {"manifest": "name: ["}, "newer manifest": {"manifest": "manifest_version: 999\n"},
        "newer hermes": {"manifest": "requires_hermes: '>=999'\n"}, "another name": {"manifest": "name: other\n"},
    }.items():
        staged, target = staged_update(world, **files)
        answers[name] = world.refused(publish, world, staged, target)
    staged, target = staged_update(world)
    answers["no record"] = world.refused(publish, world, staged, target, new={})
    answers["other old record"] = world.refused(publish, world, staged, target, old={"example": {"revision": "other"}})
    answers["other old tree"] = world.refused(publish, world, staged, target, digest="other")
    answers["conflict"] = world.refused(publish, world, plugin(world.staging, "example", "fixture-core==2.0"), target)
    outside = world.directory / "plugins" / "example"
    answers["outside the home"] = world.refused(publish, world, staged, outside, digest=None)
    answers["not in plugins"] = world.refused(publish, world, staged, world.home / "other" / "example", digest=None)
    inside = plugin(target, "example")
    answers["inside its target"] = world.refused(publish, world, inside, target)
    link = target.parent / "link"
    link.symlink_to(target)
    answers["a link"] = world.refused(publish, world, staged, link, new={"link": {}}, old={})
    return answers


@case
def publication_while_files_change(world):
    answers = {}
    for name, path, text in [
        ("metadata", "plugins/.install-metadata.json", '{"example": {"revision": "theirs"}}\n'),
        ("other metadata", "plugins/.install-metadata.json", '{"example": {"revision": "old"}, "sibling": {"revision": "theirs"}}\n'),
        ("broken metadata", "plugins/.install-metadata.json", "{"),
        ("target", "plugins/example/code.py", "theirs\n"),
        ("staged", None, "theirs\n"),
        ("sibling", "plugins/sibling/plugin.yaml", "name: sibling\npython_dependencies: [fixture-dep==2.0]\n"),
    ]:
        with inner_world(world, name.replace(" ", "-")) as each:
            staged, target = staged_update(each, "fixture-dep==1.0")
            plugin(each.home, "sibling", "fixture-extra")
            each.config(each.home, "plugins:\n  enabled: [example, sibling]\n")
            edited = each.home / path if path else staged / "code.py"
            with during_the_build(lambda edited=edited, text=text: edited.write_text(text, encoding="utf-8")):
                problem = each.attempt(publish, each, staged, target)
            assert not (each.state() / "publication.json").exists()
            metadata = (target.parent / ".install-metadata.json").read_text(encoding="utf-8")
            answers[name] = [problem, (target / "code.py").read_text(encoding="utf-8"), metadata, each.installed()]
    return answers


def in_a_process(call, quiet=False):
    """Run `call` in a copy of this process, and return its exit code."""
    child = os.fork()
    if child == 0:
        code = 1
        try:
            call()
            code = 0
        except BaseException:
            if not quiet or not isinstance(sys.exception(), SystemExit):
                traceback.print_exc()
        finally:
            sys.stderr.flush()
            os._exit(code)
    return os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])


def dies_after(phase, payload, target):
    """Stop the process right after one durable write, as a machine that loses its power."""
    from hermes_cli import runtime_state
    from pm import publication
    from pm.lock import Facts

    write, replace, record = runtime_state._atomic_bytes, os.replace, Facts.record_state

    def after_write(path, data):
        write(path, data)
        if (phase == "journal" and path.name == "publication.json") or (phase == "payload" and path == payload):
            os._exit(17)

    def after_replace(source, destination):
        replace(source, destination)
        if (phase == "backup" and Path(destination).name.startswith(".previous-")) or (
                phase == "tree" and Path(destination) == target):
            os._exit(17)

    def after_record(self, *args, **kwargs):
        record(self, *args, **kwargs)
        if phase == "commit":
            os._exit(17)

    publication.durable_write_bytes = runtime_state._atomic_bytes = after_write
    os.replace, Facts.record_state = after_replace, after_record


def publication_death(world, kind, phase):
    """Die at one point of a change, start again, and look what is there."""
    staged, target = staged_update(world, "fixture-dep==1.0", active=kind == "tree")
    if kind == "selection":
        plugin(world.home, "example", "fixture-dep==1.0")
    before = world.snapshot()
    payload = world.home / "config.yaml" if kind == "selection" else target.parent / ".install-metadata.json"

    def change():
        dies_after(phase, payload, target)
        world.enable("example") if kind == "selection" else publish(world, staged, target)

    died = in_a_process(change)
    journal = world.state() / "publication.json"
    left = journal.is_file()

    def boot():
        if world.reference is None:
            from ferrmes_dependency_runtime import boot

            boot(world.root)
        else:
            from pm.environments import activate_dependencies

            activate_dependencies(world.root)
        __import__("fixture_dep" if phase == "commit" else "fixture_core")

    sys.path.append(str(world.purelib))
    started = in_a_process(boot)
    return {"died": died, "journal": left, "started": started, "journal after": journal.is_file(),
            "as before": world.snapshot() == before, "enabled": plugins_of(world.home)["enabled"], **tree_state(world, target)}


@case
def publication_while_the_config_changes(world):
    """Another program writes config.yaml in the short time between the checks and the end of a change."""
    from hermes_cli.config_backend import write_config_key
    from pm import publication

    write, answers = publication.durable_write_bytes, {}
    for name, moment, edit in [
        ("selection", "publication.json", lambda each: each.config(each.home, "plugins:\n  enabled: [other]\n")),
        ("other key", "publication.json", lambda each: each.config(each.home, "answer: kept\nplugins:\n  enabled: []\n")),
        ("with the lock", "config.yaml", lambda each: write_config_key(each.home / "config.yaml", "answer", "kept")),
    ]:
        with inner_world(world, name.replace(" ", "-")) as each:
            plugin(each.home, "alpha", "fixture-dep==1.0")
            writers = []

            def write_and_edit(path, data, each=each, moment=moment, edit=edit, writers=writers):
                writer = threading.Thread(target=edit, args=[each])
                if path.name == moment == "publication.json":
                    write(path, data)
                    writer.start()
                    writer.join()
                elif path.name == moment and not writers:
                    # A writer that waits for its lock is still there after this time, and it writes after the change.
                    writer.start()
                    writer.join(0.3)
                    write(path, data)
                else:
                    return write(path, data)
                writers.append(writer)

            with patch.object(publication, "durable_write_bytes", write_and_edit):
                problem = each.attempt(each.enable, "alpha")
            for writer in writers:
                writer.join()
            assert len(writers) == 1 and not (each.state() / "publication.json").exists()
            answers[name] = [problem, (each.home / "config.yaml").read_text(encoding="utf-8"), each.installed()]
    return answers


@case
def publication_change_after_a_death(world):
    """The next installation comes without a start of the gateway between them."""
    answers = {}
    for phase in ("journal", "payload", "commit"):
        with inner_world(world, phase) as each:
            plugin(each.home, "example", "fixture-dep==1.0")
            plugin(each.home, "other", "fixture-extra")

            def change(each=each, phase=phase):
                dies_after(phase, each.home / "config.yaml", None)
                each.enable("example")

            died = in_a_process(change)
            tries = [[each.attempt(each.enable, "other"), plugins_of(each.home), each.installed()] for _ in range(2)]
            answers[phase] = {"died": died, "tries": tries, "journal": (each.state() / "publication.json").exists()}
    return answers


for kind, phases in {"selection": ("journal", "payload", "commit"),
                     "tree": ("journal", "backup", "tree", "payload", "commit")}.items():
    for phase in phases:
        GROUPS.setdefault("publication", {})[f"death_{kind}_{phase}"] = (
            lambda world, kind=kind, phase=phase: publication_death(world, kind, phase))


@case
def publication_own_no_packages_left(world):
    """Without a plugin that has packages, ferrmes goes back to the program folder. Hermes builds an environment for its
    own packages alone."""
    from pm.environments import committed_venv

    plugin(world.home, "plain")
    plugin(world.home, "satisfied", "fixture-core>=1")
    world.enable("plain")
    world.enable("satisfied")
    assert world.installed() is None and not world.uv_calls(), "a plugin without new packages needs no build"
    assert not list((world.home / "tools").glob("uv-*")), "and no uv"
    staged, target = staged_update(world, "fixture-dep==1.0")
    publish(world, staged, target)
    assert "fixture_dep-1.0" in world.installed()
    staged = plugin(world.staging, "example", **{"code.py": "newer\n"})
    world.publish(staged, target, old={"example": {"revision": "new"}})
    assert world.installed() is None and committed_venv(world.root) is None
    assert (target / "code.py").read_text(encoding="utf-8") == "newer\n"
    assert not (world.state() / "publication.json").exists()
    return plugins_of(world.home)


MEMBERS = {
    "satisfied": {"pyproject": project("p", ["fixture-core>=1,<2"])},
    "satisfied by a package of a package": {"pyproject": project("p", ["fixture-base"])},
    "satisfied, legacy": {"manifest": "name: p\npython_dependencies: ['fixture-core>=1']\n"},
    "missing": {"pyproject": project("p", ["fixture-core", "fixture-dep==1.0"])},
    "conflict": {"pyproject": project("p", ["fixture-core>=2"])},
    "from the extra of the program": {"pyproject": project("p", ["fixture-all==1.0"])},
    "url": {"pyproject": project("p", ["fixture-core @ https://host.invalid/fixture_core-1.0-py3-none-any.whl"])},
    "unknown extra": {"pyproject": project("p", ["fixture-core[more]"])},
    "build system": {"pyproject": project("p", build='[build-system]\nrequires = ["invented"]\nbuild-backend = "invented"\n')},
    "package": {"pyproject": project("p", ["fixture-core"], uv="[tool.uv]\npackage = true\n")},
    "sources": {"pyproject": project("p", ["fixture-core"], uv='[tool.uv.sources]\nfixture-core = { path = "x" }\n')},
    "groups": {"pyproject": project("p", more='[dependency-groups]\ndev = ["fixture-dep"]\n')},
    "dev": {"pyproject": project("p", more='[tool.uv]\ndev-dependencies = ["fixture-dep"]\n')},
    "extra nobody selects": {"pyproject": project("p", more='[project.optional-dependencies]\nmore = ["fixture-dep"]\n')},
    "extra with the name of one of the program": {
        "pyproject": project("p", more='[project.optional-dependencies]\nall = ["fixture-dep"]\n')},
    "extra that the program has": {
        "pyproject": project("p", more='[project.optional-dependencies]\nall = ["fixture-all==1.0"]\n')},
    "own extra": {"pyproject": project("p", ["p[more]"], more='[project.optional-dependencies]\nmore = ["fixture-dep"]\n')},
    "own extra for another system": {
        "pyproject": project("p", ["fixture-dep", "p[more]; sys_platform == 'invented'"],
                             more='[project.optional-dependencies]\nmore = ["fixture-core>=2"]\n')},
    "own extra behind another one": {
        "pyproject": project("p", ["fixture-dep", "p[more]; extra == 'all'"],
                             more='[project.optional-dependencies]\nmore = ["fixture-extra"]\nall = []\n')},
    "sources of what nobody selects": {
        "pyproject": project("p", ["fixture-dep"], more='[project.optional-dependencies]\nmore = ["fixture-extra"]\n'
                             '[dependency-groups]\ndev = ["fixture-all"]\n[tool.uv.sources]\n'
                             'fixture-extra = { path = "x" }\nfixture-all = { path = "y" }\n')},
    "version of the code": {"pyproject": '[project]\nname = "p"\ndynamic = ["version"]\ndependencies = ["fixture-dep"]\n'},
    "the program itself": {"pyproject": project("p", ["hermes-agent[all]>=1"])},
    "python": {"pyproject": project("p", ["fixture-core"], python="<3.12")},
    "tooling": {"pyproject": "[tool.ruff]\nline-length = 100\n", "manifest": "name: p\npython_dependencies: [fixture-dep]\n"},
    "no table": {"pyproject": "project = 1\n", "manifest": "name: p\npython_dependencies: [fixture-dep]\n"},
    "external": {"manifest": "name: p\npython_runtime: external\npython_dependencies: [fixture-dep]\n"},
    "nothing": {},
}


@case
def members_who_needs_an_environment(world):
    """Is the plugin part of the common environment, why, and what does uv then read for it?"""
    from pm.plugin_declarations import assess_workspace_membership, read_python_declaration
    from pm.workspace import _workspace_member, select_workspace_members

    answers = {}
    for name, files in MEMBERS.items():
        folder = plugin(world.home, name.replace(" ", "-").replace(",", ""), **files)
        declaration = read_python_declaration(folder)
        found = assess_workspace_membership(declaration, project_root=world.root, base_site_packages=world.purelib)
        answers[name] = {"needs": found.needs_member, "reasons": [version_free(each) for each in found.reasons],
                         "unsatisfied": list(found.unsatisfied_requirements), "installs": found.pyproject_installs,
                         "selected": select_workspace_members([folder]) == [folder]}
        if found.needs_member and "python" not in name:
            member = _workspace_member(folder, world.directory / "member", identity=folder, extras=["all"])
            answers[name]["member"] = world.clean((member / "pyproject.toml").read_text(encoding="utf-8"))
    return answers


def version_free(text):
    return text.replace("{}.{}.{}".format(*sys.version_info), "PYTHON")


@case
def members_shared_by_homes(world):
    """The same plugin in more homes is one member, as long as it declares the same."""
    from pm.workspace import _workspace_member, members_stamp

    def copies(**changes):
        found = []
        for index in range(3):
            home = world.directory / f"copy-{len(list(world.directory.glob('copy-*')))}"
            files = {"pyproject": project("shared", ["fixture-dep"]), "code.py": f"{index}\n"}
            found.append(plugin(home, "shared", **(files | (changes if index == 1 else {}))))
        root = world.directory / f"member-{home.name}"
        return {"members": len({_workspace_member(each, root, identity=each) for each in found}),
                "stamp of one": members_stamp(found) == members_stamp(found[:1])}

    return {
        "same": copies(), "other code": copies(**{"code.py": "other\n", "README.md": "other\n"}),
        "other requirement": copies(pyproject=project("shared", ["fixture-dep>=1"])),
        "other python": copies(pyproject=project("shared", ["fixture-dep"], python=">=3.12")),
        "a build": copies(pyproject=project("shared", ["fixture-dep"], build=BUILD)),
    }


@case
def members_of_all_homes(world):
    """Which plugins of which homes count."""
    from hermes_constants import mark_named_profile_deleted
    from pm.plugins_state import dependency_homes, enabled_plugins_ordered
    from pm.publication import candidate_members

    profiles = world.profile.parent
    for home in (world.home, world.profile, profiles / "retired", profiles / "Bad Name", profiles / ".work.staging-1"):
        for name in ("one", "group/two", "provider", "unused"):
            plugin(home, name, "fixture-dep")
        world.config(home, "memory: {provider: provider}\nplugins:\n  enabled: [one, group/two, unused, gone]\n  disabled: [unused]\n")
    model = "name: {0}\nkind: model-provider\npython_dependencies: [fixture-dep]\n"
    plugin(world.home, "model-providers/chosen", manifest=model.format("chosen"))
    plugin(world.home, "model", manifest=model.format("model"))
    (profiles / "ghost" / "plugins").mkdir(parents=True)
    mark_named_profile_deleted(profiles / "retired")

    def short(path):
        return str(path.relative_to(world.home))

    answers = {"homes": [short(path) for path in dependency_homes()],
               "enabled": {short(path): names for path, names in enabled_plugins_ordered().items()},
               "members": sorted(short(path) for path in candidate_members())}
    for text in ["", "null", "plugins: {}", "[]", "plugins: wrong", "{ not yaml", "plugins:\n  enabled: wrong"]:
        world.config(world.home, text)
        found = {}
        problem = world.attempt(lambda: found.update(enabled_plugins_ordered()))
        answers[f"config {text!r}"] = problem or [short(path) for path in found]
    config = world.home / "config.yaml"
    config.unlink()
    config.symlink_to(config)
    answers["config is a loop"] = world.attempt(enabled_plugins_ordered)
    return answers


@case
def members_by_another_name(world):
    """An entry can name a plugin by its folder, its manifest or the key that it had as a part of Hermes."""
    from pm.publication import candidate_members

    needs = "python_dependencies: [fixture-dep]\n"
    for folder, name in {"google-meet": "google-meet", "qqbot": "qqbot", "flat": "same", "REPO/plugin": "same",
                         "OTHER/plugin": "lone-name"}.items():
        plugin(world.home, folder, manifest=f"name: {name}\n{needs}")
    answers = {}

    def look(enabled, disabled=()):
        world.config(world.home, "plugins: " + json.dumps({"enabled": enabled, "disabled": list(disabled)}))
        try:
            return sorted(str(path.relative_to(world.home / "plugins")) for path in candidate_members())
        except ValueError as problem:
            return world.clean(str(problem))

    for enabled, disabled in [
        (["google_meet"], []), (["google_meet"], ["google-meet"]), (["google-meet"], ["google_meet"]),
        (["platforms/qqbot"], []), (["qqbot-platform"], []), (["platforms/qqbot"], ["qqbot"]), (["qqbot"], ["platforms/qqbot"]),
        (["flat"], []), (["same"], []), (["REPO/plugin"], []), (["REPO/plugin", "flat"], ["flat"]), (["lone-name"], []),
        (["plugin"], []), (["flat"], ["same"]), (["Flat"], []),
    ]:
        answers[f"{enabled} without {disabled}"] = look(enabled, disabled)
    plugin(world.home, "google_meet", manifest=f"name: google_meet\n{needs}")
    answers["a plugin of the person has the old key"] = look(["google_meet"], ["google-meet"])

    provider = f"name: {{}}\nkind: model-provider\n{needs}"
    nested = plugin(world.home, "model-providers/nested", manifest=provider.format("nested"))
    plugin(world.home, "on", manifest=provider.format("on"))
    answers["model providers"] = look([]), look([], ["on", "model-providers/nested"]), look([], ["nested"])
    # A link to itself gives an error of the system, also for root.
    for victim in (nested / "plugin.yaml", nested, nested.parent):
        shutil.rmtree(victim) if victim.is_dir() else victim.unlink()
        victim.symlink_to(victim)
        answers[f"unreadable {victim.relative_to(world.home)}"] = look([])
        victim.unlink()
        plugin(world.home, "model-providers/nested", manifest=provider.format("nested"))
    return answers


@case
def members_missing_packages(world):
    """What the loader calls missing in a process that holds fixture-core 1.0 only."""
    from hermes_cli.plugins_loader import missing_python_dependencies
    from hermes_cli.plugins_manifest import PluginManifest

    sys.path.append(str(world.purelib))
    wanted = ["fixture-core", "fixture-core>=2", "fixture-dep>=1", "fixture-dep; python_version < '3.0'"]
    listed = f"python_dependencies: {json.dumps(wanted)}\n"
    folders = {
        "listed": {"manifest": f"name: listed\n{listed}"},
        "old name": {"manifest": f"name: old name\npip_dependencies: {json.dumps(wanted)}\n"},
        "external": {"manifest": f"name: external\npython_runtime: external\n{listed}"},
        "pyproject": {"manifest": f"name: pyproject\n{listed}", "pyproject": project("pyproject", ["fixture-extra"])},
        "broken": {"manifest": f"name: broken\n{listed}", "pyproject": "[project"},
    }
    answers = {name: missing_python_dependencies(PluginManifest(name=name, path=str(plugin(world.home, name, **files))))
               for name, files in folders.items()}
    return answers | {"no folder": missing_python_dependencies(PluginManifest(name="entry", python_dependencies=wanted))}


def install(world, options, *requirements, **files):
    """`plugins install` of the plugin `example`: its exit code, its output and what is there afterwards."""
    repo = world.directory / "repo"
    if not repo.exists():
        repo.mkdir()
        world.git(repo, "init", "--quiet")
    plugin(repo, "example", *requirements, **files)
    world.git(repo, "add", "--all")
    world.git(repo, "commit", "--quiet", "--allow-empty", "--message", "Fixture")
    code, output = world.install(f"{repo.as_uri()}#plugins/example", **options)
    # An environment without a package of a plugin is the program folder in ferrmes, and Hermes builds one more.
    installed = [each for each in world.installed() or () if not re.match("fixture_(core|base|all)-", each)]
    if not installed:
        output = [line for line in output if not line.startswith(("  → ", "  ✓ "))]
    target = world.home / "plugins" / "example"
    return {"code": code, "output": output, "installed": installed,
            "tree": {path.name: path.read_text(encoding="utf-8") for path in sorted(target.iterdir())},
            "config": (world.home / "config.yaml").read_text(encoding="utf-8")}


@case
def installation_with_packages(world):
    """The environment of an active plugin is ready before its new version is in its place."""
    on = {"enable": True, "yes_deps": True}
    return {
        "nobody says yes": install(world, {"enable": True}, "fixture-dep==1.0"),
        "a yes": install(world, {**on, "force": True}, "fixture-dep==1.0"),
        "another version": install(world, {"yes_deps": True, "force": True}, "fixture-dep==2.0", **{"new.txt": "new\n"}),
        "nobody says yes to a new package": install(world, {"force": True}, "fixture-extra"),
        "a package that is nowhere": install(world, {**on, "force": True}, "fixture-nowhere==1.0"),
        "no packages": install(world, {**on, "force": True}),
    }


@case
def installation_of_a_memory_provider(world):
    """`memory.provider` turns it on, and only with its packages."""
    code = "class Example(MemoryProvider):\n    pass\n"
    world.config(world.home, "plugins:\n  enabled: []\n  disabled: [example]\n")
    on = {"enable": True, "yes_deps": True, "force": True}
    return {
        "a package that is nowhere": install(world, on, "fixture-nowhere==1.0", **{"__init__.py": code}),
        "a package": install(world, on, "fixture-dep==1.0", **{"__init__.py": code}),
        "another version": install(world, on, "fixture-dep==2.0", **{"__init__.py": code}),
    }


def program_start(world, wanted=("fixture_core", "fixture_dep")):
    """Start the program: how it ends, what it prints, and the packages that it has then."""
    errors, found = world.directory / "errors", world.directory / "found"

    def boot():
        with errors.open("w") as stream, contextlib.redirect_stderr(stream):
            sys.path.append(str(world.purelib))
            if world.reference is None:
                from ferrmes_dependency_runtime import UnusablePackages, start

                try:
                    start(world.root)
                except UnusablePackages as exc:
                    print(f"ferrmes: {exc}", file=sys.stderr)
                    raise SystemExit(1) from None
            else:  # the end of hermes_bootstrap.py
                from hermes_cli._early_recovery import recover_if_needed
                from pm.environments import activate_dependencies, install_state_permission_message

                try:
                    recover_if_needed(world.root)
                    activate_dependencies(world.root)
                except (RuntimeError, OSError) as exc:
                    text = isinstance(exc, PermissionError) and install_state_permission_message(world.root, exc)
                    print(f"hermes: {text or f'{exc}; run `hermes pm repair`'}", file=sys.stderr)
                    raise SystemExit(1) from None
        versions = {name: getattr(__import__(name), "VERSION") if importlib.util.find_spec(name) else None for name in wanted}
        found.write_text(json.dumps(versions))

    found.unlink(missing_ok=True)
    code = in_a_process(boot, quiet=True)
    text = re.sub(r"(?m)^(hermes|ferrmes): ", "<program>: ", world.clean(errors.read_text()))
    return {"code": code, "output": text.splitlines(), "packages": json.loads(found.read_text()) if found.exists() else None}


def with_packages(world):
    """A home whose plugin has a package. The answer is the folder of its environment."""
    plugin(world.home, "example", "fixture-dep==1.0")
    world.enable("example")
    return world.selected().parent


@case
def start_after_a_lost_environment(world):
    """The start builds it again from its record, and not from what the plugins and the settings say today."""
    lost = with_packages(world)
    plugin(world.home, "example", "fixture-dep==2.0")
    world.config(world.profile, "plugins: {\n")
    world.config(world.home, (world.home / "config.yaml").read_text() + "security:\n  allow_lazy_installs: false\n")
    shutil.rmtree(lost / "venv")
    answers = {"no environment": program_start(world)}
    state, again = world.state(), world.selected().parent
    answers |= {
        "another folder": again != lost, "installed": world.installed(), "marker": (state / ".repair-incomplete").exists(),
        "lock": oct(stat.S_IMODE((state / ".recovery.lock").stat().st_mode)),
        "finished": sorted(path.name for path in again.glob(".*")),
        "record": sorted(json.loads((state / "facts.json").read_text())["packages"]["venv"])}
    shutil.rmtree(next(again.glob("venv/lib/python*/site-packages")))
    return answers | {"no packages in it": program_start(world), "nothing lost": program_start(world)}


@case
def start_after_a_lost_generation(world):
    """Nothing says what was in it. Three starts try, and moving the folder of the installation away helps."""
    shutil.rmtree(with_packages(world))
    marker = world.state() / ".repair-incomplete"
    answers = {f"start {number}": [program_start(world), json.loads(marker.read_text())] for number in (1, 2, 3, 4)}
    world.state().rename(world.directory / "away")
    answers["moved away"] = program_start(world)
    world.enable("example")
    return answers | {"installed again": program_start(world)}


@case
def start_with_a_damaged_record(world):
    with_packages(world)
    facts, journal, marker = (world.state() / name for name in ("facts.json", "publication.json", ".repair-incomplete"))
    good = facts.read_text()
    venv = json.loads(good)["packages"]["venv"]
    answers = {}
    for name, value in {
        "empty": "", "half": good[:40], "a list": "[]",
        "no text": json.dumps({"schema": 1, "packages": {"venv": {**venv, "environment": 5}}}),
        "outside": json.dumps({"schema": 1, "packages": {"venv": {**venv, "environment": str(world.root / ".venv")}}}),
        "no lock": json.dumps({"schema": 1, "packages": {"venv": {**venv, "environment": "/nowhere", "resolved_lock": None}}}),
        "no extras": json.dumps({"schema": 1, "packages": {"venv": {"environment": "/nowhere"}}}),
    }.items():
        facts.write_text(value)
        answers[f"facts: {name}"] = [program_start(world), marker.exists() and marker.read_text()]
        marker.unlink(missing_ok=True)
    facts.write_text(good)
    for name, value in {
        "empty": "", "half": "{", "a tree without paths": '{"kind": "plugin"}',
        "settings outside": json.dumps({"kind": "selection", "config": "/nowhere/config.yaml", "previous": None}),
    }.items():
        journal.write_text(value)
        answers[f"journal: {name}"] = [program_start(world), journal.read_text() == value]
    return answers


@case
def start_on_another_python(world):
    """The packages of another Python version stay out, and the program goes on."""
    venv = with_packages(world) / "venv"
    config = venv / "pyvenv.cfg"
    config.write_text(re.sub(r"(?m)^(version\w*) = 3\.\d+", r"\1 = 3.9", config.read_text()))
    next(venv.glob("lib/python*")).rename(venv / "lib/python3.9")
    return program_start(world)


@case
def start_beside_another_installation(world):
    """The files of an installation with another folder are not for this program."""
    with_packages(world)
    other = world.state().with_name("0123456789abcdef")
    target, metadata = world.home / "plugins/partial", world.home / "plugins/.install-metadata.json"
    tree(target, {"plugin.yaml": "name: partial\n"})
    metadata.write_text("{}")
    unfinished = json.dumps({
        "kind": "plugin", "target": str(target), "backup": str(target.with_name(f".previous-{'0' * 32}")),
        "metadata": str(metadata), "target_existed": False, "facts_before": None, "metadata_before": None,
        "metadata_after": "e30="})
    other.mkdir()
    answers = {}
    for name, value in {"empty": "", "half": "{", "unfinished": unfinished}.items():
        (other / "publication.json").write_text(value)
        answers[name] = [program_start(world), (other / "publication.json").read_text() == value, target.exists()]
    other.chmod(0o500)
    answers["nobody may write"] = program_start(world)
    other.chmod(0o700)
    return answers


@case
def start_without_the_right_to_write(world):
    shutil.rmtree(with_packages(world) / "venv")
    world.state().chmod(0o500)
    answer = program_start(world)
    world.state().chmod(0o700)
    return answer


@case
def start_while_another_repairs(world):
    from hermes_cli._early_recovery import _claim_recovery_lock

    shutil.rmtree(with_packages(world) / "venv")
    lock = _claim_recovery_lock(world.root)
    answer = program_start(world)
    os.close(lock)
    return [answer, (world.state() / ".repair-incomplete").exists()]


@case
def start_after_a_stopped_repair(world):
    """The program stops when the new environment is recorded, and the next start repairs one more time."""
    from pm.lock import Facts

    shutil.rmtree(with_packages(world) / "venv")
    marker, record = world.state() / ".repair-incomplete", Facts.record_state

    def stop(self, *args, **kwargs):
        record(self, *args, **kwargs)
        os._exit(17)

    with patch.object(Facts, "record_state", stop):
        stopped = program_start(world)
    return [stopped["code"], marker.read_text(), program_start(world), marker.exists()]


@contextlib.contextmanager
def inner_world(world, name):
    """One more home for the same case. The answers of two trees must not meet."""
    patch.stopall()
    directory = world.directory / f"inner-{name}"
    with patch.dict(os.environ, HERMES_HOME=str(directory / "home")):
        each = World(directory, world.reference)
        try:
            yield each
        finally:
            each.server.shutdown()


def run(work):
    """One case in its own process, because Hermes keeps homes and settings in its modules."""
    group, name, reference, directory = work
    os.environ["HERMES_HOME"] = str(directory / name / "home")
    try:
        world = World(directory / name, reference)
        return name, json.loads(json.dumps(GROUPS[group][name](world))), None
    except BaseException:
        return name, None, traceback.format_exc()


def main():
    group, reference = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else None
    start(reference)
    # Each case is a copy of this process, so the modules are read once.
    import hermes_cli.plugins_admission  # noqa: F401
    import pm.client  # noqa: F401
    import pm.install  # noqa: F401
    import pm.publication  # noqa: F401

    chosen = os.environ.get("CASE")
    names = [name for name in GROUPS[group] if (reference is None or not name.startswith("own_")) and chosen in (None, name)]
    with tempfile.TemporaryDirectory() as directory, multiprocessing.get_context("fork").Pool(
            min(len(names), 4), maxtasksperchild=1) as pool:
        answers, failed = {}, False
        for name, answer, problem in pool.imap(run, [(group, name, reference, Path(directory).resolve()) for name in names]):
            answers[name] = answer
            if problem:
                failed = True
                print(f"{name}: {problem}", file=sys.stderr)
    print(json.dumps(answers, indent=1, sort_keys=True, ensure_ascii=False))
    sys.exit(failed)


if __name__ == "__main__":
    main()
