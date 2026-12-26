"""Record the Email adapter's answers in Hermes Agent v1.0.8.

Run with the Python of the test kit, e.g. from the root:
    test-kit/venv/bin/python -B test-kit/email_oracle.py test-kit/hermes crates/channels/hermes/email_cases.json

Each run has an empty home with a fixed synthetic log salt. No connection may leave loopback.
"""

import asyncio
import email
import json
import logging
import os
import re
import socket
import sys
import tempfile
from contextlib import contextmanager, redirect_stdout
from ipaddress import ip_address
from pathlib import Path

LOG = "hermes_plugins.platforms__email.adapter"
MAILBOX = "me@example.test"


def stay_local():
    resolve = socket.getaddrinfo

    def local(host, *args, **kwargs):
        if host == "one.test":
            # Keep the requested TLS name while resolving only to the peer.
            host = "127.0.0.1"
        if host not in ("localhost", "127.0.0.1", "::1", None):
            raise socket.gaierror(socket.EAI_NONAME, "Name or service not known")
        return resolve(host, *args, **kwargs)

    def guard(event, args):
        if event == "socket.connect" and args[0].family in (socket.AF_INET, socket.AF_INET6):
            if not ip_address(args[1][0]).is_loopback:
                raise PermissionError("non-loopback connection")

    socket.getaddrinfo = local
    sys.addaudithook(guard)


class Log(logging.Handler):
    def __init__(self):
        super().__init__()
        self.lines = []

    def emit(self, record):
        if record.name in (LOG, "gateway.platforms.base"):
            self.lines.append(f"{record.levelname} {record.name}: {record.getMessage()}")

    def take(self):
        lines, self.lines = self.lines, []
        return lines


@contextmanager
def mailbox(module, case):
    from gateway.config import PlatformConfig

    previous = os.environ.copy()
    os.environ.update(case.get("env", {}))
    try:
        yield module.EmailAdapter(PlatformConfig(enabled=True, extra=case.get("extra", {})))
    finally:
        os.environ.clear()
        os.environ.update(previous)


def settings_answer(module, case, log):
    with mailbox(module, case) as adapter:
        names = ("address imap_host imap_port imap_security imap_tls_verify smtp_host smtp_port smtp_security "
                 "smtp_tls_verify poll_interval require_authenticated_sender authserv_id skip_attachments").split()
        # Check preservation of a password (including spaces) without writing one to the answers.
        assert adapter._password == case.get("env", {}).get("EMAIL_PASSWORD", "")
        return {key: getattr(adapter, "_" + key) for key in names} | {
            "requirements": module.check_email_requirements(), "allow_all": adapter._allow_all_senders(),
            "answer_unknown": adapter._answers_unknown_senders(), "log": log.take(),
        }


def authenticated(module, sender, headers, pin):
    msg = email.message.Message()
    for header in headers:
        msg["Authentication-Results"] = header
    return module._verify_sender_authentication(msg, sender, authserv_id=pin)


def policy_answer(module, case, log):
    with mailbox(module, case) as adapter:
        log.take()
        seen = []
        def authorized(user, kind, chat):
            seen.append([user, kind, chat])
            return case["decision"]

        adapter.set_authorization_check(authorized)
        data = {"auth_reason": case["auth"], "sender_authenticated": case["auth"] == "dmarc=pass"}
        return {"accepted": adapter._sender_accepted(case["sender"], data), "asked": seen, "log": log.take()}


def cached(path):
    file = Path(path)
    name = re.sub(r"_[0-9a-f]{12}(?=[._])", "_RANDOM", file.name)
    return {"path": str(file.parent.relative_to(os.environ["HERMES_HOME"]) / name), "hex": file.read_bytes().hex()}


def event_answer(event):
    source = event.source
    assert event.raw_message is None
    return {
        "text": event.text, "kind": event.message_type.value, "message_id": event.message_id,
        "chat": source.chat_id, "chat_kind": source.chat_type, "chat_name": source.chat_name,
        "sender": source.user_id, "name": source.user_name, "bot": source.is_bot,
        "source_id": source.message_id, "reply_to": event.reply_to_message_id,
        "attachments": [cached(path) | {"type": mime} for path, mime in zip(event.media_urls, event.media_types, strict=True)],
    }


async def message_answer(module, case, log):
    raw = bytes.fromhex(case["hex"]) if "hex" in case else case["mail"].encode()
    config = {"env": {"EMAIL_ALLOW_ALL_USERS": "true", "EMAIL_AUTHSERV_ID": "mx.test"},
              "extra": {"skip_attachments": case.get("skip", False)}}
    with mailbox(module, config) as adapter:
        captured = []

        async def record(event):
            captured.append(event_answer(event))

        log.take()
        adapter.handle_message = record
        data = adapter._parse_fetched_message(b"7", raw)
        parsed, chat = None, None
        if data:
            parsed = {key: data[key] for key in ("sender_addr", "sender_name", "subject", "message_id", "in_reply_to",
                                                 "sender_authenticated", "auth_reason", "body")}
            await adapter._dispatch_message(data)
            chat = await adapter.get_chat_info(data["sender_addr"])
        return {"parsed": parsed, "events": captured, "chat": chat, "log": log.take()}


async def helpers(module, cases, log):
    settings = [settings_answer(module, case, log) for case in cases["settings"]]
    os.environ["EMAIL_ADDRESS"] = MAILBOX
    return {
        "settings": settings,
        "identity": [module._extract_email_address(value) for value in cases["identity"]],
        "authentication": [authenticated(module, *values) for values in cases["authentication"]],
        "decode": [module._safe_decode(bytes.fromhex(data), charset) for data, charset in cases["decode"]],
        "header": [module._decode_header_value(value) for value in cases["header"]],
        "policy": [policy_answer(module, case, log) for case in cases["policy"]],
        "messages": [await message_answer(module, case, log) for case in cases["messages"]],
    }


def main():
    root, source = sys.argv[1:]
    serve = source == "serve"
    cases = None if serve else json.loads(Path(source).read_text())
    sys.path.insert(0, str(Path(root).resolve()))
    stay_local()
    output_stream = sys.stdout
    # The live comparison helper terminates the child after the last input.
    # Keep its temporary files under the isolated parent-owned test home.
    parent = os.environ.get("HERMES_HOME") if serve else None
    with tempfile.TemporaryDirectory(dir=parent) as home, redirect_stdout(sys.stderr):
        for name in set(os.environ) - {"PATH", "TMPDIR"}:
            del os.environ[name]
        os.environ.setdefault("TMPDIR", home)
        os.environ.update(HOME=home, HERMES_HOME=home, HERMES_DISABLE_LAZY_INSTALLS="1")
        (Path(home) / "log_hash_salt").write_bytes(bytes(range(32)))
        from gateway.platform_registry import platform_registry
        from hermes_cli.plugins import discover_plugins

        discover_plugins()
        platform_registry.get("email")
        log = Log()
        logging.basicConfig(handlers=[log], level=logging.NOTSET, force=True)
        if serve:
            os.environ["EMAIL_ADDRESS"] = MAILBOX
            with asyncio.Runner() as runner:
                for line in sys.stdin:
                    answer = runner.run(message_answer(sys.modules[LOG], json.loads(line), log))
                    print(json.dumps(answer), file=output_stream, flush=True)
            return
        if "wire" in cases:
            from email_wire import capture
            output = asyncio.run(capture(sys.modules[LOG], cases, log, event_answer))
        else:
            output = asyncio.run(helpers(sys.modules[LOG], cases, log))
    print(json.dumps(output, indent=1, ensure_ascii=True))


if __name__ == "__main__":
    main()
