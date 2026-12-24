#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = ["aiosmtpd==1.4.6", "pymap==0.36.7"]
# ///
"""A mail server for one address. usage: false_mail.py ADDRESS PASSWORD SMTP_PORT IMAP_PORT CERTIFICATE KEY

It prints each mail that somebody sends through it as one line of JSON. The mailbox is empty at the start, and mails come into
it over IMAP."""
import json
import ssl
import subprocess
import sys
from pathlib import Path

from aiosmtpd.controller import Controller
from aiosmtpd.smtp import AuthResult

address, password, smtp_port, imap_port, certificate, key = sys.argv[1:]


class Mails:
    async def handle_DATA(self, server, session, envelope):
        print(json.dumps({"from": envelope.mail_from, "to": envelope.rcpt_tos, "mail": envelope.content.decode()}), flush=True)
        return "250 OK"


def login(server, session, envelope, mechanism, data):
    return AuthResult(success=(data.login, data.password) == (address.encode(), password.encode()))


tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
tls.load_cert_chain(certificate, key)
Controller(Mails(), "127.0.0.1", int(smtp_port), tls_context=tls, require_starttls=True, auth_required=True, authenticator=login).start()
subprocess.run([Path(sys.executable).with_name("pymap"), "--host", "127.0.0.1", "--port", imap_port, "--cert", certificate, "--key", key,
                "dict", "--demo-user", address, "--demo-password", password], check=True)
