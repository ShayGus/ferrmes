"""Record how programs talk with the API server of Hermes v1.0.8, with the whole gateway.

    api_talks_oracle.py HERMES tests/gateway/hermes/api_talks.json > NEW [NAME...]

Each talk starts the real gateway with a stand-in for the model server. `config` is more of `config.yaml`, `env` more of
`.env`, and a variable with the value null is not there. A step is one of these:
  {"call": "POST /v1/runs", "body": JSON}  a request with the key of the server. `text` is a body as it is, `heads` has more
                        headers, and null takes one away
  {"ends": NAME}        waits for the end of the request that had "as": NAME. Such a request runs beside the next steps. Its
                        own step ends when the model has its question, or when the request ends, and after a moment for a
                        GET and with "queues": true, when the request waits for a turn that runs
  {"leaves": NAME}      the program closes the connection of that request
  {"model": "holds"}    waits until the model holds an answer
  {"model": "answers"}  waits the same, and then the model ends the answers that it holds
  {"rows": SQL}         reads `state.db`, or the file in `file`. {"sql": SQL} changes it
  {"locks": FILE}       another program begins to write to that database, and ends with {"locks": null}
  {"modes": [FILE]}     the permissions of files in the home of the agent
  {"writes": {FILE: TEXT}}  changes files in the home. With null, an empty folder takes its place
  {"grows": FILE}       whether a program of the agent still writes to that file
  {"waits": SECONDS}    nothing comes for so long
  {"reads": NAME}       looks at what came of that request so far, for its `saves`
  {"stop": true}        the gateway gets the signal to stop, and ends. "KILL" gives it no time. "begins" does not wait for the
                        end, and "ends" only waits for it
  {"start": true}       it starts again
With "until": {PATH: VALUE}, a call goes out again, or `rows` are read again, until the answer has this value. With
"saves": {NAME: PATH}, later steps have that value as {NAME}. A path is `status`, `heads.NAME`, or names and places in
the body or the list of events. With "raw": true, the answer has the text of the body. With "only": [PATH], it has only
these parts. "drops": [NAME] takes these fields out of each object. "signs": true adds the comments of a stream, which
keep the connection open.
The model answers a text that ends with a key of `answers` with its entry, or with "Fine". An entry is a text, a list of
entries of which each request takes the next one, or an object: {"calls": [[TOOL, ARGUMENTS], ...], "then": ENTRY} for
calls and the answer after them, with `says` as a text in front of the calls and `thinks` as thoughts; {"parts": [TEXT,
...]} for a text in parts; or {"status": NUMBER, "error": JSON} for a refusal. The model holds the end of each answer to
a text that ends with an entry of `holds`.
Each step gets in `expected` its answer, or null. `asked` has what the model got: each time the chat without the
instructions, and the other fields of the request. `log` has the warnings and errors. Times, names with random parts and
ports are replaced in the same way as in the Rust test. The script opens no connection to another computer.
"""
import http.client
import http.server
import json
import os
from pathlib import Path
import random
import re
import signal
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import traceback

from email_talks_oracle import Talk, record, root

KEY = "a-key-for-the-tests-0123456789abcdef"
DULL = ("date", "server", "content-length", "connection", "transfer-encoding")
# The heads of each answer that is no stream. An answer in the file has `secure` instead.
SECURE = {
    "content-security-policy": "default-src 'none'; frame-ancestors 'none'",
    "permissions-policy": "camera=(), microphone=(), geolocation=()", "referrer-policy": "no-referrer",
    "strict-transport-security": "max-age=31536000; includeSubDomains", "x-content-type-options": "nosniff",
    "x-frame-options": "DENY", "x-xss-protection": "0"}
# What is different in each run. An `api-` name comes from the texts of the chat, so it is the same each time. But one that
# follows the name of a response is not, and a case says so with `random_ids`.
RANDOM = re.compile(
    r"(?P<keep>api-[0-9a-f]{16}\b)|(?P<uuid>[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})"
    r"|(?P<chat>\d{8}_\d{6}_[0-9a-f]{6,8})|(?P<before>^|[^0-9A-Za-z])(?P<hex>[0-9a-f]{16,64})\b")
QUIET = 0.3
NOT_COMPARED = (
    "WARNING agent.relay_runtime: ", "WARNING gateway.session_authority: ", "Interrupted provider wait counted as stale ",
    "ERROR asyncio: ", "hermes_cli.plugins: Hook '",
    "Shutdown context", "Streaming failed before delivery", "API call failed (attempt ", "Non-retryable client error",
    "Retrying API call in ", "gateway.lifecycle_ledger: ", "hermes_state_lockowners: ", "in-process writer mutex unavailable",
    "Wedged-turn stack dump",
)


def at(answer, path):
    """The value behind a path, or null."""
    for name in path.split("."):
        try:
            answer = answer[int(name)] if isinstance(answer, list) else answer[name]
        except (KeyError, IndexError, TypeError, ValueError):
            return None
    return answer


class Request(threading.Thread):
    """One request, and what came back."""

    def __init__(self, port, method, path, body, heads):
        super().__init__(daemon=True)
        self.connection = http.client.HTTPConnection("127.0.0.1", port, timeout=120)
        self.what, self.answer, self.read = (method, path, body, heads), None, b""
        self.start()

    def run(self):
        try:
            method, path, body, heads = self.what
            self.connection.request(method, path, body, heads)
            response = self.connection.getresponse()
            heads = {name.lower(): value for name, value in response.getheaders() if name.lower() not in DULL}
            is_secure = SECURE.items() <= heads.items()
            heads = {name: value for name, value in sorted(heads.items()) if not is_secure or name not in SECURE}
            self.answer = {"status": response.status, "secure": is_secure, "heads": heads}
            while part := response.read1():
                self.read += part
        except (OSError, http.client.HTTPException, AttributeError, ValueError) as error:
            self.answer = {**(self.answer or {}), "broken": True}

    def leave(self):
        if self.connection.sock:
            self.connection.sock.shutdown(socket.SHUT_RDWR)


class ApiTalk(Talk):
    app = "api_server"

    def __init__(self, case):
        super().__init__(case)
        self.lists = {end: list(answer) for end, answer in case.get("answers", {}).items() if isinstance(answer, list)}
        self.names, self.saved, self.requests, self.freed, self.held = {}, {}, {}, threading.Condition(), 0
        self.times_freed = 0
        self.port = self.free_port()

    @staticmethod
    def free_port():
        """A port that the system does not give to the connections of the other talks."""
        while True:
            try:
                with socket.create_server(("127.0.0.1", random.randrange(20000, 32000))) as free:
                    return free.getsockname()[1]
            except OSError:
                pass

    def label(self, found):
        if found["keep"] and not self.case.get("random_ids"):
            return found[0]
        kind = next(name for name in ("keep", "uuid", "chat", "hex") if found[name])
        names = self.names.setdefault(kind, {})
        name = "api" if kind == "keep" else kind
        return f"{found['before'] or ''}{name}-{names.setdefault(found[kind], len(names) + 1)}"

    def clean_text(self, text):
        # A random name can have the digits of a port.
        text = re.sub(rf"\b{self.port}\b", "PORT", text.replace(self.folder, "HOME"))
        text = re.sub(rf":{self.brain_port}\b", ":MODEL", text)
        text = re.sub(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(\+00:00|Z)?", "DATE", text)
        text = re.sub(r"\bapi_\d{10}_[0-9a-f]{8}\b", "api_NEW", re.sub(r"\b1[78]\d{8}\.\d+\b", "TIME", text))
        text = re.sub(r"\b\d+(\.\d+)?s\b", "SECONDS", text)
        text = re.sub(r'"pid": \d+', '"pid": NEW', re.sub(r"\bproc_[0-9a-f]{12}\b", "proc_NEW", text))
        return RANDOM.sub(self.label, text)

    def clean_all(self, value):
        if isinstance(value, str):
            return self.clean_text(value)
        if isinstance(value, list):
            return [self.clean_all(one) for one in value]
        if isinstance(value, dict):
            return {self.clean_text(name): self.clean_all(one) for name, one in value.items()}
        if not isinstance(value, bool) and isinstance(value, (int, float)) and 1.7e9 < value < 2.5e9:
            return "TIME" if isinstance(value, int) else "TIME.0"
        return value

    def model(self, body, write):
        chat = body["messages"][body["messages"][0]["role"] == "system":]
        text = lambda content: content if isinstance(content, str) else json.dumps(content)
        last = text(next(m for m in reversed(chat) if m["role"] == "user")["content"])
        ends = [end for end in self.case.get("answers", {}) if last.endswith(end)]
        found = self.case["answers"][ends[0]] if ends else "Fine"
        if isinstance(found, list):
            with self.lock:
                found = self.lists[ends[0]].pop(0) if len(self.lists[ends[0]]) > 1 else self.lists[ends[0]][0]
        fields = {name: value for name, value in body.items() if name not in ("messages", "tools", "stream", "stream_options")}
        seen = []
        for message in chat:
            calls = [[call["function"]["name"], call["function"]["arguments"]] for call in message.get("tool_calls") or []]
            seen.append([message["role"], text(message["content"] or ""), *([calls] if calls else [])])
        self.instructions = next((text(m["content"]) for m in body["messages"][:1] if m["role"] == "system"), None)
        self.note(self.asked, {"chat": seen, **fields})
        if isinstance(found, dict) and chat[-1]["role"] == "tool" and "then" in found:
            found = found["then"]
        found = {"parts": [found]} if isinstance(found, str) else found
        if "status" in found:
            return write(found["status"], {"error": found["error"]})
        calls = [{"index": place, "id": f"call_{place}", "type": "function",
                  "function": {"name": name, "arguments": json.dumps(arguments).replace("HOME", self.folder)}}
                 for place, (name, arguments) in enumerate(found.get("calls", []))]
        deltas = [{"role": "assistant", "content": ""}]
        deltas += [{"reasoning_content": found["thinks"]}] if "thinks" in found else []
        deltas += [{"content": part} for part in found.get("parts", [found.get("says", "")]) if part]
        deltas += [{"tool_calls": calls}] if calls else []
        usage = {"prompt_tokens": 100, "completion_tokens": 20, "total_tokens": 120}
        reason = "tool_calls" if calls else "stop"
        is_held = any(last.endswith(end) for end in self.case.get("holds", []))
        chunk = {"id": "1", "object": "chat.completion.chunk", "model": body["model"], "created": 1}
        row = lambda **more: f"data: {json.dumps({**chunk, **more})}\n\n"
        if not body.get("stream"):
            whole = {name: value for delta in deltas for name, value in delta.items()}
            whole["content"] = "".join(delta.get("content", "") for delta in deltas)
            if is_held:
                self.hold()
            choices = [{"index": 0, "message": whole, "finish_reason": reason}]
            return write(200, {**chunk, "object": "chat.completion", "choices": choices, "usage": usage})
        write(200, None)
        for place, delta in enumerate(deltas):
            if is_held and place == len(deltas) - 1:
                write(0, ": wait\n\n")
                self.hold()
            write(0, row(choices=[{"index": 0, "delta": delta, "finish_reason": None}]))
        write(0, row(choices=[{"index": 0, "delta": {}, "finish_reason": reason}]))
        write(0, row(choices=[], usage=usage) + "data: [DONE]\n\n")

    def hold(self):
        with self.freed:
            self.held, before = self.held + 1, self.times_freed
            self.freed.wait_for(lambda: self.times_freed > before, 120)
            self.held -= 1

    def brain(talk):
        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def do_GET(self):
                self.send_error(404)

            def do_POST(self):
                raw = self.rfile.read(int(self.headers.get("Content-Length") or 0))
                if not self.path.endswith("/chat/completions"):  # Hermes looks for the size of a model
                    return self.send_error(404)

                def write(status, data):
                    try:
                        if status:
                            self.send_response(status)
                            self.send_header("Content-Type", "text/event-stream" if data is None else "application/json")
                            self.end_headers()
                        if data is not None:
                            self.wfile.write(data.encode() if isinstance(data, str) else json.dumps(data).encode())
                        self.wfile.flush()
                    except OSError:  # Hermes stopped the turn
                        pass

                talk.model(json.loads(raw), write)

        return Handler

    def fill(self, text):
        for name, value in self.saved.items():
            text = text.replace(f"{{{name}}}", str(value))
        return text

    def send(self, step):
        method, path = self.fill(step["call"]).split(" ")
        heads = {"Authorization": f"Bearer {KEY}", "Content-Type": "application/json", **step.get("heads", {})}
        heads = {name: self.fill(value) for name, value in heads.items() if value is not None}
        body = step.get("text", json.dumps(step["body"]) if "body" in step else None)
        return Request(self.port, method, path, None if body is None else self.fill(body).encode(), heads)

    def shown(self, request, step):
        answer, text = request.answer, request.read.decode()
        kind = answer.get("heads", {}).get("content-type", "")
        if step.get("raw"):
            return {**answer, "text": text}
        if kind.startswith("text/event-stream"):
            events = []
            for block in filter(None, text.split("\n\n")):
                fields = [line.partition(": ")[::2] for line in block.split("\n")]
                data = "\n".join(value for name, value in fields if name == "data")
                names = {name: value for name, value in fields if name not in ("data", "")}
                try:
                    data = json.loads(data)
                except ValueError:
                    pass
                if data or names:
                    events.append({**names, "data": data})
            answer["body"] = events
            if step.get("signs"):
                answer["signs"] = [line for line in text.split("\n") if line.startswith(":")]
        elif text:
            try:
                answer["body"] = json.loads(text)
            except ValueError:
                answer["body"] = text
        for name, path in step.get("saves", {}).items():
            self.saved[name] = at(answer, path) if path.split(".")[0] in ("status", "heads") else at(answer["body"], path)
        return answer

    def without(self, value, names):
        if isinstance(value, list):
            return [self.without(one, names) for one in value]
        if isinstance(value, dict):
            return {name: self.without(one, names) for name, one in value.items() if name not in names}
        return value

    def part(self, answer, step):
        answer = self.without(answer, step.get("drops", []))
        if "only" in step:
            return {path: at(answer if path.split(".")[0] in ("status", "heads") else answer.get("body"), path)
                    for path in step["only"]}
        return answer

    def do(self, step):
        """Does a step. Gives what the answer of Hermes is."""
        home = Path(self.folder, "home")
        if "call" in step:
            asked = len(self.asked)
            request = self.send(step)
            if "as" in step:
                self.requests[step["as"]] = request, step
                if step["call"].startswith("GET ") or "queues" in step:
                    time.sleep(1)
                else:
                    self.wait(lambda: len(self.asked) > asked or not request.is_alive(), 60)
                return None
            request.join(120)
            answer, end = self.shown(request, step), time.time() + 30
            while any(at(answer.get("body"), path) != value for path, value in step.get("until", {}).items()):
                if time.time() > end:
                    print(f"{self.case['name']}: {step} never came: {answer}", file=sys.stderr)
                    break
                time.sleep(0.1)
                request = self.send(step)
                request.join(120)
                answer = self.shown(request, step)
            return self.part(answer, step)
        if "ends" in step:
            request, call = self.requests[step["ends"]]
            request.join(120)
            return self.part(self.shown(request, {**call, **step}), {**call, **step})
        if "reads" in step:
            self.shown(self.requests[step["reads"]][0], step)
        elif "leaves" in step:
            self.requests[step["leaves"]][0].leave()
        elif "model" in step:
            self.wait(lambda: self.held, 60)
            if step["model"] == "answers":
                with self.freed:
                    self.times_freed += 1
                    self.freed.notify_all()
                time.sleep(0.5)
        elif "rows" in step or "sql" in step:
            db = sqlite3.connect(home / step.get("file", "state.db"), timeout=20)
            end = time.time() + 30
            while True:
                with db:
                    rows = [list(row) for row in db.execute(self.fill(step.get("rows") or step["sql"]))]
                if all(at(rows, path) == value for path, value in step.get("until", {}).items()) or time.time() > end:
                    break
                time.sleep(0.1)
            db.close()
            return rows if "rows" in step else None
        elif "locks" in step:
            if step["locks"]:
                self.lock_of_file = sqlite3.connect(home / step["locks"], timeout=20, check_same_thread=False)
                self.lock_of_file.execute("BEGIN IMMEDIATE")
            else:
                self.lock_of_file.close()
        elif "modes" in step:
            return [oct((home / name).stat().st_mode & 0o777) if (home / name).exists() else None for name in step["modes"]]
        elif "writes" in step:
            for name, text in step["writes"].items():
                if text is None:
                    (home / name).unlink(missing_ok=True)
                    (home / name).mkdir(parents=True)
                else:
                    (home / name).write_text(text.replace("MODEL", str(self.brain_port)))
        elif "grows" in step:
            before = (home / step["grows"]).stat().st_size
            time.sleep(1)
            return (home / step["grows"]).stat().st_size > before
        elif "waits" in step:
            time.sleep(step["waits"])
        elif "start" in step:
            self.begin()
        else:
            if step["stop"] == "KILL":
                os.killpg(self.process.pid, signal.SIGKILL)
            if step["stop"] != "ends":
                self.process.send_signal(signal.SIGTERM)
            if step["stop"] == "begins":
                time.sleep(1)
            else:
                self.process.wait(90)
        return None

    def begin(self):
        log = Path(self.folder, "home/logs/gateway.log")
        before = len(log.read_text()) if log.exists() else 0
        self.process = self.start()
        self.wait(lambda: log.exists() and "✓ api_server connected" in log.read_text()[before:], 90)
        self.wait(lambda: "Press Ctrl+C to stop" in log.read_text()[before:], 90)

    def run(self):
        try:
            return self.talk()
        except Exception:
            print(self.case["name"], file=sys.stderr)
            traceback.print_exc()
            return self.case

    def talk(self):
        brain = self.serve(http.server.ThreadingHTTPServer, self.brain())
        self.brain_port = brain.server_port
        with tempfile.TemporaryDirectory() as folder:
            self.folder, home = folder, Path(folder, "home")
            home.mkdir()
            (home / "config.yaml").write_text(
                f"_config_version: 60\nmodel: {{default: small, provider: custom, api_key: test-key, context_length: 200000, "
                f"base_url: 'http://127.0.0.1:{brain.server_port}/v1'}}\n"
                "onboarding: {seen: {busy_input_prompt: true, profile_build_offered: true}}\n"
                "auxiliary: {title_generation: {enabled: false}}\n"
                + self.case.get("config", "").replace("MODEL", str(brain.server_port)))
            self.variables = {"API_SERVER_ENABLED": "true", "API_SERVER_KEY": KEY, "API_SERVER_PORT": self.port}
            self.write_variables(self.case.get("env", {}))
            environment = {
                "PATH": os.environ["PATH"], "HOME": folder, "HERMES_HOME": str(home), "TMPDIR": folder,
                "HERMES_GATEWAY_LOCK_DIR": str(Path(folder, "locks")), "HERMES_DISABLE_LAZY_INSTALLS": "1",
                "LANG": "C.UTF-8", "PYTHONHASHSEED": "0", "TZ": "UTC"}
            command = [sys.executable, "-B", "-m", "hermes_cli.main", "--profile", "default", "gateway", "run", "--quiet"]
            self.start = lambda: subprocess.Popen(command, cwd=root, env=environment, stdout=subprocess.DEVNULL,
                                                  stderr=subprocess.DEVNULL, start_new_session=True)
            expected = []
            try:
                self.begin()
                for step in self.case["steps"]:
                    expected.append(self.do(step))
                    self.wait(lambda: time.time() - self.last > QUIET, 90)
            finally:
                if self.process.poll() is None:
                    os.killpg(self.process.pid, signal.SIGTERM)
                try:
                    self.process.wait(60)
                except subprocess.TimeoutExpired:
                    os.killpg(self.process.pid, signal.SIGKILL)
                    self.process.wait()
                brain.shutdown()
            lines = (home / "logs/errors.log").read_text().splitlines()
            lines = (re.fullmatch(r"\S+ \S+ ((?:WARNING|ERROR) .*)", line) for line in lines)
            lines = [line[1] for line in lines if line and not any(part in line[1] for part in NOT_COMPARED)]
            if os.environ.get("KEEP"):
                Path(os.environ["KEEP"], self.case["name"] + ".txt").write_text(self.instructions or "")
            given = {k: v for k, v in self.case.items() if k not in ("expected", "asked", "log")}
            found = {"expected": expected, "asked": self.asked, "log": lines}
            return {**given, **{name: self.clean_all(value) for name, value in found.items()}}


if __name__ == "__main__":
    record(ApiTalk)
