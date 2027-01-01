"""Local, scripted IMAP and SMTP peers for email_oracle.py.

The resulting transcript contains both messages of each exchange. Rust replays
only the server's side, checking every command, DATA byte and teardown. The
addresses, credentials and short-lived TLS certificate all belong to the test.
"""

import asyncio
import base64
import hashlib
import hmac
import io
import os
import re
import socket
import socketserver
import ssl
import threading
from contextlib import contextmanager, redirect_stdout
from pathlib import Path
from unittest.mock import patch

from channel_tls import self_signed

ACCOUNT = "me@example.test"
PASSWORD = "test value"
IMAP = "127.0.0.1"
SMTP = "127.0.0.1"
SENDER = "sender@example.test"
DATE = r"(?m)^Date: \w{3}, \d\d \w{3} \d{4} \d\d:\d\d:\d\d [+-]\d{4}\r$"


def normalize(text):
    text = text.replace(os.environ["HERMES_HOME"], "<HOME>")
    text = re.sub(r"<hermes-[a-f0-9]{12}@", "<hermes-ID@", text)
    text = re.sub(r"={15}\d{19}==", "<BOUNDARY>", text)
    return re.sub(DATE, "Date: DATE\r", text)


def body_answer(text):
    assert re.search(DATE, text), text[:350]
    text = normalize(text)
    if len(text) > 8192:
        return "SHA256 " + hashlib.sha256(text.encode()).hexdigest()
    return text


class Peer(socketserver.BaseRequestHandler):
    def handle(self):
        self.request.settimeout(4)
        if not self.server.scripts:
            self.server.errors.append(AssertionError("unexpected extra connection"))
            return
        self.script = self.server.scripts.pop(0)
        self.transcript = []
        self.server.captures.append(self.transcript)
        self.tag = ""
        self.reader = self.request.makefile("rb")
        self.connection = self.request
        try:
            if self.server.security == "tls":
                self.upgrade()
            if self.server.protocol == "imap":
                self.imap()
            else:
                self.smtp()
        except ssl.SSLError as error:
            if (self.script.get("reject_certificate") and self.transcript and
                    self.transcript[-1] == ["<TLS>", ""]):
                self.transcript[-1][1] = error.reason
            else:
                self.server.errors.append(error)
        except Exception as error:
            self.server.errors.append(error)
        finally:
            self.reader.close()
            self.connection.close()

    def upgrade(self):
        self.transcript.append(["<TLS>", ""])
        self.reader.close()
        self.connection = self.server.context.wrap_socket(self.request, server_side=True)
        assert not self.script.get("reject_certificate"), "unexpectedly accepted a certificate"
        self.reader = self.connection.makefile("rb")

    def reply(self, command, response):
        response = response + "\r\n" if response else ""
        self.transcript.append([command, response])
        wire = response.replace("<TAG>", self.tag).replace("<OVERSIZE>", "A" * 65537)
        wire = wire.replace("<UIDS>", " ".join(map(str, range(1, 2002))))
        if wire:
            self.connection.sendall(wire.encode())

    def line(self):
        return self.reader.readline().decode("ascii").removesuffix("\r\n")

    def imap(self):
        script = self.script
        self.reply("", script.get("greeting", "* OK test server"))
        mode = script.get("id", "absent")
        capabilities = iter(script.get("capabilities", ()))
        while line := self.line():
            self.tag, command = line.split(" ", 1)
            ok = "<TAG> OK done"
            if command == "CAPABILITY":
                caps = "IMAP4rev1" + (" ID" if mode != "absent" else "")
                if self.server.security == "starttls" and not script.get("unsupported"):
                    caps += " STARTTLS"
                caps = next(capabilities, caps)
                if script.get("empty_capability"):
                    self.reply(command, ok)
                else:
                    self.reply(command, f"* CAPABILITY {caps}\r\n{ok}")
            elif command == "STARTTLS":
                response = script.get("starttls", "OK done")
                self.reply(command, "<TAG> " + response)
                if response.startswith("OK "):
                    self.upgrade()
            elif command.startswith("LOGIN "):
                assert command == f'LOGIN {self.server.account} "{PASSWORD}"'
                prefix = script.get("before_login_reply", "")
                self.reply("LOGIN <ACCOUNT> <PASSWORD>", prefix + "<TAG> " + script.get("login", "OK done"))
            elif command.startswith("ID "):
                assert mode != "absent"
                self.reply(command, "<TAG> BAD ID rejected" if mode == "reject" else f"{script.get('id_reply', '* ID NIL')}\r\n{ok}")
            elif command == "SELECT INBOX":
                self.reply(command, f"* 0 EXISTS\r\n{ok}")
            elif command.startswith("UID SEARCH "):
                uids = script.get("uids", " ".join(script.get("messages", {})))
                results = "* SEARCH" + (" " + uids if uids else "")
                self.reply(command, f"{results}\r\n{ok}" if not script.get("search_error") else "<TAG> BAD search failed")
            elif command.startswith("UID FETCH "):
                uid = command.split()[2]
                message = script["messages"][uid]
                header = "BODY.PEEK" in command
                failure = message.get("header_status" if header else "status")
                if failure:
                    self.reply(command, "<TAG> " + failure)
                    continue
                if message.get("malformed") == ("headers" if header else "body"):
                    self.reply(command, f"* 1 FETCH (UID {uid})\r\n{ok}")
                    continue
                if header:
                    payload = message.get("headers", message.get("mail", "").split("\r\n\r\n")[0] + "\r\n\r\n")
                    field = command[command.index("["):command.index("]") + 1]
                    label = "BODY" + field + "<0>"
                else:
                    payload = message["mail"]
                    label = "RFC822"
                gap = script.get("gap", " ")
                length = 65537 if payload == "<OVERSIZE>" else len(payload.encode())
                self.reply(command, f"* 1 FETCH (UID {uid}{gap}{label}{gap}{{{length}}}\r\n{payload})\r\n{ok}")
            elif command.startswith("UID STORE "):
                self.reply(command, ok if not script.get("store_error") else "<TAG> NO store failed")
            elif command == "LOGOUT":
                self.reply(command, "" if script.get("broken_logout") else f"* BYE logout\r\n{ok}")
                return
            else:
                raise ValueError(f"unknown IMAP command {command.split()[0]}")

    def smtp(self):
        self.reply("", "220 test server")
        script = self.script
        account = self.server.account
        recipients = iter(script.get("recipients", ()))
        while line := self.line():
            if line.lower().startswith("ehlo "):
                if script.get("refuse_ehlo"):
                    self.reply(line, "500 Use HELO")
                    continue
                tls = self.server.security == "starttls" and not script.get("unsupported")
                extensions = "250-STARTTLS\r\n" if tls else ""
                auth = script.get("auth", "PLAIN")
                if auth:
                    extensions += f"250-AUTH {auth}\r\n"
                command = line if script.get("literal_hello") else "ehlo <CLIENT>"
                self.reply(command, "250-mail.test\r\n" + extensions + "250 SIZE 1000000")
            elif line.lower().startswith("helo "):
                self.reply(line, "250 Hello")
            elif line == "STARTTLS":
                self.reply(line, "220 begin TLS")
                self.upgrade()
            elif line.startswith("AUTH "):
                method = line.split()[1]
                if method == "PLAIN":
                    assert base64.b64decode(line.split()[2]) == f"\0{account}\0{PASSWORD}".encode()
                    label = "AUTH PLAIN <CREDENTIALS>"
                elif method == "LOGIN":
                    assert base64.b64decode(line.split()[2]).decode() == account
                    self.reply("AUTH LOGIN <ACCOUNT>", "334 UGFzc3dvcmQ6")
                    assert base64.b64decode(self.line()).decode() == PASSWORD
                    label = "<PASSWORD>"
                else:
                    assert method == "CRAM-MD5"
                    challenge = b"synthetic nonce"
                    self.reply(line, "334 " + base64.b64encode(challenge).decode())
                    signature = hmac.new(PASSWORD.encode(), challenge, hashlib.md5).hexdigest()
                    assert base64.b64decode(self.line()).decode() == f"{account} {signature}"
                    label = "<CHALLENGE RESPONSE>"
                self.reply(label, script.get(method, script.get("login", "235 authenticated")))
            elif line.lower().startswith("mail from:"):
                self.reply(line, script.get("from", "250 sender ok"))
            elif line.lower().startswith("rcpt to:"):
                self.reply(line, next(recipients, script.get("rcpt", "250 recipient ok")))
            elif line == "data":
                self.reply(line, "354 go ahead")
                chunks = []
                while (chunk := self.reader.readline()) != b".\r\n":
                    assert chunk
                    chunks.append(chunk)
                self.reply(body_answer(b"".join(chunks).decode()), script.get("data", "250 delivered"))
            elif line == "rset":
                self.reply(line, "250 reset")
            elif line == "quit":
                self.reply(line, "" if script.get("broken_quit") else "221 goodbye")
                return
            else:
                raise ValueError("unexpected SMTP command " + line.split(" ", 1)[0][:5])


@contextmanager
def peer(protocol, step, env, context):
    with socketserver.TCPServer(("127.0.0.1", 0), Peer) as server:
        server.errors, server.captures = [], []
        server.scripts = list(step.get(protocol, []))
        server.account = env["EMAIL_ADDRESS"]
        server.protocol = protocol
        server.context = context
        server.security = env[f"EMAIL_{protocol.upper()}_SECURITY"]
        thread = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.005})
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()
            if server.errors:
                raise server.errors[0]
            if server.scripts:
                raise RuntimeError(f"missing {protocol} connections for {step.get('do')}: {len(server.scripts)}")


def fatal(adapter, port):
    return {
        "code": adapter.fatal_error_code,
        "text": adapter.fatal_error_message.replace(f":{port} ", ":PORT "),
        "retry": adapter.fatal_error_retryable,
    }


@contextmanager
def local_identity(client):
    """Give socket.getfqdn and smtplib the same synthetic local resolver."""
    host = client.get("host", "peer.test")

    def reverse(name):
        assert name == host
        if names := client.get("reverse"):
            return names[0], names[1:], [client.get("ipv4", "127.0.0.1")]
        raise socket.herror("no local reverse record")

    def ipv4(name):
        assert name == host
        if address := client.get("ipv4"):
            return address
        raise socket.gaierror("no local IPv4 record")

    with (patch.object(socket, "gethostname", lambda: host),
          patch.object(socket, "gethostbyaddr", reverse),
          patch.object(socket, "gethostbyname", ipv4)):
        yield


async def operation(module, adapter, step):
    action = step["do"]
    if action == "connect":
        # Run exactly the requested checks. Scheduling and task cancellation
        # are exercised separately through Rust's public channel interface.
        async def parked():
            await asyncio.Event().wait()

        adapter._poll_loop = parked
        if await adapter.connect(is_reconnect=step.get("reconnect", False)):
            await adapter.disconnect()
            return True
        return fatal(adapter, adapter._imap_port)
    if action == "check":
        await adapter._check_inbox()
        return None
    to = step.get("to", SENDER)
    text = step.get("text", "") * step.get("repeat", 1)
    reply = step.get("reply")
    if action == "standalone":
        outcome = await module._standalone_send(adapter.config, to, text)
        if outcome.get("success"):
            return True
        return outcome["error"]
    if action == "send":
        sent = await adapter.send(to, text, reply)
    elif action == "document":
        path = step["path"].replace("<HOME>", os.environ["HERMES_HOME"])
        sent = await adapter.send_document(to, path, text, step.get("name"), reply)
    elif action == "image":
        sent = await adapter.send_image(to, step["url"], text, reply)
    elif action == "images":
        images = [(url.replace("<HOME>", os.environ["HERMES_HOME"]), caption) for url, caption in step["images"]]
        sent = await adapter.send_multiple_images(to, images)
    else:
        raise ValueError(action)
    return {"ok": sent.success, "id": normalize(sent.message_id or ""), "error": normalize(sent.error or "")}


async def scenario(module, case, log, context, event_answer):
    from gateway.config import PlatformConfig

    env = {"EMAIL_ADDRESS": ACCOUNT, "EMAIL_PASSWORD": PASSWORD, "EMAIL_IMAP_HOST": IMAP,
           "EMAIL_SMTP_HOST": SMTP, "EMAIL_IMAP_SECURITY": "plain", "EMAIL_SMTP_SECURITY": "plain",
           "EMAIL_AUTHSERV_ID": "mx.test", "EMAIL_ALLOWED_USERS": SENDER, **case.get("env", {})}
    module.EmailAdapter._seen_uids_snapshot.clear()
    module.EmailAdapter._smtp_auth_streak.clear()
    module.EmailAdapter._missing_pin_warned.clear()
    config = PlatformConfig(enabled=True, extra=case.get("extra", {}))
    results, events = [], []
    adapter = None

    async def record(event):
        events.append(event_answer(event))

    def failed(channel):
        events.append({"fatal": fatal(channel, channel._imap_port)})

    for step in case["steps"]:
        env.update(step.get("env", {}))
        with peer("imap", step, env, context) as imap, peer("smtp", step, env, context) as smtp:
            env["EMAIL_IMAP_PORT"] = str(imap.server_address[1])
            env["EMAIL_SMTP_PORT"] = str(smtp.server_address[1])
            os.environ.update(env)
            if adapter is None or step.get("new"):
                adapter = module.EmailAdapter(config)
                adapter.handle_message = record
                adapter.set_fatal_error_handler(failed)
            adapter._imap_port = int(env["EMAIL_IMAP_PORT"])
            adapter._smtp_port = int(env["EMAIL_SMTP_PORT"])
            events.clear()
            log.take()
            with local_identity(step.get("client", {})), redirect_stdout(io.StringIO()):
                result = await operation(module, adapter, step)
        results.append({"result": result, "events": list(events), "log": [normalize(s) for s in log.take()],
                        "imap": imap.captures, "smtp": smtp.captures})
    return results


async def capture(module, cases, log, event_answer):
    root = Path(os.environ["HERMES_HOME"])
    for name, content in cases["files"].items():
        (root / name).write_bytes(bytes.fromhex(content))
    context = self_signed(root / "peer.pem")
    previous = os.environ.copy()
    result = {}
    for case in cases["wire"]:
        try:
            if case.get("trust_peer"):
                os.environ["SSL_CERT_FILE"] = str(root / "peer.pem")
            result[case["name"]] = await scenario(module, case, log, context, event_answer)
        finally:
            os.environ.clear()
            os.environ.update(previous)
    return result
