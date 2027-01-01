"""Record talks with the whole gateway of Hermes v1.0.8 in Telegram: commands of the settings and of plugins, and files
that a message names.

    telegram_talks_oracle.py HERMES tests/gateway/hermes/telegram_talks.json > NEW [NAME...]

Each talk starts the real gateway with the shared `config` and `plugin` of the file, a stand-in for the Bot API and one
for the model server. A step is a text of the person, or
  {"command": "ends"}   the command that waits for the file `end` in the home folder of the user goes on. It also ends when
                        its home is gone: a talk that broke off leaves it behind, in a session of its own
  {"model": "answers"}  the model ends the answer that it holds. It holds each answer to a text in `holds`
  {"send": "goes"}      Telegram confirms the message that it holds. It holds each text in `holds_sends` until then
  {"tap": NAME}         a tap on this button of the last card
The model answers a text with its entry in `answers`, or with "Fine". HOME in a step or an answer is the home folder.
A text in `overflows` is too long for the model, each time. The first time, the model says so after {"model": "answers"}.
`files` of a talk go into the home folder of the user, each as a text or as [text, times]. A long one shows as <NAME>.
Pictures show as their method and their number, and the home folder as HOME. A message that comes without a sound starts
with <silent>.
Each step gets in `expected` what the bot said and what the model got before the next step. `log` has the warnings and
errors of the parts in LOGGERS. A talk with files also gets `saved`: the texts of the person in `state.db`. Two things that
ferrmes does not have yet are left out: the note for the model about the first message ever, and the tip after `/new`. The
script opens no connection to another computer.
"""
import concurrent.futures
import http.server
import json
import os
from pathlib import Path
import re
import signal
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import parse_qs

LOGGERS = ("gateway.run", "gateway.platforms.base", "hermes_cli.plugins")
OWNER = {"id": 42, "is_bot": False, "first_name": "Ada"}
CHAT = {"id": 42, "type": "private", "first_name": "Ada"}
LONG = 1000
QUIET = 4.5  # so long nothing more happens before the next step
SLOW = 20  # so long the first message can take to its first sign: the first turn of Hermes starts slowly
TOO_LONG = "This model's maximum context length is 200000 tokens. However, your messages resulted in 900000 tokens."
FIRST_NOTE = "\n\n[System note: This is the user's very first message ever."
root, source, *names = sys.argv[1:]
root = Path(root).resolve()


class Talk:
    def __init__(self, shared, case):
        self.shared, self.case = shared, case
        self.lock, self.updates, self.number = threading.Lock(), [], 0
        self.said, self.asked, self.card, self.last = [], [], None, time.time()
        self.is_held, self.is_sent = threading.Event(), threading.Event()

    def files(self):
        for name, text in self.case.get("files", {}).items():
            yield name, text if isinstance(text, str) else text[0] * text[1]

    def short(self, text):
        for name, content in self.files():
            if len(content) > LONG:
                text = text.replace(content, f"<{name}>")
        return text

    def saved(self, home):
        database = sqlite3.connect(home / "state.db")
        rows = database.execute("SELECT content FROM messages WHERE role = 'user' ORDER BY id").fetchall()
        database.close()
        return [self.short(text) for text, in rows]

    def update(self, kind, value):
        with self.lock:
            self.number += 1
            if kind == "message":
                value["message_id"] = self.number
            self.updates.append({"update_id": self.number, kind: value})
            self.last = time.time()

    def telegram(self, method, fields):
        if method == "getUpdates":
            end = time.time() + (0.5 if fields.get("timeout", "0") != "0" else 0)
            while True:
                with self.lock:
                    if self.updates:
                        return [self.updates.pop(0)]
                if time.time() >= end:
                    return []
                time.sleep(0.02)
        if method == "getMe":
            return {"id": 123456, "is_bot": True, "first_name": "Example", "username": "ExampleBot"}
        if method == "getChat":
            gifts = ("unlimited_gifts", "limited_gifts", "unique_gifts", "premium_subscription", "gifts_from_channels")
            return {**CHAT, "accent_color_id": 0, "max_reaction_count": 1,
                    "accepted_gift_types": dict.fromkeys(gifts, False)}
        if method == "getWebhookInfo":
            return {"url": "", "has_custom_certificate": False, "pending_update_count": 0}
        if method in ("sendPhoto", "sendMediaGroup"):
            with self.lock:
                count = len(re.findall(r'"type": *"photo"', fields["raw"])) or 1
                is_silent = 'name="disable_notification"' in fields["body"] or "disable_notification" in fields
                self.said.append("<silent> " * is_silent + f"<{method}: {count}>")
                self.last = time.time()
                message = {"message_id": 1000 + len(self.said), "chat": CHAT, "date": int(time.time())}
            return [message] * count if method == "sendMediaGroup" else message
        if method == "sendMessage":
            with self.lock:
                text = re.sub(r"(?s)\n✦ Tip:.*|(?<=\.1:)\d+", lambda found: "PORT" * found[0].isdigit(), fields["text"])
                text = text.replace(re.sub(r"([^a-z0-9/])", r"\\\1", self.folder), "HOME")
                self.said.append("<silent> " * ("disable_notification" in fields) + text)
                self.last = time.time()
                message = {"message_id": 1000 + len(self.said), "chat": CHAT, "date": int(time.time()),
                           "text": fields["text"]}
                if fields.get("reply_markup"):
                    self.card = message, json.loads(fields["reply_markup"])
            if fields["text"] in self.case.get("holds_sends", []):
                self.is_sent.wait(60)
            return message
        return True

    def overflows(self, body):
        text = next(m["content"] for m in reversed(body["messages"]) if m["role"] == "user").split(FIRST_NOTE)[0]
        if text not in self.case.get("overflows", []):
            return False
        with self.lock:
            is_first = text not in self.asked
            self.asked.append(text)
            self.last = time.time()
        if is_first:
            self.is_held.clear()
            self.is_held.wait(120)
        return True

    def model(self, body, write):
        text = next(m["content"] for m in reversed(body["messages"]) if m["role"] == "user")
        with self.lock:
            self.asked.append(self.short(text.split(FIRST_NOTE)[0]))
            self.last = time.time()
        is_held = text.split(FIRST_NOTE)[0] in self.case.get("holds", [])
        answer = self.case.get("answers", {}).get(text.split(FIRST_NOTE)[0], "Fine").replace("HOME", self.folder)
        chunk = {"id": "1", "object": "chat.completion.chunk", "model": "small", "created": 1}
        part = {"index": 0, "delta": {"role": "assistant", "content": "done" if is_held else answer},
                "finish_reason": None}
        write(f"data: {json.dumps({**chunk, 'choices': [part]})}\n\n")
        if is_held:
            self.is_held.clear()
            self.is_held.wait(120)
        part = {"index": 0, "delta": {}, "finish_reason": "stop"}
        write(f"data: {json.dumps({**chunk, 'choices': [part]})}\n\ndata: [DONE]\n\n")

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
                if self.path.startswith("/bot"):
                    return self.do_POST()
                self.answer({}, 404)

            def do_POST(self):
                raw = self.rfile.read(int(self.headers.get("Content-Length") or 0))
                if self.path.startswith("/bot"):
                    is_json = "json" in self.headers.get("Content-Type", "")
                    raw = raw.decode("utf-8", "replace")
                    fields = json.loads(raw) if is_json else {k: v[0] for k, v in parse_qs(raw).items()}
                    fields["raw"], fields["body"] = fields.get("media", raw), raw
                    result = talk.telegram(self.path.rsplit("/", 1)[1].split("?")[0], fields)
                    return self.answer({"ok": True, "result": result})
                if not self.path.endswith("/chat/completions"):  # Hermes looks for the size of a model
                    return self.answer({}, 404)
                body = json.loads(raw)
                if talk.overflows(body):
                    return self.answer({"error": {"message": TOO_LONG, "code": "context_length_exceeded"}}, 413)
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()

                def write(text):
                    try:
                        self.wfile.write(text.encode())
                        self.wfile.flush()
                    except OSError:  # Hermes stopped the turn
                        pass

                talk.model(body, write)

        return Handler

    def do(self, step, folder):
        if isinstance(step, str):
            step = step.replace("HOME", self.folder)
            message = {"from": OWNER, "chat": CHAT, "date": int(time.time()), "text": step}
            if step.startswith("/"):
                message["entities"] = [{"type": "bot_command", "offset": 0, "length": len(step.split()[0])}]
            self.update("message", message)
        elif "command" in step:
            (folder / "end").touch()
        elif "model" in step:
            self.is_held.set()
        elif "send" in step:
            self.is_sent.set()
        else:
            if self.card is None:
                raise ValueError(f"{self.case['name']}: no card before {step}")
            message, keyboard = self.card
            [data] = [button["callback_data"] for row in keyboard["inline_keyboard"] for button in row
                      if step["tap"] in button["text"]]
            self.update("callback_query", {"id": "tap", "from": OWNER, "chat_instance": "1", "data": data,
                                           "message": message})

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
            plugin = home / "plugins/sidecar"
            plugin.mkdir(parents=True)
            (plugin / "plugin.yaml").write_text("name: sidecar\n")
            (plugin / "__init__.py").write_text(self.shared["plugin"])
            (home / "config.yaml").write_text(
                f"_config_version: 60\nmodel: {{default: small, provider: custom, base_url: {base}/v1, api_key: test-key, "
                f"context_length: 200000}}\nplatforms: {{telegram: {{extra: {{base_url: {base}/bot}}}}}}\n"
                "onboarding: {seen: {busy_input_prompt: true, profile_build_offered: true}}\n"
                "auxiliary: {title_generation: {enabled: false}}\n"
                + self.shared["config"] + self.case.get("config", ""))
            for name, text in self.files():
                (folder / name).parent.mkdir(exist_ok=True)
                (folder / name).write_text(text)
            (home / ".env").write_text("TELEGRAM_BOT_TOKEN=123456:made-up-token\nTELEGRAM_ALLOWED_USERS=42\n")
            environment = {
                "PATH": os.environ["PATH"], "HOME": str(folder), "HERMES_HOME": str(home), "TMPDIR": str(folder),
                "HERMES_GATEWAY_LOCK_DIR": str(folder / "locks"), "HERMES_TELEGRAM_DISABLE_FALLBACK_IPS": "1",
                "HERMES_DISABLE_LAZY_INSTALLS": "1", "LANG": "C.UTF-8", "PYTHONHASHSEED": "0"}
            command = [sys.executable, "-B", "-m", "hermes_cli.main", "--profile", "default", "gateway", "run", "--quiet"]
            process = subprocess.Popen(command, cwd=root, env=environment, stdout=subprocess.DEVNULL,
                                       stderr=subprocess.DEVNULL, start_new_session=True)
            log = home / "logs/gateway.log"
            expected = []
            try:
                self.wait(lambda: log.exists() and "✓ telegram connected" in log.read_text(), 120)
                time.sleep(2)
                for step in self.case["steps"]:
                    said, asked = len(self.said), len(self.asked)
                    self.last = time.time()
                    self.do(step, folder)
                    if not expected and not step.startswith("/"):
                        self.wait(lambda: self.said or self.asked or time.time() - self.last > SLOW, 60)
                    self.wait(lambda: time.time() - self.last > QUIET, 60)
                    expected.append({"says": self.said[said:], "model": self.asked[asked:]})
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
            lines = [line[1] for line in lines if line and "Shutdown context" not in line[1]]
            saved = {"saved": self.saved(home)} if "files" in self.case else {}
        given = {k: v for k, v in self.case.items() if k not in ("expected", "log", "saved")}
        return {**given, "expected": expected, "log": lines, **saved}


shared = json.loads(Path(source).read_text())
with concurrent.futures.ThreadPoolExecutor(10) as pool:
    done = pool.map(lambda case: Talk(shared, case).run() if case["name"] in names or not names else case, shared["talks"])
    shared["talks"] = list(done)
print(json.dumps(shared, ensure_ascii=False, indent=1))
