#!/usr/bin/env python3
"""Runs `plugins install` with invented plugins, and compares all that a user can see of it in Hermes and in ferrmes.

    python plugin_install_oracle.py prepare CHECKOUT            gets the tools that Hermes installs a plugin with, once
    python plugin_install_oracle.py hermes CHECKOUT [CASE...]   prints the answers of Hermes; run it with its Python
    python plugin_install_oracle.py names CHECKOUT              prints the variables of Hermes, for ferrmes_env_names.py
    python plugin_install_oracle.py ferrmes PROGRAM [CASE...]   compares ferrmes with the answers, for `cargo test`

Both sides get the same Git repositories, homes, answers at the terminal and unfinished journals, from
crates/plugins/tests/hermes/install_cases.py. The answers are in install-answers.json beside it. An answer holds the exit
code, the whole output, and each file, link and permission in the home. HERMES_RUNTIME_DIR is a folder for the tools of
Hermes. Only `prepare` uses the network.
"""

import base64
from concurrent.futures import ThreadPoolExecutor
import contextlib
import difflib
import fcntl
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import pty
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import termios
import threading
import time

KIT = Path(__file__).resolve().parent
CASES = KIT.parent / "crates/plugins/tests/hermes/install_cases.py"
ANSWERS = CASES.with_name("install-answers.json")
COMMIT = "a6a705983d77be85fa50121eb5f7768f4f6c321d"
# The command without the first start of Hermes, which gets default plugins from the network.
INSTALL = """\
import argparse
from hermes_logging import setup_logging
setup_logging(mode='cli')
from hermes_cli.plugins_cmd import plugins_command
from hermes_cli.subcommands.plugins import build_plugins_parser
root = argparse.ArgumentParser(prog='hermes')
build_plugins_parser(root.add_subparsers(), cmd_plugins=plugins_command)
args = root.parse_args()
args.func(args)
"""
NAMES = """\
import textwrap
from hermes_cli.auth import PROVIDER_REGISTRY
from hermes_cli.config import _EXTRA_ENV_KEYS, OPTIONAL_ENV_VARS
names = {*OPTIONAL_ENV_VARS, *_EXTRA_ENV_KEYS, *(name for row in PROVIDER_REGISTRY.values() for name in row.api_key_env_vars)}
passwords = {name for name, row in OPTIONAL_ENV_VARS.items() if isinstance(row, dict) and row.get("password") is True}
for part in (names, passwords):
    print(textwrap.fill(' '.join(sorted(part)), 118, break_long_words=False), end="\\n\\n")
"""
# Stops the program with all its processes, as a computer that loses its power. STOP is the start of the name of a file or
# folder and a number: the program stops right after it put that name in its place for that time.
STOP = """\
import os, signal
how, wanted, last = os.environ['STOP'].split()
replace, last = os.replace, int(last)
def replace_and_stop(source, target, **options):
    global last
    last -= os.path.basename(target).startswith(wanted)
    if how == 'fail' and not last:
        last = -1
        raise OSError(28, 'No space left on device', target)
    replace(source, target, **options)
    if not last:
        os.killpg(0, signal.SIGKILL)
os.replace = replace_and_stop
"""
# The package manager of Hermes is another process, which takes no module from its surroundings.
STOP_WORKER = f"""\
exec({STOP!r})
import subprocess
start = subprocess.Popen.__init__
run = {STOP + "import runpy, sys; sys.argv.pop(0); runpy.run_path(sys.argv[0], run_name='__main__')"!r}
def start_worker(self, command, *rest, **options):
    words = [str(word).endswith('/pm/worker.py') for word in command] if isinstance(command, list) else ()
    place = words.index(True) if any(words) else 0
    start(self, [*command[:place], '-c', run, *command[place:]] if place else command, *rest, **options)
subprocess.Popen.__init__ = start_worker
"""
# `Install::run` in crates/plugins/src/install.rs, in a Python that takes the lines above.
RUN = """
import sys, types
import ferrmes_library
from ferrmes_dependency_runtime import start
from pm.paths import repo_root
start(repo_root())
folder, _, _, source, *options = sys.argv[1:]
for name in ('catalog', 'install'):
    module = types.ModuleType(f'ferrmes_plugin_{name}')
    sys.modules[module.__name__] = module
    exec(open(f'{folder}/{name}.py').read(), module.__dict__)
module.redact = str
module.run(source, '--force' in options, '--enable' in options, None, False, False, False)
"""
# A run needs about two seconds. A slow computer with many tests at once can need much more.
PATIENCE = float(os.environ.get("PATIENCE", 120))


class Side:
    """The program to judge."""

    def __init__(self, kind, path):
        self.hermes = kind != "ferrmes"
        path = Path(path).resolve()
        if self.hermes:
            head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=path, text=True).strip()
            assert head == COMMIT, f"{path} is not Hermes v1.0.8"
            # Hermes looks for a newer catalog. Without a network it takes the one of its checkout.
            tools = Path(os.environ["HERMES_RUNTIME_DIR"]).absolute()
            alone = [] if kind == "prepare" else [shutil.which("unshare"), "--map-current-user", "--net"]
            self.command = [*alone, sys.executable, "-B", "-c", INSTALL]
            self.start = [*self.command[:-2], "-m", "hermes_cli.main"]
            self.env = {"PYTHONPATH": str(path), "HERMES_RUNTIME_DIR": str(tools)}
            # Hermes makes an environment of packages for each home, and enabling a plugin needs one. The homes of the
            # cases share the one that `prepare` makes.
            self.key = hashlib.sha256(str(path).encode()).hexdigest()[:16]
            self.prepared = tools / "prepared"
        else:
            self.command = self.start = [str(path)]
            self.env = {}
            # `.venv/bin/hermes` in the program folder. Each program folder has its own records in a home.
            self.key = hashlib.sha256(str(path.parents[2]).encode()).hexdigest()[:16]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest() if path.exists() else None


def put(folder, files):
    """Writes files. A value is a text, bytes, None to delete, or a dict: link, mode, text."""
    for name, value in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        spec = value if isinstance(value, dict) else {"text": value}
        if path.is_symlink() or path.is_file():
            path.unlink()
        elif "link" not in spec and spec.get("text", "") is None:
            shutil.rmtree(path)
        if "link" in spec:
            path.symlink_to(spec["link"])
        elif (text := spec.get("text")) is not None:
            path.write_bytes(text if isinstance(text, bytes) else text.encode())
        if "mode" in spec:
            path.chmod(spec["mode"])


class Run:
    """One case in its own folder."""

    def __init__(self, side, case, root):
        self.side, self.case, self.root = side, case, root
        self.home, self.repo = root / "home", root / "repo"
        self.home.mkdir()
        self.state = self.home / "installs" / side.key
        if side.hermes and side.prepared != root:
            self.state.mkdir(parents=True)
            prepared = side.prepared / "home/installs" / side.key
            for name in ("environments", "pm-runtime"):
                (self.state / name).symlink_to(prepared / name)
            shutil.copy(prepared / "facts.json", self.state)
        self.revisions = []
        self.env = {
            "PATH": f"{root}/bin:/usr/bin:/bin", "HOME": str(root), "HERMES_HOME": str(self.home), "COLUMNS": "1000",
            "LINES": "50", "TERM": "unknown", "NO_COLOR": "1", "LC_ALL": "C.UTF-8",
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull, "GIT_ALLOW_PROTOCOL": "file", **side.env,
            **case.get("env", {})}

    def git(self, *args):
        env = {**self.env, "PATH": "/usr/bin:/bin", "GIT_AUTHOR_DATE": "2026-01-02T03:04:05Z",
               "GIT_COMMITTER_DATE": "2026-01-02T03:04:05Z"}
        return subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                               "-c", "commit.gpgSign=false", "-c", "core.symlinks=true", *args], cwd=self.repo, env=env,
                              check=True, capture_output=True, text=True).stdout.strip()

    def commits(self):
        self.repo.mkdir()
        self.git("init", "-q", "-b", "main")
        for number, tree in enumerate(self.case.get("commits", [{"plugin.yaml": "name: demo\nversion: 1\n"}])):
            for path in self.repo.iterdir():
                if path.name != ".git":
                    shutil.rmtree(path) if path.is_dir() and not path.is_symlink() else path.unlink()
            put(self.repo, tree)
            self.git("add", "--force", ".")
            self.git("commit", "--allow-empty", "-qm", f"Version {number}")
            self.revisions.append(self.git("rev-parse", "HEAD"))
        if self.case.get("tag"):  # its own object, and not another name for the commit
            self.git("tag", "-a", "-m", "Fixture", "release")
            self.revisions.append(self.git("rev-parse", "release"))
        self.git("config", "uploadpack.allowAnySHA1InWant", "true")
        self.git("config", "uploadpack.allowFilter", "true")

    def fill(self, text):
        text = text.replace("{url}", self.repo.as_uri()).replace("{root}", str(self.root))
        for number, revision in enumerate(self.revisions):
            text = text.replace(f"{{rev{number}}}", revision).replace(f"{{REV{number}}}", revision.upper())
        return text

    def tidy(self, text):
        text = text.replace(str(self.root), "<root>").replace("\r\n", "\n")
        text = re.sub(r"\binstalls/[0-9a-f]{16}\b", "installs/<installation>", text)
        text = re.sub(r"\.install-(?!metadata)[a-z0-9_]{8}\b", ".install-<stage>", text)
        text = re.sub(r"\.previous-[0-9a-f]{32}\b", ".previous-<stage>", text)
        text = re.sub(r"\S*/getpass\.py:\d+", "getpass.py", text)
        text = re.sub(r"\.corrupt\.\d{8}-\d{6}\b", ".corrupt.<time>", text)
        # A panel is as wide as the longest path in it.
        return re.sub(r"─{3,}", "───", re.sub(r"│ {20,}", "│ ", re.sub(r" {2,}│", " │", text)))

    def step(self, step):
        if "commit" in step:
            self.git("reset", "-q", "--hard", self.revisions[step["commit"]])
        put(self.home, {name: self.fill(value) if isinstance(value, str) else value
                        for name, value in step.get("home", {}).items()})
        if "journal" in step:
            self.journal(step["journal"])
        if "together" in step:
            with ThreadPoolExecutor(len(step["together"])) as pool:
                return sorted(pool.map(self.call, step["together"]), key=json.dumps)
        with contextlib.ExitStack() as stack:
            if "busy" in step:  # another process holds this lock
                path = self.home / step["busy"]
                path.parent.mkdir(parents=True, exist_ok=True)
                fcntl.flock(stack.enter_context(path.open("w")), fcntl.LOCK_EX)
            requests = stack.enter_context(self.gateway(step))
            answer = self.call(step)
        if requests:
            answer["requests"] = requests
        if "stop" in step:
            answer["files"] = self.files()
        return answer

    def call(self, step):
        command = self.side.start if step.get("start") else self.side.command
        env = {**self.env, **{name: self.fill(value) for name, value in step.get("env", {}).items()}}
        if how := {"stop", "fail"} & step.keys():
            env["STOP"] = f"{min(how)} {step[min(how)]}"
            if self.side.hermes:
                put(self.root, {"stop/sitecustomize.py": STOP_WORKER})
                env["PYTHONPATH"] = f"{self.root}/stop:{env['PYTHONPATH']}"
            else:
                command = [str(Path(command[0]).with_name("python")), "-c", STOP + RUN, str(CASES.parents[2] / "src")]
        command = [*command, *step.get("before", ()), "plugins", "install", *map(self.fill, step.get("args", ["{url}"]))]
        if "talk" in step:
            code, output = self.talk(command, env, step["talk"] if self.side.hermes else step.get("ferrmes_talk", step["talk"]))
            return {"code": code, "terminal": self.tidy(output)}
        with subprocess.Popen(command, env=env, cwd=self.root, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, text=True, umask=step.get("umask", 0o022), start_new_session=True) as child:
            alarm = threading.Timer(PATIENCE, os.killpg, (child.pid, signal.SIGKILL))
            alarm.start()
            try:
                if "interrupt" in step:
                    while child.poll() is None and not (self.root / step["interrupt"]).exists():
                        time.sleep(0.01)
                    os.killpg(child.pid, signal.SIGINT)  # Ctrl-C at a terminal reaches each program of the command.
                stdout, stderr = child.communicate(step.get("stdin", ""))
            finally:
                alarm.cancel()
        answer = {"code": child.returncode, "stdout": self.tidy(stdout)}
        if stderr:
            # Each program has its own lines of code in a traceback.
            stderr = re.sub(r"(?m)^ .*\n", "", stderr) if "interrupt" in step else stderr
            # An error that nobody expected: Python prints its own traceback for Hermes, and ferrmes prints one line.
            text = re.sub(r"(?s)Traceback .*\n(?=\S+: )|^ferrmes: (?=\w+Error: )", "", stderr)
            answer["stderr"] = self.tidy(re.sub(r"^(hermes|ferrmes): ", "<program>: ", text))
        return answer

    def talk(self, command, env, talk):
        """Answers each question when it stands at the terminal. A hidden question also waits until the echo is off."""
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, b"\x32\x00\xe8\x03\x00\x00\x00\x00")  # 50 lines of 1000 columns
        child = subprocess.Popen(["setsid", "--ctty", "--wait", *command], stdin=slave, stdout=slave, stderr=slave, env=env,
                                 cwd=self.root, umask=0o022)
        os.close(slave)
        seen, start, questions = "", 0, list(talk)
        alarm = threading.Timer(PATIENCE, child.kill)
        alarm.start()
        try:
            while True:
                try:
                    data = os.read(master, 65536)
                except OSError:  # Linux ends a pseudoterminal with EIO, not with an empty read.
                    break
                if not data:
                    break
                seen += data.decode()
                while questions and (at := seen.find(questions[0][0], start)) >= 0:
                    question, reply = questions.pop(0)
                    start = at + len(question)
                    if reply.startswith("hidden:"):
                        reply = reply.removeprefix("hidden:")
                        while termios.tcgetattr(master)[3] & termios.ECHO:
                            time.sleep(0.01)
                    os.write(master, self.fill(reply).encode())
        finally:
            alarm.cancel()
            os.close(master)
        code = child.wait()
        assert not questions, f"{self.case['name']}: no question {questions[0][0]!r} in\n{seen}"
        return code, seen

    @contextlib.contextmanager
    def gateway(self, step):
        """A gateway of this home for one step: `gateway` is its answer, or None for one that does not answer."""
        requests = []
        if "gateway" not in step:
            yield requests
            return
        with contextlib.ExitStack() as stack:
            lock = stack.enter_context((self.home / "gateway.lock").open("w"))
            fcntl.flock(lock, fcntl.LOCK_EX)
            stack.callback((self.home / "gateway.lock").unlink)
            if self.side.hermes:  # Hermes knows its gateway by this file and the command line of the process in it.
                put(self.root, {"gateway/hermes": {"text": "#!/bin/sh\nread line\n", "mode": 0o755}})
                process = stack.enter_context(subprocess.Popen([self.root / "gateway/hermes", "gateway", "run"],
                                                               stdin=subprocess.PIPE))
                put(self.home, {"gateway.pid": json.dumps({"pid": process.pid, "kind": "hermes-gateway",
                                                           "argv": ["hermes", "gateway", "run"]})})
                stack.callback((self.home / "gateway.pid").unlink)
            if step["gateway"] is not None:
                server = stack.enter_context(socket.socket(socket.AF_UNIX, socket.SOCK_STREAM))
                path = self.home / "gateway.sock"
                server.bind(str(path))
                path.chmod(0o600)
                stack.callback(path.unlink)
                server.listen()
                server.settimeout(0.05)
                over = threading.Event()

                def serve():
                    while not over.is_set():
                        with contextlib.suppress(TimeoutError):
                            peer, _ = server.accept()
                            with peer, peer.makefile("rwb") as stream:
                                request = json.loads(stream.readline())
                                requests.append({"verb": request["verb"],
                                                 "params": json.loads(self.tidy(json.dumps(request.get("params"))))})
                                stream.write(json.dumps({"ok": True, "result": step["gateway"]}).encode() + b"\n")

                thread = threading.Thread(target=serve)
                thread.start()
                stack.callback(thread.join)
                stack.callback(over.set)
            yield requests

    def journal(self, changes):
        """Leaves the files of a Hermes that stopped when a new version of a plugin and its source were in their places."""
        plugins = self.home / "plugins"
        target, backup, metadata = plugins / "demo", plugins / f".previous-{'0' * 32}", plugins / ".install-metadata.json"
        after = (json.dumps({"demo": {"pinned": False, "revision": "1" * 40, "source": "https://example.invalid/demo"}},
                            indent=2, sort_keys=True) + "\n").encode()
        row = {"kind": "plugin", "target": str(target), "backup": str(backup), "metadata": str(metadata),
               "target_existed": True, "facts_before": digest(self.state / "facts.json"), "metadata_before": None,
               "metadata_after": base64.b64encode(after).decode()}
        row.update({name: self.fill(value) for name, value in changes.items()})
        self.state.mkdir(parents=True, exist_ok=True)
        (self.state / "publication.json").write_text(json.dumps(row))
        target.rename(backup)
        put(target, {"plugin.yaml": "name: demo\nversion: 9\n"})
        metadata.write_bytes(after)

    def logs(self, home):
        """The files of the log that have lines. The programs do not make an empty one at the same moment, and `RUN` has no
        log."""
        if any({"stop", "fail"} & step.keys() for step in self.case.get("steps", ())):
            return []
        return [name for name in ("logs/agent.log", "logs/errors.log")
                if (path := home / name).exists() and path.stat().st_size]

    def files(self):
        found = {}
        tops = ("plugins", "plugins-backup", "config.yaml", ".env", "demo-link", "outside")
        for home, top in ((home, top) for home in (self.home, *self.home.glob("profiles/*"))
                          for top in (*tops, *self.logs(home))):
            path = home / top
            if path.is_symlink() or path.is_file():
                found[str(path.relative_to(self.home))] = self.file(path)
            for folder, folders, files in os.walk(path):
                if ".git" in folders:
                    folders.remove(".git")
                    for name in ("config", "HEAD", "shallow"):
                        if (full := Path(folder) / ".git" / name).exists():
                            found[self.tidy(str(full.relative_to(self.home)))] = self.file(full)
                for name in sorted((*folders, *files)):
                    full = Path(folder) / name
                    found[self.tidy(str(full.relative_to(self.home)))] = self.file(full)
        for path in self.home.glob("installs/*/publication.json"):
            row = json.loads(path.read_text())
            row["facts_before"] = None  # what Hermes knows about its packages
            for name in ("metadata_before", "metadata_after", "previous"):
                if row.get(name) is not None:
                    row[name] = base64.b64decode(row[name]).decode()
            found["unfinished"] = f"{path.stat().st_mode & 0o7777:o}: {self.tidy(json.dumps(row))}"
        return dict(sorted(found.items()))

    def file(self, path):
        if path.is_symlink():
            return f"link to {self.tidy(os.readlink(path))}"
        mode = f"{path.stat().st_mode & 0o7777:o}"
        if path.is_dir():
            return f"folder {mode}"
        try:
            text = path.read_bytes().decode()
            if path.suffix == ".lock":  # the process that had the lock
                text = re.sub(r"^\d+$", "<process>", text)
            if path.suffix == ".log":
                text = re.sub(r"(?m)^\d{4}-\d\d-\d\d \d\d:\d\d:\d\d,\d{3} ", "<time> ", text)
                # At its first start, Hermes changes a home of an older version. ferrmes has no part that does this.
                text = re.sub(r"(?m)^<time> \w+ hermes_cli\.(boot_bootstrap|post_update): .*\n", "", text)
                if any("together" in step for step in self.case.get("steps", ())):
                    # Two programs write this file at once, and the faster one is another each time.
                    text = "".join(sorted(text.splitlines(keepends=True)))
            return f"{mode}: {self.tidy(text)}"
        except PermissionError:
            return mode


def run(side, case):
    # A socket path has to be short, so the folder is directly in the folder for temporary files.
    with tempfile.TemporaryDirectory(prefix="fi-") as folder:
        this = Run(side, case, Path(folder).resolve())
        put(this.root, case.get("root", {}))
        if "git" in case:
            put(this.root, {"bin/git": {"text": "#!/bin/sh\n" + case["git"] + 'exec /usr/bin/git "$@"\n', "mode": 0o755}})
        this.commits()
        put(this.home, {name: this.fill(value) if isinstance(value, str) else value
                        for name, value in case.get("home", {}).items()})
        steps = [this.step(step) for step in case.get("steps", [{}])]
        answer = {"steps": steps, "files": this.files()}
        for path in this.root.rglob("*"):  # a folder without permissions cannot be deleted
            if path.is_dir() and not path.is_symlink():
                path.chmod(0o700)
        return answer


def prepare(side):
    """Installs and enables one plugin with the network until the environment stays as it is, and keeps the home."""
    side.prepared.mkdir(parents=True)
    this = Run(side, {}, side.prepared)
    this.commits()
    facts, before = this.state / "facts.json", None
    while (now := digest(facts)) is None or now != before:
        before = now
        print(this.step({"args": ["{url}", "--enable", "--force"]})["stdout"])


def names(checkout):
    with tempfile.TemporaryDirectory() as home:
        env = {"PATH": os.environ["PATH"], "HOME": home, "HERMES_HOME": home, "PYTHONPATH": str(checkout.resolve())}
        print(subprocess.check_output([sys.executable, "-c", NAMES], env=env, cwd=home, text=True), end="")


def cases():
    spec = importlib.util.spec_from_file_location("install_cases", CASES)
    module = importlib.util.module_from_spec(spec)
    sys.dont_write_bytecode = True
    spec.loader.exec_module(module)
    return module.CASES


def _brand_replacements():
    path = Path(__file__).resolve().parent.parent / "brand_decisions.json"
    data = json.loads(path.read_text("utf-8"))
    assert data["decision"] == "ferrmes-mma.48"
    by_key = {pair[0]: pair for pair in data["replacements"]}
    # Only apply approved CLI wrapper and ferrmes install.py / catalog user-facing pairs;
    # log lines and copied plugin-library texts stay untouched.
    cli_keys = (
        "usage: hermes [-h]",
        "usage: hermes plugins",
        "hermes: error:",
        "hermes plugins install: error:",
        "custom (unreviewed) source — not from the Hermes catalog.",
        "It may not be a valid Hermes plugin.",
        "(Hermes sends the requests; the plugin is not handed the token)",
        "(Hermes stores and refreshes the token; the plugin never receives it)",
        "was removed from the Hermes plugin catalog and is blocked from installation:",
    )
    missing = [key for key in cli_keys if key not in by_key]
    assert not missing, f"brand_decisions.json is missing required plugin_install_oracle keys: {missing}"
    return [by_key[key] for key in cli_keys]


def _apply_brand_to_steps(saved):
    """Apply approved CLI wrapper brand replacements only to step stdout/stderr, never log files."""
    replacements = _brand_replacements()

    def apply_str(value):
        for hermes, ferrmes in replacements:
            if hermes in value:
                value = value.replace(hermes, ferrmes)
        return value

    def walk_steps(node):
        if isinstance(node, list):
            return [walk_steps(item) for item in node]
        if isinstance(node, dict):
            return {
                k: (apply_str(v) if k in ("stdout", "stderr", "terminal") and isinstance(v, str) else v)
                for k, v in node.items()
            }
        return node

    copied = dict(saved)
    if "steps" in copied:
        copied["steps"] = walk_steps(copied["steps"])
    return copied


def difference(case, saved, answer):
    """The lines of ferrmes that are not those of Hermes, after the changes that the case names and explains."""
    if "refused" in case:
        step, files = answer["steps"][-1], answer["files"]
        refused = step["code"] == 1 and case["refused"] in step["stdout"] and not files
        return "" if refused else f"{case['name']}: not refused: {step} {files}"
    saved_text = json.dumps(saved, ensure_ascii=False, indent=1)
    for hermes, ferrmes in case.get("differs", ()):
        hermes, ferrmes = (json.dumps(part, ensure_ascii=False)[1:-1] for part in (hermes, ferrmes))
        assert hermes in saved_text, f"{case['name']}: Hermes does not say {hermes!r}"
        saved_text = saved_text.replace(hermes, ferrmes)
    branded_saved = _apply_brand_to_steps(json.loads(saved_text))
    lines = [
        json.dumps(obj, ensure_ascii=False, indent=1).replace("\\n", "\n").splitlines()
        for obj in (branded_saved, answer)
    ]
    return "\n".join(difflib.unified_diff(*lines, f"{case['name']}: Hermes", "ferrmes", n=1, lineterm=""))


def main():
    if sys.argv[1] == "names":
        return names(Path(sys.argv[2]))
    os.umask(0o022)
    # A shell starts a program in the background with this signal ignored, and each child would ignore it too.
    signal.signal(signal.SIGINT, signal.default_int_handler)
    side = Side(*sys.argv[1:3])
    if sys.argv[1] == "prepare":
        return prepare(side)
    chosen = {case["name"]: case for case in cases() if not sys.argv[3:] or case["name"] in sys.argv[3:]}
    with ThreadPoolExecutor(min(16, len(os.sched_getaffinity(0)))) as pool:
        runs = {case["name"]: pool.submit(run, side, case) for case in chosen.values()}
    failed = {name: error for name, done in runs.items() if (error := done.exception())}
    for name, error in failed.items():
        print(f"{name}: {error!r}", file=sys.stderr)
    answers = {name: done.result() for name, done in runs.items() if name not in failed}
    if side.hermes:
        print(json.dumps(answers, ensure_ascii=False, indent=1))
        sys.exit(bool(failed))
    saved = json.loads(ANSWERS.read_text())
    if not sys.argv[3:] and saved.keys() != chosen.keys():
        sys.exit(f"Record Hermes again: {saved.keys() ^ chosen.keys()}")
    wrong = [text for name, answer in answers.items() if (text := difference(chosen[name], saved[name], answer))]
    refused = sum("refused" in chosen[name] for name in answers)
    print("\n".join(wrong) or f"{len(answers) - refused} cases as in Hermes, and {refused} refused for now")
    sys.exit(bool(failed or wrong))


if __name__ == "__main__":
    main()
