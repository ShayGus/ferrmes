#!/usr/bin/env python3
"""Record what `hermes sessions optimize-storage` of Hermes v1.0.8 says about the free disk before it asks.

The sizes of the file and of the free disk are numbers here, so the answers do not depend on the disk of the computer.
"""
import contextlib
import io
import json
from pathlib import Path
import sys
from types import SimpleNamespace
from unittest import mock

MB = 1024 * 1024
LARGE = 500 * MB
# Hermes needs 30% of the file without VACUUM, in whole bytes.
PART = LARGE * 3 // 10
CASES = [
    (LARGE, LARGE, True), (LARGE, LARGE - 1, True), (LARGE, PART, False), (LARGE, PART - 1, False),
    (LARGE + 1, 2 * LARGE, True), (LARGE + 1, PART, False), (LARGE, None, True), (LARGE + 1, None, False),
    (8 * MB * MB, 900 * MB * 1024, True), (8 * MB * MB, 900 * MB * 1024, False), (0, 0, True),
]


def answer(command, size, free, makes_smaller):
    path = Path('/home/user/.hermes/state.db')
    admin = SimpleNamespace(fts_optimize_available=lambda: True)
    usage = mock.Mock(return_value=SimpleNamespace(free=free), side_effect=OSError if free is None else None)
    asked = []
    text = io.StringIO()
    with (mock.patch.object(command, '_store_admin', lambda _: (admin, path)),
          mock.patch.object(command, '_confirm_or_exit_code', lambda question: asked.append(question) or 0),
          mock.patch.object(command.os.path, 'getsize', lambda _: size), mock.patch.object(Path, 'exists', lambda _: True),
          mock.patch.object(command.shutil, 'disk_usage', usage), contextlib.redirect_stdout(text)):
        command._cmd_optimize_storage(SimpleNamespace(no_vacuum=not makes_smaller, yes=False))
    return {'size': size, 'free': free, 'makes_smaller': makes_smaller, 'text': text.getvalue(), 'goes_on': bool(asked)}


def main():
    sys.path.insert(0, str(Path(sys.argv[1]).resolve()))
    from hermes_cli import sessions_cmd
    answers = [answer(sessions_cmd, *case) for case in CASES]
    print('[\n' + ',\n'.join(json.dumps(answer, ensure_ascii=False) for answer in answers) + '\n]')


if __name__ == '__main__':
    main()
