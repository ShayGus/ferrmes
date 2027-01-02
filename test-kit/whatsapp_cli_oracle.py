"""Record hermes whatsapp's command line without a terminal or an account.

Run with test-kit/venv/bin/python test-kit/whatsapp_cli_oracle.py test-kit/hermes.
"""

import json
from pathlib import Path
import signal
import sys

from channel_process import Recording, terminated


# A plugin installer can start its own session and escape group cleanup.
# The recorder disables lazy installs and these CLI cases need no subprocess.
OFFLINE = """
import runpy, sys
def local(event, args):
    if event in ("socket.getaddrinfo", "socket.connect"):
        raise PermissionError("CLI tests are offline")
    if event == "subprocess.Popen":
        raise PermissionError("CLI tests do not start external programs")
sys.addaudithook(local)
runpy.run_module("hermes_cli.main", run_name="__main__")
"""


def record(hermes, args, *, timeout=20):
    with Recording("whatsapp-cli-") as session:
        status, stdout, stderr = session.run(
            hermes, ["-c", OFFLINE, *args], timeout=timeout,
        )
        assert "Traceback" not in stderr, stderr
        return {"args": args, "exit": status, "stdout": stdout, "stderr": stderr}


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, terminated)
    cloud = "--cloud" in sys.argv[2:]
    root = Path(sys.argv[1]).resolve()
    if cloud:
        commands = [
            ["whatsapp-cloud", "--help"],
            ["whatsapp-cloud", "-h"],
            ["whatsapp-cloud"],
            ["whatsapp-cloud", "--unknown"],
            ["whatsapp-cloud", "unexpected", "argument"],
        ]
    else:
        commands = [
            ["whatsapp", "--help"],
            ["whatsapp", "-h"],
            ["whatsapp"],
            ["whatsapp", "--passkey-browser", "example-browser"],
            ["whatsapp", "--passkey-browser=example-browser"],
            ["whatsapp", "--passkey-browser"],
            ["whatsapp", "--unknown"],
            ["whatsapp", "unexpected", "argument"],
        ]
    print(json.dumps([record(root, args) for args in commands], indent=2))
