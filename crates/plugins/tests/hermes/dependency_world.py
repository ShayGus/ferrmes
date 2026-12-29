"""An invented computer for the dependency tests: wheels, plugins, a program folder and a server with the tools.

The same script runs in ferrmes and, once, in Hermes v1.0.8 to save its answer. Nothing here reaches the internet.
"""

import contextlib
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import threading
import types
from unittest.mock import patch
import zipfile

VERSIONS = {"uv": "0.13.5", "node": "26.15.1", "npm": "12.2.2"}


def wheel(folder, package, version="1.0", requires=()):
    """Write a wheel whose bytes only follow from the arguments, because uv.lock keeps its hash. Return its files."""
    name = package.replace("-", "_")
    info = f"{name}-{version}.dist-info"
    files = {f"{name}.py": f"VERSION = {version!r}\n",
             f"{info}/METADATA": f"Metadata-Version: 2.1\nName: {package}\nVersion: {version}\n"
             + "".join(f"Requires-Dist: {each}\n" for each in requires),
             f"{info}/WHEEL": "Wheel-Version: 1.0\nRoot-Is-Purelib: true\nTag: py3-none-any\n"}
    files[f"{info}/RECORD"] = "".join(f"{entry},,\n" for entry in [*files, f"{info}/RECORD"])
    with zipfile.ZipFile(folder / f"{name}-{version}-py3-none-any.whl", "w") as archive:
        for entry, value in files.items():
            archive.writestr(zipfile.ZipInfo(entry, date_time=(1980, 1, 1, 0, 0, 0)), value)
    return files


def tree(folder, files):
    for name, text in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return folder


def plugin(home, name, *requirements, **files):
    """A plugin of a home. `files` replaces a file: `pyproject` is pyproject.toml, `manifest` is plugin.yaml."""
    contents = {"__init__.py": "def register(ctx): pass\n",
                "plugin.yaml": files.pop("manifest", f"name: {name.rsplit('/', 1)[-1]}\n" + (
                    f"python_dependencies: {json.dumps(requirements)}\n" if requirements else ""))}
    if "pyproject" in files:
        contents["pyproject.toml"] = files.pop("pyproject")
    return tree(home / "plugins" / name, contents | files)


def project(name, dependencies=(), **tables):
    """The text of a pyproject.toml. A table is written as TOML after the project."""
    return (f'[project]\nname = "{name}"\nversion = "1.0"\nrequires-python = "{tables.pop("python", ">=3.11")}"\n'
            f'dependencies = {json.dumps(list(dependencies))}\n' + "".join(tables.values()))


class Server(ThreadingHTTPServer):
    """Files at /<name>, the same bytes at /mirror/<sha256>, and answers that a test puts in front of them."""

    daemon_threads = True

    def __init__(self):
        self.files, self.answers, self.requests, self.lock = {}, {}, [], threading.Lock()
        super().__init__(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.serve_forever, daemon=True).start()

    @property
    def url(self):
        return f"http://127.0.0.1:{self.server_port}"

    def put(self, name, data):
        self.files[f"/{name}"] = data
        self.files[f"/mirror/{hashlib.sha256(data).hexdigest()}"] = data
        return {"url": f"{self.url}/{name}", "sha256": hashlib.sha256(data).hexdigest()}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_HEAD(self):
        self.answer(body=False)

    def do_GET(self):
        self.answer(body=True)

    def answer(self, *, body):
        with self.server.lock:
            self.server.requests.append((self.command, self.path, self.headers.get("Range")))
            planned = self.server.answers.get(self.path) or []
            # A look at the first byte is no download that could stop halfway.
            planned = planned.pop(0) if planned and (planned[0] != "cut" or self.headers.get("Range") != "bytes=0-0") else None
        data = self.server.files.get(self.path)
        status, start, end = 200, 0, len(data or b"")
        if isinstance(planned, int) or data is None:
            status, data, end = planned if isinstance(planned, int) else 404, b"", 0
        elif wanted := re.fullmatch(r"bytes=(\d+)-(\d*)", self.headers.get("Range") or ""):
            status, start, end = 206, int(wanted[1]), int(wanted[2] or len(data) - 1) + 1
        self.send_response(status)
        if status == 206:
            self.send_header("Content-Range", f"bytes {start}-{end - 1}/{len(data)}")
        if status == 503:
            self.send_header("Retry-After", "0")
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("ETag", '"fixture"')
        self.send_header("Content-Length", str(end - start))
        self.end_headers()
        if body:
            if planned == "cut":
                self.wfile.write(data[start:start + (end - start) // 2])
                self.close_connection = True
                self.connection.close()
            else:
                self.wfile.write(data[start:end])


def archive(kind, files):
    """A tar with the given programs, one folder above them as in the real downloads."""
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode=f"w:{kind}") as tar:
        for name, text in files.items():
            info = tarfile.TarInfo(f"package/{name}")
            info.size, info.mode = len(text.encode()), 0o755
            tar.addfile(info, io.BytesIO(text.encode()))
    return out.getvalue()


# This uv notes each call. A line in `uv-breaks` breaks the first call that has its first word. By itself uv compiles the
# packages with one Python for each processor, and these wheels have one line each. Hermes does not hand UV_OFFLINE on.
UV = """#!/bin/sh
if [ "$1" = --version ]; then echo "uv {version}"; exit; fi
printf '%s\\n' "$*" >> "{state}/uv-calls"
if [ -s "{state}/uv-breaks" ]; then
  read -r word text < "{state}/uv-breaks"
  case " $* " in *" $word "*)
    sed -i 1d "{state}/uv-breaks"
    printf "$text\\n" >&2; exit 2;;
  esac
fi
UV_OFFLINE=1 UV_CONCURRENT_INSTALLS=1 exec "{uv}" "$@"
"""
# This Node runs a file of shell text, so its npm is one too.
NODE = """#!/bin/sh
if [ "$1" = --version ]; then echo "v{version}"; exit; fi
exec sh "$@"
"""
# Node brings this npm. It installs the pinned one from its archive: `install --global --prefix <folder> ... <archive>`.
BUNDLED_NPM = """prefix="$4"
for last; do :; done
mkdir -p "$prefix/lib/node_modules/npm" "$prefix/bin"
tar -xzf "$last" -C "$prefix/lib/node_modules/npm" --strip-components 1
cp "$prefix/lib/node_modules/npm/bin/npm" "$prefix/bin/npm"
"""
NPM = """#!/bin/sh
if [ "$1" = --version ]; then echo "{version}"; exit; fi
if [ -e refuse ]; then echo "npm error invented refusal" >&2; exit 7; fi
mkdir -p node_modules
printf '%s\\n' "$*" > node_modules/npm-call
case "$(command -v node)" in */tools/*) echo paired;; *) echo other;; esac > node_modules/npm-node
"""


class World:
    """One home with a second profile, one program folder, and the tools behind the server."""

    def __init__(self, directory, reference=None):
        self.directory, self.reference = Path(directory), reference
        self.home = Path(os.environ["HERMES_HOME"])
        self.profile = self.home / "profiles" / "work"
        self.root = self.directory / "program"
        self.wheels = self.directory / "wheels"
        self.staging = self.directory / "staging"
        self.server = Server()
        # uv leaves a lock file for each project and each Python in the folder for temporary files.
        os.environ["TMPDIR"] = str(self.directory)
        # With one of these, Hermes shows each line of uv and npm (pm/progress.py). GitHub sets the first two.
        for name in ("CI", "GITHUB_ACTIONS", "HERMES_VERBOSE"):
            os.environ.pop(name, None)
        for folder in (self.profile, self.wheels, self.staging):
            folder.mkdir(parents=True)
        self.packages()
        self.program()
        self.tools()
        os.environ["UV_FIND_LINKS"] = str(self.wheels)
        self.config(self.home, "# keep this comment\nmodel: fixture\nplugins:\n  enabled: []\n")
        self.config(self.profile, "plugins:\n  enabled: []\n")
        self.connect()

    def packages(self):
        for name, version, requires in [
            ("fixture-core", "1.0", ["fixture-base>=1"]), ("fixture-core", "2.0", []),
            ("fixture-all", "1.0", []), ("fixture-all", "2.0", []), ("fixture-base", "1.0", []),
            ("fixture-dep", "1.0", []), ("fixture-dep", "2.0", []), ("fixture-extra", "1.0", []),
        ]:
            wheel(self.wheels, name, version, requires)

    def program(self):
        base = self.root / ".venv"
        binary = base / "bin" / "python"
        binary.parent.mkdir(parents=True)
        binary.symlink_to(Path(sys.executable))
        (base / "pyvenv.cfg").write_text(f"version = {sys.version.split()[0]}\n", encoding="utf-8")
        self.purelib = base / "lib/python{}.{}/site-packages".format(*sys.version_info)
        for name in ("fixture-core", "fixture-base", "fixture-all"):
            with zipfile.ZipFile(self.wheels / f"{name.replace('-', '_')}-1.0-py3-none-any.whl") as contents:
                contents.extractall(self.purelib)
        (self.root / "pyproject.toml").write_text(
            '[project]\nname = "hermes-agent"\nversion = "1.0.8"\nrequires-python = ">=3.14,<3.15"\n'
            'dependencies = ["fixture-core==1.0"]\n[project.optional-dependencies]\nall = ["fixture-all==1.0"]\n'
            '[tool.uv]\npackage = false\n', encoding="utf-8")
        subprocess.run([shutil.which("uv"), "lock", "--quiet", "--no-config", "--offline", "--no-index", "--find-links",
                        self.wheels, "--cache-dir", self.directory / "uv-cache", "--python", sys.executable],
                       cwd=self.root, check=True)

    def tools(self):
        target = {("linux", "x86_64"): "linux-x64", ("linux", "aarch64"): "linux-arm64",
                  ("darwin", "arm64"): "darwin-arm64"}[sys.platform, os.uname().machine]
        uv = archive("gz", {"uv": UV.format(version=VERSIONS["uv"], state=self.directory, uv=shutil.which("uv"))})
        node = archive("xz", {"bin/node": NODE.format(version=VERSIONS["node"]),
                              "lib/node_modules/npm/bin/npm-cli.js": BUNDLED_NPM})
        npm = archive("gz", {"bin/npm": NPM.format(version=VERSIONS["npm"])})
        self.uv_archive = uv
        self.pins = {"schema": 1, "packages": {
            "uv": {"version": VERSIONS["uv"], "artifacts": {target: self.server.put("uv.tar.gz", uv)}},
            "node": {"version": VERSIONS["node"], "artifacts": {target: self.server.put("node.tar.xz", node)}},
            "npm": {"version": VERSIONS["npm"], "artifacts": {"any": self.server.put("npm.tgz", npm)}}}}
        self.lock = self.directory / "lock.json"
        self.pin()

    def pin(self):
        self.lock.write_text(json.dumps(self.pins), encoding="utf-8")

    def config(self, home, text):
        (home / "config.yaml").write_text(text, encoding="utf-8")

    def connect(self):
        """Say where the program and the pins are. In Hermes, also take the place of the worker."""
        from pm import artifact_mirror, paths

        def replace(owner, name, value):
            patch.object(owner, name, value).start()

        replace(paths, "lockfile_path", lambda: self.lock)
        replace(artifact_mirror, "PUBLIC_PREFIX", f"{self.server.url}/mirror/")
        if self.reference is None:
            import ferrmes_plugin_dependencies as admission

            admission._ROOT.set(self.root)
            return
        from pm import _uv, client, install, packages
        from pm.lock import Facts
        from pm.environments import runtime_facts_path

        replace(paths, "repo_root", lambda: self.root)
        replace(paths, "install_root", lambda: self.root)
        replace(client, "_request", in_this_python)
        replace(packages.Uv, "deps", ())

        def toolchain(*, realize=True, explicit=False):
            from pm.registry import get_package
            from pm.store import current_target

            if realize:
                install.ensure("uv", explicit=explicit)
            location = install._installed_location(get_package("uv"), install._lockfile(), current_target())
            if location is None and not realize:
                return None
            facts, store = location
            return get_package("uv").binary(store.entry(facts.get("uv")["entry"]), current_target()), Path(sys.executable)

        replace(_uv, "_toolchain", toolchain)
        # An installation of Hermes without a named extra records `all`. The program folder is such an installation.
        record = Facts.get

        def with_all(facts, name):
            row = record(facts, name)
            return {"extras": ["all"]} if row is None and name == "venv" and facts.path == runtime_facts_path(self.root) else row

        replace(Facts, "get", with_all)

    # What the command does.

    def enable(self, name, *, home=None, disabled=()):
        """Turn a plugin on, as `hermes plugins install` does after the tree is in its place."""
        home = home or self.home
        if self.reference is None:
            from ferrmes_plugin_dependencies import enable

            return enable(self.root, home, name)
        from hermes_cli.plugins_admission import admit_plugin_set_change
        from pm.plugins_state import read_home_selection

        plugins = (read_home_selection(home) or {}).get("plugins") or {}
        off = set(plugins.get("disabled") or ()) - {name, name.rsplit("/", 1)[-1], *disabled}
        return admit_plugin_set_change({*(plugins.get("enabled") or ()), name}, off, active_plugins_dir=home / "plugins",
                                       plugin=name, settled=(name,))

    def publish(self, staged, target, *, old=None, new=None, digest="current"):
        from pm.store import tree_digest

        old, new = old or {}, {target.name: {"revision": "new"}} if new is None else new
        digest = (tree_digest(target) if target.exists() else None) if digest == "current" else digest
        if self.reference is None:
            from ferrmes_plugin_dependencies import publish_replacement

            return publish_replacement(self.root, staged, target, old, new, digest)
        from pm.client import sync_venv
        from pm.plugin_inputs import StagedUpdate

        return sync_venv(explicit=True, plugins=StagedUpdate({
            "staged": str(staged), "target": str(target), "old_metadata": old, "new_metadata": new,
            "target_digest": digest}))

    def git(self, repo, *args):
        subprocess.run(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                        "-c", "commit.gpgSign=false", *args], cwd=repo, check=True)

    def install(self, source, **options):
        """`hermes plugins install` without a terminal: its exit code and its output."""
        options = {"force": False, "enable": None, "ref": None, "allow_removed": False, "no_deps": False,
                   "yes_deps": False} | options
        if self.reference is None:
            command = own_command()
        else:
            from hermes_cli.plugins_cmd_install import cmd_install as command
        output, code = io.StringIO(), 0
        with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output), open(os.devnull) as nobody, \
                patch.object(sys, "stdin", nobody), patch.dict(os.environ, COLUMNS="1000", NO_COLOR="1", TERM="unknown"):
            try:
                command(source, **options)
            except SystemExit as end:
                code = end.code
        text = re.sub(r"last \d+ lines of output:\n( {6}.*\n)*", "...\n", self.clean(output.getvalue()))  # the words of uv
        return code, re.sub(r"─{3,}", "───", re.sub(r" {2,}│", " │", text)).splitlines()

    # What is there afterwards.

    def state(self):
        from pm.environments import install_state_dir

        return install_state_dir(self.root)

    def selected(self):
        from pm.environments import selected_venv

        return selected_venv(self.root)

    def installed(self):
        """The packages of the selected environment, or None for the program folder."""
        from pm.environments import base_venv, site_packages

        selected = self.selected()
        if selected is None or selected.resolve() == base_venv(self.root).resolve():
            return None
        return sorted(path.name.removesuffix(".dist-info") for path in site_packages(selected).glob("*.dist-info"))

    def snapshot(self):
        """Every byte that a refused change must leave as it was."""
        homes = [path for path in self.home.rglob("*") if path.is_file() and not path.name.endswith(".lock")
                 and ("plugins" in path.parts or path.name == "config.yaml" and "backups" not in path.parts)]
        facts = self.state() / "facts.json"
        return {str(path): path.read_bytes() for path in [*homes, facts] if path.is_file()}

    def attempt(self, call, *args, **kwargs):
        """The error of a call as the command gets it, or None."""
        try:
            call(*args, **kwargs)
        except Exception as problem:
            return [type(problem).__name__, self.clean(str(problem))]
        return None

    def refused(self, call, *args, **kwargs):
        """An error that must leave every file, the journal and the selection as they were."""
        before = self.snapshot()
        answer = self.attempt(call, *args, **kwargs)
        assert answer is not None, "the change was accepted"
        after = self.snapshot()
        assert after == before, f"the refused change left something: {[k for k in {**after, **before} if after.get(k) != before.get(k)]}"
        assert not (self.state() / "publication.json").exists()
        return answer

    def uv_calls(self):
        calls = self.directory / "uv-calls"
        text = calls.read_text(encoding="utf-8") if calls.is_file() else ""
        calls.unlink(missing_ok=True)
        return text.splitlines()

    def clean(self, text):
        """Leave out what differs from run to run, and what uv words in its own way."""
        text = re.sub(r"(uv \w[\w ]*? exited \d+: ).*?( — [^—\n]*)?\Z", r"\1...\2", text.split(" Resolver:")[0], flags=re.DOTALL)
        for value, name in [(self.server.url, "SERVER"), (str(self.home), "HOME"), (str(self.root), "PROGRAM"),
                            (str(self.directory), "DIR")]:
            text = text.replace(value, name)
        return re.sub(r"[0-9a-f]{12,}", "HASH", re.sub(r"\.staging-\w+", ".staging", text))


def own_command():
    """The `cmd_install` of ferrmes. `Install::run` in crates/plugins/src/install.rs imports these two modules so too."""
    folder = Path(__file__).resolve().parents[2] / "src"
    for name in ("catalog", "install"):
        module = types.ModuleType(f"ferrmes_plugin_{name}")
        sys.modules[module.__name__] = module
        exec(compile((folder / f"{name}.py").read_text(encoding="utf-8"), f"{name}.py", "exec"), module.__dict__)
    module.redact = str
    return module.install


def in_this_python(operation, arguments, *, callbacks=None, pause_event=None, **_):
    """Hermes starts a second Python for this, with packages of its own. Only the name and the text of an error return."""
    from pm import client, plugin_inputs
    from pm.package import InstallError
    from pm.worker_operations import OPERATIONS

    arguments = {**arguments, **(callbacks or {})}
    if operation == "sync_venv":
        arguments["plugins"] = plugin_inputs.decode(arguments["plugins"])
    if operation == "ensure":
        arguments["pause_event"] = pause_event
    try:
        OPERATIONS[operation].resolve(operation)(**arguments)
    except Exception as problem:
        error = {"type": type(problem).__name__, "message": str(problem)}
        if isinstance(problem, InstallError):
            error |= {"package": problem.package, "cause": problem.cause, "remedy": problem.remedy}
        client._raise_worker_error(error)


def start(reference):
    """Import the library of ferrmes, or Hermes itself."""
    # The answers have the permissions of new files, and the umask of the person at the computer decides those.
    os.umask(0o022)
    if reference is None:
        import ferrmes_library  # noqa: F401
    else:
        # A Python that the script starts reads Hermes too.
        os.environ["PYTHONPATH"] = str(Path(reference).resolve())
        sys.path.insert(0, os.environ["PYTHONPATH"])
