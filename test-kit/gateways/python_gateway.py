#!/usr/bin/env -S python3 -I
"""The Python gateway, started through the switch with its first command. It proves that the switch itself changes no result."""
import json
import os

argv, python = json.loads(os.environ.pop("HKIT_ARGV")), os.environ.pop("HKIT_PYTHON")
os.environ.pop("HKIT_CHECKOUT")
os.execve(python, [python, *argv[1:]], dict(os.environ, HKIT_PASS=str(os.getpid())))
