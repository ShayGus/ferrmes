"""Record talks with the whole gateway of Hermes v1.0.8 in WhatsApp: who may write, messages and files in both directions,
commands, questions and what happens during a turn.

    whatsapp_talks_oracle.py HERMES tests/gateway/hermes/whatsapp_talks.json > NEW [NAME...]

Each talk starts the real gateway with a stand-in for the Node bridge and one for the model server. The adapter starts the
stand-in as its bridge, with its own port and token, and talks to it over HTTP. A talk has `env` (variables of `.env`),
`whatsapp` (`platforms.whatsapp.extra`), `config` (more of `config.yaml`), `files` in the home folder of the user, `replies`
of the model in their order (a text, {"hold": TEXT} or {"text": TEXT, "calls": [[NAME, ARGUMENTS]]}; after them "Fine") and
`steps`. A step is
  TEXT                  the owner writes it in private
  [RECORD, ...]         the bridge gives these records with one answer. What a record does not name is as in a text of the
                        owner in private. A record with `event` goes as it is
  {"model": "answers"}  the model ends the answer that it holds
  {"bridge": "holds"}   the bridge keeps the answers to all later calls that send something, so a turn that tells the chat
                        something before it starts does not start
  {"bridge": "answers"} the bridge gives these answers
  {"approve": "code"}   `hermes pairing approve whatsapp CODE` with the last code that somebody got
  {"webhook": NAME, "body": BODY} another program sends a signed web request to this subscription
PORT in `env` is a free port for the web requests. HOME in a step, a file, an answer or the configuration is the home folder of the user.
Each step gets in `expected` the calls to the bridge without `typing`, and the last message that the model got before the
next step. `log` has the warnings and errors of the parts in LOGGERS. Two things that ferrmes does not have yet are left out:
the note for the model about the first message ever, and the tip after `/new`. The script opens no connection to another
computer.
"""
import concurrent.futures
import hashlib
import hmac
import http.server
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

LOGGERS = ("gateway.run", "gateway.platforms.base", "gateway.platforms.whatsapp", "plugins.platforms.whatsapp.adapter",
           "hermes_plugins.platforms__whatsapp.adapter")
QUIET = 4.5  # so long nothing more happens before the next step
SLOW = 40  # so long the first message can take to its first sign: the first turn of Hermes starts slowly
FIRST_NOTE = "\n\n[System note: This is the user's very first message ever."
OWNER = "15550001001@s.whatsapp.net"
SECRET = b"made-up-secret"
root, source, *names = sys.argv[1:]
root = Path(root).resolve()

NODE = '''#!%s
"""Stands in for Node.js: it proves the token as bridge.js does, and passes everything else on."""
import hashlib, hmac, http.server, json, os, sys, urllib.request
if "--version" in sys.argv:
    print("v22.0.0")
    sys.exit()
arguments = dict(zip(sys.argv[2::2], sys.argv[3::2]))
token = os.environ["HERMES_WHATSAPP_BRIDGE_TOKEN"]
class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass
    def do_GET(self):
        raw = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        status = 200
        if self.path == "/auth-proof":
            challenge = self.headers["X-Hermes-Bridge-Challenge"].encode()
            data = json.dumps({"authProof": hmac.new(token.encode(), challenge, hashlib.sha256).hexdigest()}).encode()
        elif self.headers.get("Authorization") != "Bearer " + token:
            status, data = 401, b"{}"
        elif self.path == "/health":
            data = json.dumps({"status": "connected", "session": arguments["--session"]}).encode()
        else:
            url = "%s/bridge" + self.path
            with urllib.request.urlopen(urllib.request.Request(url, raw or None)) as answer:
                data = answer.read()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)
    do_POST = do_GET
http.server.ThreadingHTTPServer(("127.0.0.1", int(arguments["--port"])), Handler).serve_forever()
'''
# Hermes takes only the Node.js that it installed itself.
START = '''
import sys
import hermes_constants
hermes_constants.find_node_executable = lambda command: %r
sys.argv = ["hermes", *sys.argv[1:]]
from hermes_cli.main import main
main()
'''


def free_port():
    with http.server.socketserver.TCPServer(("127.0.0.1", 0), None) as server:
        return server.server_address[1]


class Talk:
    def __init__(self, case):
        self.case = case
        self.lock, self.records, self.number = threading.Lock(), [], 0
        self.calls, self.asked, self.last = [], [], time.time()
        self.is_held, self.replies = threading.Event(), list(case.get("replies", []))
        self.bridge_answers = threading.Event()
        self.bridge_answers.set()

    def put(self, records):
        with self.lock:
            for record in records:
                if "event" not in record:
                    self.number += 1
                    sender = record.get("senderId", OWNER)
                    chat = record.get("chatId", sender)
                    record = {
                        "messageId": f"IN{self.number}", "chatId": chat, "senderId": sender, "senderName": "Ada",
                        "chatName": "Kitchen" if chat.endswith("@g.us") else "Ada", "isGroup": chat.endswith("@g.us"),
                        "fromOwner": False, "body": "", "hasMedia": False, "mediaType": "", "mediaUrls": [],
                        "mentionedIds": [], "botIds": ["15550001000@s.whatsapp.net", "900000001000@lid"],
                        "timestamp": int(time.time()), **record}
                self.records.append(record)
            self.last = time.time()

    def bridge(self, route, body):
        answer = self.take(route, body)
        if route not in ("messages", "typing") and not route.startswith("chat/"):
            self.bridge_answers.wait(120)
        return answer

    def take(self, route, body):
        with self.lock:
            if route == "messages":
                records, self.records = self.records, []
                return records
            if route.startswith("chat/"):
                chat = route.removeprefix("chat/")
                return {"name": "Kitchen", "isGroup": chat.endswith("@g.us"), "participants": []}
            if route != "typing":
                self.calls.append([route, body])
                self.last = time.time()
            number = f"OUT{len(self.calls)}"
            return {"success": True, "messageId": number, "messageIds": [number]}

    def model(self, body, write):
        text = next(m["content"] for m in reversed(body["messages"]) if m["role"] == "user")
        with self.lock:
            self.asked.append(text.split(FIRST_NOTE)[0])
            self.last = time.time()
            reply = self.replies.pop(0) if self.replies else "Fine"
        if isinstance(reply, str):
            reply = {"text": reply}
        reply = json.loads(json.dumps(reply).replace("HOME", self.folder))
        chunk = {"id": "1", "object": "chat.completion.chunk", "model": "small", "created": 1}
        calls = [{"index": i, "id": f"call_{len(self.asked)}_{i}", "type": "function",
                  "function": {"name": name, "arguments": json.dumps(arguments)}}
                 for i, (name, arguments) in enumerate(reply.get("calls", []))]
        delta = {"role": "assistant", "content": reply.get("hold", reply.get("text", ""))}
        write(chunk, {**delta, **({"tool_calls": calls} if calls else {})}, None)
        if "hold" in reply:
            self.is_held.clear()
            self.is_held.wait(120)
        number = len(self.asked)
        usage = {"prompt_tokens": 100 + number, "completion_tokens": 10, "total_tokens": 110 + number}
        write(chunk, {}, "tool_calls" if calls else "stop", None if "hold" in reply else usage)
        with self.lock:
            self.last = time.time()

    def handler(talk):
        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def answer(self, value, status=200):
                data = json.dumps(value).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                try:
                    self.wfile.write(data)
                except OSError:  # Hermes ends
                    pass

            def do_GET(self):
                if self.path.startswith("/bridge/"):
                    return self.do_POST()
                self.answer({}, 404)

            def do_POST(self):
                raw = self.rfile.read(int(self.headers.get("Content-Length") or 0))
                if self.path.startswith("/bridge/"):
                    return self.answer(talk.bridge(self.path.removeprefix("/bridge/"), json.loads(raw or "null")))
                if not self.path.endswith("/chat/completions"):  # Hermes looks for the size of a model
                    return self.answer({}, 404)
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()

                def write(chunk, delta, end, usage=None):
                    part = {"index": 0, "delta": delta, "finish_reason": end}
                    try:
                        self.wfile.write(f"data: {json.dumps({**chunk, 'choices': [part]})}\n\n".encode())
                        if usage:
                            self.wfile.write(f"data: {json.dumps({**chunk, 'choices': [], 'usage': usage})}\n\n".encode())
                        if end:
                            self.wfile.write(b"data: [DONE]\n\n")
                        self.wfile.flush()
                    except OSError:  # Hermes stopped the turn
                        pass

                talk.model(json.loads(raw), write)

        return Handler

    def told(self, value):
        """The parts that differ between two runs get a name."""
        text = json.dumps(value, ensure_ascii=False).replace(self.folder, "HOME")
        text = re.sub(r"(?s)\\n✦ Tip:.*?(?=\")", "", text)
        text = re.sub(r"(?<=\.1:)\d+", "PORT", text)
        text = re.sub(r"(?<=approve whatsapp )[A-Z0-9]{8}|(?<=pairing code: `)[A-Z0-9]{8}", "CODE", text)
        text = re.sub(r"\b20\d{6}_\d{6}_[0-9a-f]+", "SESSION", text)
        return json.loads(re.sub(r"\b20\d\d-\d\d-\d\d \d\d:\d\d", "TIME", text))

    def do(self, step, run):
        if isinstance(step, str):
            self.put([{"body": step.replace("HOME", self.folder)}])
        elif isinstance(step, list):
            self.put(json.loads(json.dumps(step).replace("HOME", self.folder)))
        elif "model" in step:
            self.is_held.set()
        elif step.get("bridge") == "holds":
            self.bridge_answers.clear()
        elif "bridge" in step:
            self.bridge_answers.set()
        elif "webhook" in step:
            body = json.dumps(step["body"]).encode()
            head = {"Content-Type": "application/json", "X-GitHub-Event": "push",
                    "X-Hub-Signature-256": "sha256=" + hmac.new(SECRET, body, hashlib.sha256).hexdigest()}
            address = f"http://127.0.0.1:{self.port}/webhooks/{step['webhook']}"
            urllib.request.urlopen(urllib.request.Request(address, body, head)).close()
        else:
            [*_, code] = re.findall(r"approve whatsapp ([A-Z0-9]{8})", json.dumps(self.calls))
            run("pairing", "approve", "whatsapp", code).wait()

    def wait(self, check, seconds):
        end = time.time() + seconds
        while not check():
            if time.time() > end:
                raise TimeoutError(self.case["name"])
            time.sleep(0.05)

    def run(self):
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), self.handler())
        server.daemon_threads = True
        threading.Thread(target=server.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{server.server_port}"
        with tempfile.TemporaryDirectory() as folder:
            self.folder = folder
            folder = Path(folder)
            home = folder / "home"
            session, bridge = home / "platforms/whatsapp/session", folder / "bridge"
            session.mkdir(parents=True)
            (session / "creds.json").write_text('{"me": {"id": "15550001000:1@s.whatsapp.net"}}')
            (bridge / "node_modules").mkdir(parents=True)
            (bridge / "bridge.js").write_text("")
            (bridge / "package.json").write_text("{}")
            (bridge / "node_modules/.hermes-pkg-hash").write_text("44136fa355b3678a")  # of this package.json
            node = folder / "node"
            node.write_text(NODE % (sys.executable, base))
            node.chmod(0o755)
            extra = {"bridge_script": str(bridge / "bridge.js"), "bridge_port": free_port(),
                     **self.case.get("whatsapp", {})}
            (home / "config.yaml").write_text(
                f"_config_version: 60\nmodel: {{default: small, provider: custom, base_url: {base}/v1, api_key: test-key, "
                f"context_length: 200000}}\nplatforms: {{whatsapp: {{extra: {json.dumps(extra)}}}}}\n"
                "onboarding: {seen: {busy_input_prompt: true, profile_build_offered: true}}\n"
                "auxiliary: {title_generation: {enabled: false}}\n"
                + self.case.get("config", "").replace("HOME", self.folder))
            for name, text in self.case.get("files", {}).items():
                (folder / name).parent.mkdir(parents=True, exist_ok=True)
                (folder / name).write_text(text)
            self.port = free_port()
            variables = {k: v.replace("PORT", str(self.port)) for k, v in self.case["env"].items()}
            (home / ".env").write_text("".join(f"{k}={v}\n" for k, v in variables.items()))
            environment = {
                "PATH": os.environ["PATH"], "HOME": str(folder), "HERMES_HOME": str(home), "TMPDIR": str(folder),
                "HERMES_GATEWAY_LOCK_DIR": str(folder / "locks"), "HERMES_DISABLE_LAZY_INSTALLS": "1", "LANG": "C.UTF-8",
                "PYTHONHASHSEED": "0"}

            def run(*arguments):
                command = [sys.executable, "-B", "-c", START % str(node), "--profile", "default", *arguments]
                return subprocess.Popen(command, cwd=root, env=environment, stdout=subprocess.DEVNULL,
                                        stderr=subprocess.DEVNULL, start_new_session=True)

            process = run("gateway", "run", "--quiet")
            log = home / "logs/gateway.log"
            expected = []
            try:
                self.wait(lambda: log.exists() and "✓ whatsapp connected" in log.read_text(), 120)
                time.sleep(2)
                for step in self.case["steps"]:
                    calls, asked = len(self.calls), len(self.asked)
                    self.last = time.time()
                    self.do(step, run)
                    if not expected:
                        self.wait(lambda: self.calls or self.asked or time.time() - self.last > SLOW, 90)
                    self.wait(lambda: time.time() - self.last > QUIET, 90)
                    expected.append({"calls": self.told(self.calls[calls:]), "model": self.told(self.asked[asked:])})
            except TimeoutError:
                print(log.read_text() if log.exists() else "no log", file=sys.stderr)
                raise
            finally:
                if process.poll() is None:
                    os.killpg(process.pid, signal.SIGTERM)
                try:
                    process.wait(30)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    process.wait()
                server.shutdown()
            kept = re.compile(rf"\S+ \S+ ((?:WARNING|ERROR) (?:{'|'.join(map(re.escape, LOGGERS))}): .*)")
            lines = (kept.fullmatch(line) for line in (home / "logs/errors.log").read_text().splitlines())
            lines = self.told([line[1] for line in lines if line and "Shutdown context" not in line[1]])
        given = {k: v for k, v in self.case.items() if k not in ("expected", "log")}
        return {**given, "expected": expected, "log": lines}


shared = json.loads(Path(source).read_text())
with concurrent.futures.ThreadPoolExecutor(14) as pool:
    done = pool.map(lambda case: Talk(case).run() if case["name"] in names or not names else case, shared["talks"])
    shared["talks"] = list(done)
print(json.dumps(shared, ensure_ascii=False, indent=1))
