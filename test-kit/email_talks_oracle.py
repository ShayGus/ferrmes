"""Record conversations by email with the whole gateway of Hermes v1.0.8.

    email_talks_oracle.py HERMES tests/gateway/hermes/email_talks.json > NEW [NAME...]

Each talk starts the real gateway with a stand-in for the IMAP server, one for the SMTP server and one for the model
server. `config` is more of `config.yaml`, `env` more of `.env`, and a variable with the value null is not there.
`files` go into the home folder of the user, as hexadecimal digits. A step is a letter to the agent as the mail server keeps it, or
  {"model": "answers"}  the model ends the answer that it holds. It holds each answer to a text in `holds`, and of an
                        answer to a text in `grows` only the end
  {"waits": SECONDS}    nothing comes for so long
  {"stop": true}        the gateway gets the signal to stop, and ends
  {"start": true}       it starts again
  {"env": {...}}        these variables change in `.env`
  {"mail": "goes"}      the IMAP server closes each connection, until {"mail": "returns"}
A step with "until" also waits until the log has this text once more.
The model answers a text that ends with a key of `answers` with its entry, or with "Fine". An entry is a text, or
{"calls": [[TOOL, ARGUMENTS], ...], "then": TEXT} for calls and the answer after them. With "says", it has a text in front
of the calls too. {"refused": STATUS} is no answer but an HTTP status. HOME is the home folder.
With `streaming` for email, Hermes can send an answer of four characters or more before its end, as the time falls. So an
answer that is not held is shorter there.
Each step gets in `expected` the letters of the agent and what the model got before the next step: how many
messages, and the last text of the person. `log` has the
warnings and errors of the parts in LOGGERS, `state` is the state of email at the end, and `hint` is the line about email
in the instructions of the model. With `shows_rows`, `rows` has what state.db has at the end, by the queries in
tests/gateway/hermes/rows_of_a_talk.json. They leave out the messages `session_meta`, and the number of a message in
`transcript_mark`, which counts these messages too. Random parts of a name are zeros. What is left
out is the same as in telegram_talks_oracle.py. The script opens no connection to another computer.
sms_talks_oracle.py uses `Talk` and `record` for SMS, and webhook_talks_oracle.py both for webhooks.
"""
import concurrent.futures
import contextlib
import email
import email.policy
import http.server
import io
import json
import os
from pathlib import Path
import re
import signal
import socketserver
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time

LOGGERS = ("gateway.run", "gateway.platforms.base", "gateway.platform_registry", "gateway.run_platform_reconcile")
ADDRESS, PASSWORD = "agent@example.test", "made-up-password"
QUIET = 4.5  # so long nothing more happens before the next step
SLOW = 25  # so long the first letter can take to its first sign: the first turn of Hermes starts slowly
FIRST_NOTE = "\n\n[System note: This is the user's very first message ever."
SHOWN = ("From", "To", "Cc", "Subject", "Message-ID", "In-Reply-To", "References", "Auto-Submitted")
ROWS = json.loads((Path(__file__).parents[1] / "tests/gateway/hermes/rows_of_a_talk.json").read_text())
RANDOM = (r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?)|\b(?:\d{8}_\d{6}_[0-9a-f]{8}|[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}"
          r"|[0-9a-f]{64}|[0-9a-f]{32})\b")  # a time, or the name of a chat or of something else
root, source, *names = sys.argv[1:]
root = Path(root).resolve()


class Talk:
    app, sent_name, levels, parts = "email", "letters", "WARNING|ERROR", ()

    def __init__(self, case):
        self.case, self.lock = case, threading.Lock()
        self.inbox, self.seen, self.sent, self.asked, self.last = [], set(), [], [], time.time()
        self.is_held, self.is_waiting, self.hint, self.folder = threading.Event(), False, None, ""
        self.is_away, self.start, self.process, self.variables = False, None, None, {}

    def note(self, kept, value):
        with self.lock:
            kept.append(value)
            self.last = time.time()

    def clean(self, text):
        text = re.sub(r"(?s)\n✦ Tip:.*", "", text.replace(self.folder, "HOME"))
        text = re.sub(r"(?<=(?:127\.0\.0\.1|localhost):)\d+", "PORT", text)
        text = re.sub(rf"(pairing code: `?|approve {self.app} )[A-Z2-9]{{8}}", r"\1CODE", text)
        text = re.sub(r"(?<=native-inputs/)[0-9a-f]{64}", "0" * 64, text)
        text = re.sub(r"(?<=sender h:)[0-9a-f]{10}", "0" * 10, text)
        return re.sub(r"(hermes-|doc_|img_|image_|audio_|video_)[0-9a-f]{12}", r"\g<1>000000000000", text)

    def rows(self):
        """What state.db has of this talk. A value that is NULL is left out, and each random name gets a number."""
        with contextlib.closing(sqlite3.connect(Path(self.folder, "home/state.db"), timeout=20)) as db:
            db.row_factory = sqlite3.Row
            clean = lambda value: self.clean(value) if isinstance(value, str) else value
            found = {table: [{name: clean(row[name]) for name in row.keys() if row[name] is not None}
                             for row in db.execute(query)] for table, query in ROWS.items()}
        known = {}
        named = lambda found: "TIME" if found[1] else known.setdefault(found[0], f"RANDOM{len(known) + 1}")
        return json.loads(re.sub(RANDOM, named, json.dumps(found, ensure_ascii=False)))

    def letter(self, to, raw):
        mail = email.message_from_bytes(raw, policy=email.policy.compat32)
        parts = []
        for part in mail.walk():
            if part.is_multipart():
                continue
            content = part.get_payload(decode=True)
            is_text = part.get_content_maintype() == "text" and not part.get_filename()
            content = self.clean(content.decode(part.get_content_charset() or "ascii")) if is_text else content.hex()
            parts.append([part.get_content_type(), part.get_filename(), content])
        heads = {name: self.clean(" ".join(mail[name].split())) for name in SHOWN if mail[name] is not None}
        return {"to": to, "heads": heads, "parts": parts}

    def imap(self, line):
        """The answer to a command, without the last line."""
        word, _, rest = line.partition(" ")
        word = word.upper()
        with self.lock:
            inbox = list(self.inbox)
        if word == "CAPABILITY":
            return b"* CAPABILITY IMAP4rev1\r\n"
        if word == "SELECT":
            return f"* {len(inbox)} EXISTS\r\n".encode()
        if word == "LOGOUT":
            return b"* BYE\r\n"
        if word != "UID":
            return b""
        what, _, rest = rest.partition(" ")
        what = what.upper()
        if what == "SEARCH":
            uids = [str(uid) for uid in range(1, len(inbox) + 1) if "UNSEEN" not in rest or uid not in self.seen]
            return f"* SEARCH {' '.join(uids)}\r\n".encode()
        uid = int(rest.split(" ")[0])
        if what == "FETCH":
            raw = inbox[uid - 1]
            if "HEADER" in rest:
                raw, name = raw.split(b"\r\n\r\n")[0] + b"\r\n\r\n", "BODY[HEADER.FIELDS (FROM)]<0>"
            else:
                name = "RFC822"
                self.seen.add(uid)
            return f"* {uid} FETCH (UID {uid} {name} {{{len(raw)}}}\r\n".encode() + raw + b")\r\n"
        self.seen.add(uid)
        return b""

    def mailbox(talk):
        class Handler(socketserver.StreamRequestHandler):
            def handle(self):
                if talk.is_away:
                    return
                self.wfile.write(b"* OK ready\r\n")
                while line := self.rfile.readline().decode().rstrip("\r\n"):
                    tag, _, command = line.partition(" ")
                    is_wrong = command.upper().startswith("LOGIN") and talk.case.get("refuses")
                    answer = b"" if is_wrong else talk.imap(command)
                    status = "NO [AUTHENTICATIONFAILED] Invalid credentials" if is_wrong else "OK done"
                    self.wfile.write(answer + f"{tag} {status}\r\n".encode())
                    if command.upper() == "LOGOUT":
                        return

        return Handler

    def post_office(talk):
        class Handler(socketserver.StreamRequestHandler):
            def handle(self):
                self.wfile.write(b"220 ready\r\n")
                to = []
                while line := self.rfile.readline().decode().rstrip("\r\n"):
                    word = line.split(" ")[0].split(":")[0].upper()
                    answer = "250 done"
                    if word == "EHLO":
                        answer = "250-here\r\n250 AUTH PLAIN"
                    elif word == "AUTH":
                        answer = "235 welcome"
                    elif word == "MAIL":
                        to = []
                    elif word == "RCPT":
                        to.append(line.split("<")[1].split(">")[0])
                    elif word == "DATA":
                        self.wfile.write(b"354 go on\r\n")
                        rows = []
                        while (row := self.rfile.readline()) != b".\r\n":
                            rows.append(row[1:] if row.startswith(b".") else row)
                        talk.note(talk.sent, talk.letter(to, b"".join(rows)))
                    elif word == "QUIT":
                        answer = "221 bye"
                    self.wfile.write(answer.encode() + b"\r\n")
                    if word == "QUIT":
                        return

        return Handler

    def model(self, body, write, refuse):
        chat = [m for m in body["messages"] if m["role"] != "system"]
        instructions = next(m["content"] for m in body["messages"] if m["role"] == "system")
        hints = [line for line in instructions.splitlines() if line.startswith("You are communicating via")]
        self.hint = hints[0] if hints else None
        text = lambda message: message["content"] if isinstance(message["content"], str) else json.dumps(message["content"])
        last = text(next(m for m in reversed(chat) if m["role"] == "user")).split(FIRST_NOTE)[0]
        found = next((answer for end, answer in self.case.get("answers", {}).items() if last.endswith(end)), "Fine")
        self.note(self.asked, [len(chat), self.clean(last)])
        if "refused" in found:
            return refuse(found["refused"])
        has_result = chat[-1]["role"] == "tool"
        calls = [] if isinstance(found, str) or has_result else found["calls"]
        answer = found if isinstance(found, str) else found["then"] if has_result else found.get("says", "")
        waits = lambda kind: not has_result and any(last.endswith(end) for end in self.case.get(kind, []))
        chunk = {"id": "1", "object": "chat.completion.chunk", "model": "small", "created": 1}
        delta = {"role": "assistant", "content": answer.replace("HOME", self.folder)}
        if calls:
            delta["tool_calls"] = [
                {"index": place, "id": f"call_{place}", "type": "function",
                 "function": {"name": name, "arguments": json.dumps(arguments).replace("HOME", self.folder)}}
                for place, (name, arguments) in enumerate(calls)]
        text = f"data: {json.dumps({**chunk, 'choices': [{'index': 0, 'delta': delta, 'finish_reason': None}]})}\n\n"
        if waits("holds") or waits("grows"):
            self.is_held.clear()
            write(": wait\n\n" if waits("holds") else text)
            self.is_waiting = True
            self.is_held.wait(120)
            self.is_waiting = False
        if not waits("grows"):
            write(text)
        end = {"index": 0, "delta": {}, "finish_reason": "tool_calls" if calls else "stop"}
        write(f"data: {json.dumps({**chunk, 'choices': [end]})}\n\ndata: [DONE]\n\n")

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
                body = json.loads(raw)
                if body["messages"][0]["role"] != "system":  # a question about a picture, which ferrmes does not ask yet
                    return self.send_error(400)
                begins = iter([True])

                def write(text):
                    if next(begins, False):
                        self.send_response(200)
                        self.send_header("Content-Type", "text/event-stream")
                        self.end_headers()
                    try:
                        self.wfile.write(text.encode())
                        self.wfile.flush()
                    except OSError:  # Hermes stopped the turn
                        pass

                def refuse(status):
                    answer = json.dumps({"error": {"message": "The key is wrong"}}).encode()
                    self.send_response(status)
                    self.send_header("Retry-After", "0.05")
                    self.send_header("Content-Length", str(len(answer)))
                    self.end_headers()
                    self.wfile.write(answer)

                talk.model(body, write, refuse)

        return Handler

    def wait(self, check, seconds):
        end = time.time() + seconds
        while not check():
            if time.time() > end:
                log = Path(self.folder, "home/logs/gateway.log")
                raise TimeoutError(f"{self.case['name']}\n{log.read_text() if log.exists() else ''}")
            time.sleep(0.05)

    def serve(self, kind, handler):
        kind.allow_reuse_address = kind.daemon_threads = True
        server = kind(("127.0.0.1", 0), handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        return server

    def servers(self):
        """Starts the stand-ins for the servers of the app. Gives them, the variables of `.env` and those of the process."""
        mailbox = self.serve(socketserver.ThreadingTCPServer, self.mailbox())
        office = self.serve(socketserver.ThreadingTCPServer, self.post_office())
        return [mailbox, office], {
            "EMAIL_ADDRESS": ADDRESS, "EMAIL_PASSWORD": PASSWORD, "EMAIL_IMAP_HOST": "127.0.0.1",
            "EMAIL_SMTP_HOST": "127.0.0.1", "EMAIL_IMAP_PORT": mailbox.server_address[1],
            "EMAIL_SMTP_PORT": office.server_address[1], "EMAIL_IMAP_SECURITY": "plain",
            "EMAIL_SMTP_SECURITY": "plain", "EMAIL_POLL_INTERVAL": 1, "EMAIL_AUTHSERV_ID": "mx.example.test",
            "EMAIL_ALLOWED_USERS": "ann@example.test"}, {}

    def give(self, step):
        """Brings a message to the agent. Says whether the step is one."""
        if isinstance(step, str):
            self.note(self.inbox, step.replace("\n", "\r\n").encode())
        return isinstance(step, str)

    def loggers(self):
        return [*LOGGERS, *self.parts, f"plugins.platforms.{self.app}.adapter", f"hermes_plugins.platforms__{self.app}.adapter"]

    def more(self, home):
        """What a step shows beside the messages and the questions to the model."""
        return {}

    def write_variables(self, others):
        self.variables |= others
        lines = (f"{name}={value}\n" for name, value in self.variables.items() if value is not None)
        Path(self.folder, "home/.env").write_text("".join(lines))

    def do(self, step):
        log = Path(self.folder, "home/logs/gateway.log")
        before = log.read_text()
        if self.give(step):
            return
        if "model" in step:
            self.is_held.set()
        elif "waits" in step:
            time.sleep(step["waits"])
        elif "env" in step:
            self.write_variables(step["env"])
        elif "mail" in step:
            self.is_away = step["mail"] == "goes"
        elif "start" in step:
            self.process = self.start()
        elif "stop" in step:
            with contextlib.suppress(ProcessLookupError):  # An earlier signal can have ended it already.
                os.killpg(self.process.pid, signal.SIGTERM)
            self.process.wait(60)
        if "until" in step:
            self.wait(lambda: step["until"] in log.read_text()[len(before):], 90)
        self.last = time.time()

    def run(self):
        brain = self.serve(http.server.ThreadingHTTPServer, self.brain())
        with tempfile.TemporaryDirectory() as folder:
            self.folder = folder
            folder = Path(folder)
            home = folder / "home"
            home.mkdir()
            servers, self.variables, more = self.servers()
            (home / "config.yaml").write_text(
                f"_config_version: 60\nmodel: {{default: small, provider: custom, api_key: test-key, context_length: 200000, "
                f"base_url: 'http://127.0.0.1:{brain.server_port}/v1'}}\n"
                "onboarding: {seen: {busy_input_prompt: true, profile_build_offered: true}}\n"
                "auxiliary: {title_generation: {enabled: false}}\n" + self.case.get("config", ""))
            for name, content in self.case.get("files", {}).items():
                (folder / name).parent.mkdir(parents=True, exist_ok=True)
                (folder / name).write_bytes(bytes.fromhex(content))
            self.write_variables(self.case.get("env", {}))
            environment = {
                "PATH": os.environ["PATH"], "HOME": str(folder), "HERMES_HOME": str(home), "TMPDIR": str(folder),
                "HERMES_GATEWAY_LOCK_DIR": str(folder / "locks"), "HERMES_DISABLE_LAZY_INSTALLS": "1", "LANG": "C.UTF-8",
                "PYTHONHASHSEED": "0", "TZ": "UTC", **more}
            command = [sys.executable, "-B", "-m", "hermes_cli.main", "--profile", "default", "gateway", "run", "--quiet"]
            self.start = lambda: subprocess.Popen(command, cwd=root, env=environment, stdout=subprocess.DEVNULL,
                                                  stderr=subprocess.DEVNULL, start_new_session=True)
            self.process = self.start()
            log, expected = home / "logs/gateway.log", []
            try:
                is_on = self.case.get("log_of_start", f"✓ {self.app} connected")
                self.wait(lambda: log.exists() and is_on in log.read_text(), 60)
                time.sleep(2)
                for step in self.case["steps"]:
                    sent, asked = len(self.sent), len(self.asked)
                    self.last = time.time()
                    self.do(step)
                    if not self.asked and "waits" not in step:
                        is_new = lambda: len(self.sent) > sent or self.asked  # noqa: E731
                        self.wait(lambda: is_new() or time.time() - self.last > SLOW, 60)
                    self.wait(lambda: time.time() - self.last > QUIET, 90)
                    expected.append({self.sent_name: self.sent[sent:], "model": self.asked[asked:], **self.more(home)})
                state = json.loads((home / "gateway_state.json").read_text())["platforms"].get(self.app) or {}
                rows = {"rows": self.rows()} if self.case.get("shows_rows") else {}
            finally:
                if self.process.poll() is None:
                    os.killpg(self.process.pid, signal.SIGTERM)
                try:
                    self.process.wait(30)
                except subprocess.TimeoutExpired:
                    os.killpg(self.process.pid, signal.SIGKILL)
                    self.process.wait()
                for server in (*servers, brain):
                    server.shutdown()
            kept = re.compile(rf"\S+ \S+ ((?:{self.levels}) (?:{'|'.join(map(re.escape, self.loggers()))}): .*)")
            log = home / ("logs/gateway.log" if "INFO" in self.levels else "logs/errors.log")
            lines = (kept.fullmatch(line) for line in log.read_text().splitlines())
            lines = [self.clean(line[1]) for line in lines if line and "Shutdown context" not in line[1]]
        given = {k: v for k, v in self.case.items() if k not in ("expected", "log", "state", "hint", "rows", "typing")}
        state = [state.get(name) and self.clean(state[name]) for name in ("state", "error_code", "error_message")]
        return {**given, "expected": expected, "log": lines, "state": state, "hint": self.hint, **rows}


def record(kind):
    cases = json.loads(Path(source).read_text())
    with concurrent.futures.ThreadPoolExecutor(12) as pool:
        wanted = lambda case: not names or case["name"] in names
        done = pool.map(lambda case: kind(case).run() if wanted(case) else case, cases)
        print("[\n" + ",\n".join(json.dumps(case, ensure_ascii=False) for case in done) + "\n]")


if __name__ == "__main__":
    record(Talk)
