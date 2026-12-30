#!/usr/bin/env python3
"""Recorded sessions: the real `hermes` command works with a scripted LLM, and everything that a user or an LLM can see is kept.

usage: sessions.py record|check HERMES_COMMAND [-k NAME] [-j N] [--golden FOLDER] [--out FOLDER]

record   runs each session two times, and writes the golden file only if both runs are the same
check    runs each session one time, and compares it with the golden file. Exit code 1 if something is different.

NAME is a part of a name, or several with commas between them. A `config.yaml` in the golden FOLDER goes into the
config.yaml of each session. In such a folder, `check` runs only the sessions that it has.
"""
import argparse
import concurrent.futures as cf
import difflib
import json
import os
import re
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fake_llm import FakeLLM, error, text, tools  # noqa: E402

SKILL = "---\nname: count-lines\ndescription: Use when the user wants a line count.\n---\n# Count lines\nRun `wc -l FILE`. Give only the number.\n"
PLUGIN = '''import json
def register(ctx):
    ctx.register_tool(name="demo_add", toolset="demo", description="Add two numbers.",
        schema={"name": "demo_add", "description": "Add two numbers.", "parameters": {"type": "object",
                "properties": {"a": {"type": "number"}, "b": {"type": "number"}}, "required": ["a", "b"]}},
        handler=lambda args, **kw: json.dumps({"sum": args["a"] + args["b"]}))
'''
MCP = '''import json, sys
TOOL = {"name": "shout", "description": "Make text upper case.", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
for line in sys.stdin:
    m = json.loads(line)
    if "id" not in m:
        continue
    k = m.get("method")
    if k == "initialize":
        r = {"protocolVersion": m["params"]["protocolVersion"], "capabilities": {"tools": {}}, "serverInfo": {"name": "demo", "version": "1"}}
    elif k == "tools/list":
        r = {"tools": [TOOL]}
    elif k == "tools/call":
        r = {"content": [{"type": "text", "text": m["params"]["arguments"]["text"].upper()}]}
    elif k == "ping":
        r = {}
    else:
        print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "error": {"code": -32601, "message": "no such method"}}), flush=True)
        continue
    print(json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": r}), flush=True)
'''
Q = ["chat", "-Q", "-q"]

# name: files = in the work folder, home = in the Hermes home, config = more config.yaml, replies = the LLM script,
# run = the commands. "@last" is the id of the newest session.
SESSIONS = {
    "chat_one_question": dict(replies=[text("Hello there, friend.")], run=[["-z", "Say hello"]]),
    "chat_events": dict(replies=[text("Hello there, friend.")], run=[[*Q, "Say hello", "--format", "stream-json"]]),
    "chat_second_turn": dict(replies=[text("Your number is 42."), text("You told me 42.")],
                             run=[[*Q, "My number is 42."], [*Q, "What is my number?", "--resume", "latest"], ["sessions", "list"]]),
    "files_write_read_patch": dict(files={"old.txt": "one\ntwo\nthree\n"}, replies=[
        tools(("write_file", {"path": "new.txt", "content": "alpha\nbeta\n"})), tools(("read_file", {"path": "old.txt"})),
        tools(("patch", {"path": "old.txt", "old_string": "two", "new_string": "TWO"})), tools(("read_file", {"path": "old.txt", "offset": 2, "limit": 1})),
        text("Both files are ready.")], run=[[*Q, "Write new.txt and change old.txt"]]),
    "files_search": dict(files={"sub/b.py": "import os\nneedle = 1\nx = 'needle'\n", "a.txt": "nothing\n", "c.md": "nothing\n"}, replies=[
        tools(("search_files", {"pattern": "needle"})), tools(("search_files", {"pattern": "*.py", "target": "files"})), text("In sub/b.py.")],
        run=[[*Q, "Where is needle?"]]),
    "files_errors": dict(files={"a.txt": "same\nsame\n"}, replies=[
        tools(("read_file", {"path": "missing.txt"})), tools(("patch", {"path": "a.txt", "old_string": "same", "new_string": "x"})),
        tools(("patch", {"path": "a.txt", "old_string": "not there", "new_string": "x"})), text("I could not do it.")], run=[[*Q, "Break things"]]),
    "terminal": dict(replies=[
        tools(("terminal", {"command": "echo out; echo err >&2"})), tools(("terminal", {"command": "exit 3"})),
        tools(("terminal", {"command": "mkdir -p d && cd d && export HKIT_X=5"})), tools(("terminal", {"command": "basename $PWD; echo x=$HKIT_X"})),
        tools(("terminal", {"command": "sleep 5", "timeout": 1})), text("Done.")], run=[[*Q, "Run some commands"]]),
    "tools_two_at_once": dict(files={"a.txt": "AAA\n", "b.txt": "BBB\n"}, replies=[
        tools(("read_file", {"path": "a.txt"}), ("read_file", {"path": "b.txt"}), say="I read both."), text("AAA and BBB.")], run=[[*Q, "Read a.txt and b.txt"]]),
    "tools_wrong_calls": dict(replies=[
        tools(("no_such_tool", {"x": 1})), tools(("read_file", '{"path": "a.txt"')), tools(("read_file", {})), text("I give up.")], run=[[*Q, "Call wrong tools"]]),
    "llm_server_error_then_ok": dict(replies=[error(500, "broken"), text("It works again.")], run=[[*Q, "Try it"]]),
    "llm_too_many_requests_then_ok": dict(replies=[error(429, "slow down", **{"Retry-After": "1"}), text("It works again.")], run=[[*Q, "Try it"]]),
    "llm_wrong_key": dict(replies=[error(401, "bad key")] * 6, run=[[*Q, "Try it"]]),
    "skill_use": dict(home={"skills/count-lines/SKILL.md": SKILL}, files={"a.txt": "1\n2\n3\n"}, replies=[
        tools(("skills_list", {})), tools(("skill_view", {"name": "count-lines"})), tools(("terminal", {"command": "wc -l < a.txt"})), text("3")],
        run=[[*Q, "Count the lines of a.txt"], ["skills", "list"]]),
    "skill_make": dict(replies=[tools(("skill_manage", {"operations": [{"name": "count-lines", "action": "create", "content": SKILL}]})), text("Saved.")],
                       run=[[*Q, "Save this as a skill"]]),
    "memory": dict(replies=[
        tools(("memory", {"target": "user", "operations": [{"action": "add", "content": "The user likes tea."}]})), text("Saved."), text("You like tea.")],
        run=[[*Q, "I like tea. Keep that."], [*Q, "What do I like?"]]),
    "code": dict(replies=[tools(("execute_code", {"code": "print(sum(range(10)))"})), text("45")], run=[[*Q, "Add 0 to 9", "--yolo"]]),
    "code_not_allowed": dict(replies=[tools(("execute_code", {"code": "print(1)"})), text("I may not.")], run=[[*Q, "Run code"]]),
    "plugin_tool": dict(home={"plugins/demo/plugin.yaml": "name: demo\nversion: 0.0.1\ndescription: demo plugin\n", "plugins/demo/__init__.py": PLUGIN},
                        config="plugins:\n  enabled: [demo]\n", replies=[tools(("demo_add", {"a": 2, "b": 3})), text("5")], run=[[*Q, "Add 2 and 3"], ["plugins", "list"]]),
    "mcp_tool": dict(home={"mcp_demo.py": MCP}, config="mcp_servers:\n  demo:\n    command: {python}\n    args: ['{home}/mcp_demo.py']\n",
                     replies=[tools(("mcp__demo__shout", {"text": "hello"})), text("HELLO")], run=[[*Q, "Shout hello"]]),
}

TIME = r"\d{4}-\d\d-\d\d[T ]\d\d:\d\d(:\d\d)?(\.\d+)?(Z|[+-]\d\d:?\d\d)?"


class Normal:
    """Replaces what changes on each run: folders, ids, times, durations. The same id always gets the same name."""

    def __init__(self, pairs):
        self.pairs, self.ids = pairs, {}

    def _id(self, m):
        return self.ids.setdefault(m[0], f"<id-{len(self.ids) + 1}>")

    def text(self, s):
        for a, b in self.pairs:
            s = s.replace(a, b)
        s = re.sub(r"Host: Linux \([^)]*\)", "Host: Linux (<kernel>)", s)
        s = re.sub(TIME, "<time>", s)
        s = re.sub(r"\b(local-)?[0-9a-f]{64}\b|\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b|\b\d{8}_\d{6}_[0-9a-f]{4,12}\b|\b[0-9a-f]{32}\b|\b[0-9a-f]{40}\b", self._id, s)
        s = re.sub(r"\b(Mon|Tues|Wednes|Thurs|Fri|Satur|Sun)day, \w+ \d+, \d{4}( \d+:\d\d [AP]M)?", "<date>", s)
        s = re.sub(r"\b1[789]\d{8}(\d{3}|\.\d+)?\b", "<seconds>", s)
        s = re.sub(r"\b\d+(\.\d+)?( ?ms|s)\b", "<duration>", s)
        s = re.sub(r"(\"(?:duration|elapsed|took)[a-z_]*\": ?)[\d.]+", r"\1<duration>", s)
        return re.sub(r"127\.0\.0\.1:\d+", "127.0.0.1:<port>", s)

    def value(self, v, key=""):
        if isinstance(v, str):
            return self.text(v)
        if isinstance(v, bool) or v is None:
            return v
        if isinstance(v, (int, float)):
            if re.search(r"duration|elapsed|latency|_ms$|seconds", key):
                return "<duration>"
            return "<seconds>" if 1.7e9 < v < 2.0e9 or 1.7e12 < v < 2.0e12 else v
        if isinstance(v, bytes):
            return f"<{len(v)} bytes>"
        if isinstance(v, list):
            return [self.value(x, key) for x in v]
        return {self.text(k): self.value(x, k) for k, x in v.items()}


def processes(folder):
    out = []
    for d in Path("/proc").iterdir():
        if d.name.isdigit() and int(d.name) != os.getpid():
            try:
                if folder.encode() in (d / "environ").read_bytes():
                    out.append(int(d.name))
            except OSError:
                pass
    return out


def stop(folder):
    for sig, wait in ((signal.SIGTERM, 20), (signal.SIGKILL, 5)):
        for p in processes(folder):
            try:
                os.kill(p, sig)
            except OSError:
                pass
        end = time.time() + wait
        while processes(folder) and time.time() < end:
            time.sleep(0.1)


def rows(db, sql, n):
    try:
        c = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        c.row_factory = sqlite3.Row
        out = []
        for r in c.execute(sql):
            d = {k: r[k] for k in r.keys() if r[k] is not None}
            for k, v in d.items():
                if isinstance(v, str) and v[:1] in "[{":
                    try:
                        d[k] = json.loads(v)
                    except ValueError:
                        pass
            out.append(n.value(d))
        return out
    except sqlite3.Error as e:
        return [f"{type(e).__name__}: {e}"]


def play(name, hermes, config=""):
    s = SESSIONS[name]
    top = tempfile.mkdtemp(prefix="hks.")
    home, work = Path(top, "home"), Path(top, "work")
    home.mkdir(mode=0o700), work.mkdir()
    llm = FakeLLM(s["replies"])
    python = os.path.realpath(sys.executable)
    try:
        conf = f"model:\n  provider: custom\n  base_url: {llm.url}\n  default: fake\n  api_key: x\n  context_length: 200000\n" + s.get("config", "") + config
        (home / "config.yaml").write_text(conf.replace("{python}", python).replace("{home}", str(home)))
        for base, files in ((home, s.get("home", {})), (work, s.get("files", {}))):
            for f, body in files.items():
                (base / f).parent.mkdir(parents=True, exist_ok=True)
                (base / f).write_text(body)
        env = {"PATH": os.environ["PATH"], "HOME": top, "HERMES_HOME": str(home), "TZ": "UTC", "LANG": "C.UTF-8", "TERM": "dumb", "COLUMNS": "160"}
        n = Normal([(str(home), "<home>"), (str(work), "<work>"), (top, "<top>"), (python, "<python>")])
        out = {"session": name, "commands": []}
        for args in s["run"]:
            p = subprocess.run([hermes, *args], cwd=work, env=env, capture_output=True, text=True, timeout=170, stdin=subprocess.DEVNULL)
            out["commands"].append({"args": args, "exit": p.returncode, "stdout": n.text(p.stdout).splitlines(), "stderr": n.text(p.stderr).splitlines()})
        stop(top)
        first, out["llm_requests"] = None, []
        for i, r in enumerate(llm.requests):  # keep the long parts (system prompt, tools) only once
            r = n.value(r)
            long = {"system": [m["content"].splitlines() for m in r["messages"] if m["role"] == "system"], "tools": r.pop("tools")}
            r["messages"] = [m for m in r["messages"] if m["role"] != "system"]
            r["system_and_tools"] = "same as request 1" if long == first else long
            first = first or long
            out["llm_requests"].append(r)
        out["side_requests"] = len(llm.extra)
        db = home / "state.db"
        out["db_sessions"] = rows(db, "SELECT * FROM sessions ORDER BY started_at, id", n)
        out["db_messages"] = rows(db, "SELECT * FROM messages ORDER BY id", n)
        out["work_files"] = {str(f.relative_to(work)): n.text(f.read_text(errors="replace")) for f in sorted(work.rglob("*")) if f.is_file()}
        out["home_files"] = {str(f.relative_to(home)): n.text(f.read_text()) for d in ("memories", "skills") for f in sorted((home / d).rglob("*.md"))
                             if "count-lines" in str(f) or d == "memories"}
        return out
    finally:
        stop(top)
        llm.close()
        for _ in range(5):  # a process that stops can still write a last file
            shutil.rmtree(top, ignore_errors=True)
            if not os.path.exists(top):
                break
            time.sleep(0.5)


def _is_ferrmes_gateway(binary_path):
    """Return True when binary_path is ferrmes or a test-kit venv configured with a ferrmes gateway."""
    bin_path = Path(binary_path)
    if bin_path.name == "ferrmes":
        return True
    hkit = bin_path.parent.parent / "hkit.json"
    if not hkit.is_file():
        return False
    try:
        conf = json.loads(hkit.read_text("utf-8"))
    except (OSError, json.JSONDecodeError):
        return False
    gateway = conf.get("gateway")
    if not isinstance(gateway, str) or not gateway:
        return False
    return not any(
        stub in gateway for stub in ("python_gateway.py", "no_gateway.sh", "wrong_gateway.sh")
    )


def _apply_brand_decisions_to_system_prompts(recording, binary_path):
    """Apply approved ferrmes-mma.48 brand pairs only to llm_requests system prompt lines when checking ferrmes."""
    if not _is_ferrmes_gateway(binary_path):
        return recording
    path = Path(__file__).resolve().parent.parent.parent / "brand_decisions.json"
    data = json.loads(path.read_text("utf-8"))
    assert data["decision"] == "ferrmes-mma.48"
    replacements = data["replacements"]

    def rebrand_line(text):
        out = text
        for hermes, ferrmes in replacements:
            if hermes in out:
                out = out.replace(hermes, ferrmes)
        return out

    for req in recording.get("llm_requests", ()):
        sat = req.get("system_and_tools")
        if isinstance(sat, dict) and isinstance(sat.get("system"), list):
            sat["system"] = [
                [rebrand_line(line) for line in block] if isinstance(block, list) else block
                for block in sat["system"]
            ]
    return recording


def differences(a, b, limit=40):
    x, y = (json.dumps(v, indent=1, ensure_ascii=False).splitlines() for v in (a, b))
    d = [line[:240] for line in difflib.unified_diff(x, y, "expected", "found", lineterm="", n=1)]
    return d[:limit] + ([f"... {len(d) - limit} more lines"] if len(d) > limit else [])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=["record", "check"])
    ap.add_argument("hermes")
    ap.add_argument("-k", default="")
    ap.add_argument("-j", type=int, default=2)
    ap.add_argument("--golden", default=str(Path(__file__).resolve().parent / "golden"))
    ap.add_argument("--out")
    a = ap.parse_args()
    golden = Path(a.golden)
    config = (golden / "config.yaml").read_text() if (golden / "config.yaml").exists() else ""
    names = [n for n in SESSIONS if any(part in n for part in a.k.split(","))
             and (a.mode == "record" or not config or (golden / f"{n}.json").exists())]
    hermes = os.path.abspath(a.hermes)

    def one(name):
        gold = golden / f"{name}.json"
        try:
            got = play(name, hermes, config)
            if a.out:
                Path(a.out).mkdir(parents=True, exist_ok=True)
                Path(a.out, name + ".json").write_text(json.dumps(got, indent=1, ensure_ascii=False))
            want = (
                play(name, hermes, config)
                if a.mode == "record"
                else _apply_brand_decisions_to_system_prompts(json.loads(gold.read_text()), hermes)
            )
        except (subprocess.TimeoutExpired, OSError) as e:
            return name, [f"{type(e).__name__}: {e}"]
        d = differences(want, got)
        if a.mode == "record" and not d:
            gold.parent.mkdir(parents=True, exist_ok=True)
            gold.write_text(json.dumps(got, indent=1, ensure_ascii=False) + "\n")
        return name, d

    bad = 0
    with cf.ThreadPoolExecutor(a.j) as ex:
        for name, d in ex.map(one, names):
            print(("SAME      " if not d else "DIFFERENT ") + name, flush=True)
            for line in d:
                print("    " + line)
            bad += bool(d)
    print(f"{len(names) - bad} of {len(names)} sessions are the same")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
