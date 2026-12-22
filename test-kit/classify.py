"""Sort every original Hermes test by how it can judge a Rust port. Static: reads the source, runs nothing.

usage: classify.py <hermes checkout> <out.json>
"""
import ast, collections, json, multiprocessing, re, sys
from pathlib import Path

ROOT = Path(sys.argv[1]).resolve()
HERMES = {p.stem if p.is_file() else p.name for p in ROOT.iterdir()
          if (p.suffix == ".py") or (p.is_dir() and any(p.glob("*.py")))} - {"tests", "setup", "scripts", "evals", "docker"}
HERMES |= {"scripts"}
MOCKS = {"MagicMock", "AsyncMock", "Mock", "PropertyMock", "create_autospec", "SimpleNamespace"}
PATCHERS = {"patch", "mocker"}
GATEWAY_CMD = re.compile(r"gateway\.run|hermes_cli\.main|\bhermes\b|run_hermes|python_exe")
CHILD_CODE = re.compile(r"^\s*(?:from|import) (?:" + "|".join(sorted(HERMES)) + r")\b", re.M)
SRC = re.compile(r"getsource|ast\.parse|\.py[\"']\)?\.read_text|read_text\(\).*\.py")


def top(mod):
    return (mod or "").split(".")[0]


class Unit:
    """What one function (test, fixture or helper) does itself."""
    def __init__(self, node, src, imports):
        self.flags, self.uses, self.children = set(), set(), set()
        args = getattr(node, "args", None)
        if args:
            self.uses |= {a.arg for a in args.args + args.kwonlyargs}
        for d in getattr(node, "decorator_list", []):
            t = ast.unparse(d)
            for m in re.findall(r"usefixtures\((.*?)\)", t):
                self.uses |= set(re.findall(r"[\"'](\w+)[\"']", m))
            if "patch" in t:
                self.flags.add("patch")
        local = dict(imports)
        for n in ast.walk(node):
            if isinstance(n, ast.Import):
                for a in n.names:
                    local[a.asname or top(a.name)] = (a.name, None)
            elif isinstance(n, ast.ImportFrom) and not n.level:
                for a in n.names:
                    local[a.asname or a.name] = (n.module, a.name)
        for n in ast.walk(node):
            if isinstance(n, ast.Name):
                self.uses.add(n.id)
                mod, name = local.get(n.id, (None, None))
                if top(mod) in HERMES:
                    self.flags.add("inproc")
                    if name and name.startswith("_") and not name.startswith("__"):
                        self.flags.add("private")
                if n.id in MOCKS and top(mod) in {"unittest", "types", "mock"}:
                    self.flags.add("mock")
            elif isinstance(n, ast.Attribute):
                self.uses.add(n.attr)
                if n.attr.startswith("_") and not n.attr.startswith("__"):
                    self.flags.add("private")
                if n.attr in MOCKS:
                    self.flags.add("mock")
            elif isinstance(n, ast.Call):
                f = ast.unparse(n.func)
                a0 = ast.unparse(n.args[0]) if n.args else ""
                if f.endswith((".setattr", ".delattr")) and not f.startswith("object"):
                    s = a0.strip("'\"")
                    mod = local.get(top(s), (None, None))[0] or (s if a0[:1] in "'\"" else None)
                    if top(mod) not in {"os", "sys", "time", "shutil", "socket", "subprocess", "platform", "signal", "pathlib"}:
                        self.flags.add("patch")
                    else:
                        self.flags.add("patch_std")
                elif f.endswith(".setitem") and "sys.modules" in a0:
                    self.flags.add("patch")
                elif re.match(r"(mock\.|mocker\.|unittest\.mock\.)?patch(\.object|\.dict|\.multiple)?$", f):
                    if not (f.endswith(".dict") and "environ" in a0):
                        self.flags.add("patch")
                elif f.endswith("__new__"):
                    self.flags.add("patch")
                if re.search(r"(Popen|subprocess\.run|create_subprocess|check_output|check_call|run_hermes|pty\.)", f):
                    self.flags.add("process")
        for n in ast.walk(node):
            if isinstance(n, ast.Constant) and isinstance(n.value, str):
                v = n.value
                if CHILD_CODE.search(v):
                    self.flags.add("child_code")
                if v in {"hermes_cli.main", "gateway.run", "hermes"} or v.endswith("/hermes"):
                    self.flags.add("launch")
                if re.fullmatch(r"tests\.[\w.]+", v):
                    self.children.add(v)
                elif re.fullmatch(r"[\w/]+\.py", v):
                    self.children.add(v)
        text = ast.get_source_segment(src, node) or ""
        if SRC.search(text):
            self.flags.add("source")


def imports_of(tree):
    out = {}
    for n in ast.walk(tree):
        if isinstance(n, ast.Import):
            for a in n.names:
                out[a.asname or top(a.name)] = (a.name, None)
        elif isinstance(n, ast.ImportFrom) and not n.level:
            for a in n.names:
                out[a.asname or a.name] = (n.module, a.name)
    return out


class File:
    cache = {}

    def __init__(self, path):
        self.path = path
        self.src = path.read_text(encoding="utf8", errors="replace")
        self.tree = ast.parse(self.src)
        self.imports = imports_of(self.tree)
        self.units, self.tests, self.autouse = {}, [], set()
        for n in self.tree.body:
            self._add(n, None)

    def _add(self, n, cls):
        if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef)):
            self.units[n.name] = Unit(n, self.src, self.imports)
            if any("autouse=True" in ast.unparse(d) for d in n.decorator_list):
                self.autouse.add(n.name)
            if n.name.startswith("test"):
                self.tests.append((cls, n.name, n))
        elif isinstance(n, ast.ClassDef):
            if n.name.startswith("Test"):
                for m in n.body:
                    self._add(m, n.name)
            else:
                self.units[n.name] = Unit(n, self.src, self.imports)
        elif isinstance(n, (ast.If, ast.Try)):
            for m in ast.iter_child_nodes(n):
                self._add(m, cls)

    @classmethod
    def get(cls, path):
        if path not in cls.cache:
            try:
                cls.cache[path] = cls(path)
            except (SyntaxError, FileNotFoundError):
                cls.cache[path] = None
        return cls.cache[path]


def conftests(path):
    d = path.parent
    while ROOT / "tests" in d.parents:  # the root conftest isolates every test; it is not a sign of coupling
        f = d / "conftest.py"
        if f.exists():
            yield File.get(f)
        d = d.parent


def helper_file(mod):
    p = ROOT / (mod.replace(".", "/") + ".py")
    return p if p.exists() else ROOT / mod.replace(".", "/") / "__init__.py"


def closure(file, name):
    flags, seen, todo = set(), set(), [(file, name)] + [(file, a) for a in file.autouse]
    confs = [c for c in conftests(file.path) if c]
    # Autouse fixtures of a conftest set up the environment for a whole folder; they do not couple one test to Python code.
    reached = set()
    while todo:
        f, n = todo.pop()
        if f is None or (f.path, n) in seen:
            continue
        seen.add((f.path, n))
        u = f.units.get(n)
        if u is None:
            mod, orig = f.imports.get(n, (None, None))
            if top(mod) == "tests":
                reached.add(mod)
                todo.append((File.get(helper_file(mod)), orig or n))
            continue
        flags |= u.flags
        for child in u.children:  # a test helper that runs as a child process and imports Hermes itself
            q = helper_file(child) if not child.endswith(".py") else f.path.parent / child
            h = File.get(q) if q.exists() else None
            if h and any(top(m) in HERMES for m, _ in h.imports.values()):
                flags.add("child_code")
        for x in u.uses:
            if x in f.units:
                todo.append((f, x))
            elif x in f.imports and top(f.imports[x][0]) == "tests":
                mod, orig = f.imports[x]
                reached.add(mod)
                if orig:
                    h = File.get(helper_file(mod))
                    if h and orig in h.units:
                        todo.append((h, orig))
            else:
                for c in confs:
                    if x in c.units and x in u.uses:
                        todo.append((c, x))
    return flags, seen, reached


AREAS = [("gateway", ("tests/gateway/", "tests/tui_gateway/", "tests/persistence_sqlite/", "tests/contracts/", "tests/conformance/")),
         ("whole program", ("tests/e2e/",)),
         ("agent and tools", ("tests/agent/", "tests/tools/", "tests/approval/", "tests/terminal_backends/", "tests/skills/", "tests/browser/",
                              "tests/providers/", "tests/secret_sources/", "tests/session_rules/", "tests/verify/", "tests/computer_use/", "tests/security/")),
         ("plugins, jobs, voice, editor", ("tests/plugins/", "tests/cron/", "tests/speech/", "tests/acp_adapter/", "tests/bots/", "tests/monitoring/")),
         ("command line", ("tests/hermes_cli/", "tests/hermes_agent/")),
         ("not in the port", ("tests/pm/", "tests/scripts/", "tests/ci/", "tests/docs_site/", "tests/desktop/", "tests/docker/", "tests/dashboard/",
                              "tests/installation/", "tests/integration/", "tests/evals/", "tests/perf_guards/", "tests/install/"))]


def classify(p):
    rows = []
    f = File.get(p)
    if f is None:
        return rows
    rel = str(p.relative_to(ROOT))
    area = next((a for a, ds in AREAS if rel.startswith(ds)), "shared helpers")
    for cls, name, _ in f.tests:
        flags, seen, reached = closure(f, name)
        own = f.units[name].flags
        backend = "tests/contracts/" in rel and (
            any(n in {"backend", "backend_factory", "backend_name"} for _, n in seen)
            or f.units[name].uses & {"backend", "backend_factory", "backend_name"})
        if backend:
            kind = "storage switch"
        elif flags & {"patch", "mock", "source"}:
            kind = "rewrite"
        elif flags & {"process", "launch"} and "inproc" not in own:
            kind = "rewrite" if "child_code" in flags else "process switch"
        elif "private" in own and "inproc" in flags:
            kind = "rewrite"
        elif "inproc" in flags:
            kind = "bridge"
        else:
            kind = "no hermes code found"
        rows.append({"id": f"{rel}::{cls + '::' if cls else ''}{name}", "area": area, "kind": kind, "flags": sorted(flags)})
    return rows


def main():
    files = [p for p in sorted((ROOT / "tests").rglob("*.py")) if p.name.startswith("test_") or p.name.endswith("_test.py")]
    with multiprocessing.Pool() as pool:
        rows = [r for rs in pool.imap(classify, files, chunksize=40) for r in rs]
    json.dump(rows, open(sys.argv[2], "w"))
    t = collections.Counter((r["area"], r["kind"]) for r in rows)
    kinds = ["storage switch", "process switch", "bridge", "rewrite", "no hermes code found"]
    print(f"{'area':32}" + "".join(f"{k:>22}" for k in kinds) + f"{'total':>9}")
    for a in [x for x, _ in AREAS] + ["shared helpers"]:
        v = [t[a, k] for k in kinds]
        print(f"{a:32}" + "".join(f"{x:>22}" for x in v) + f"{sum(v):>9}")
    v = [sum(t[a, k] for a in {r['area'] for r in rows}) for k in kinds]
    print(f"{'all':32}" + "".join(f"{x:>22}" for x in v) + f"{sum(v):>9}")


main()
