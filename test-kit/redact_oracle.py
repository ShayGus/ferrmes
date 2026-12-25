"""Asks the filter for keys of Hermes v1.0.8 what is right for the Rust package `ferrmes-redact`.

    redact_oracle.py HERMES answers CASES      prints the answers to the cases of a JSON file
    redact_oracle.py HERMES serve              answers each case that comes in, one in a line. The random test uses it.

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder.

A case has one text under the name of the function that gets it, and settings such as "always". The texts are the ones
of the tests of Hermes (MIT, see HERMES-LICENSE) and some more, and all keys in them are made up. So that no scanner
takes one for a real key, each long word of the files has a `¦` after eight letters. The program takes it out again.
"""

import json
import logging
import os
import re
import sys
from pathlib import Path

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)

from agent import redact, redact_phone_policy
from gateway import stream_consumer_redact

MARK = "¦"
LONG_WORD = re.compile(r"[A-Za-z0-9_-]{8}(?=[A-Za-z0-9_-]{4})")


def answer(case):
    redact._REDACT_ENABLED = not case.get("off")
    keeps_phone_numbers = bool(case.get("keeps_phone_numbers"))
    redact_phone_policy.chat_keeps_phone_numbers = lambda: keeps_phone_numbers
    force = bool(case.get("always"))
    match case:
        case {"redact": text}:
            return redact.redact_sensitive_text(text, force=force, redact_url_credentials=bool(case.get("in_addresses")), keep_phone_numbers=keeps_phone_numbers)
        case {"outgoing": text}:
            return redact_phone_policy.redact_for_chat_egress(text)
        case {"until_stable": text}:
            return stream_consumer_redact.redact_to_fixpoint(text)
        case {"command": text}:
            return redact.redact_approval_display(text, force=force)
        case {"question": text}:
            return redact.redact_approval_display(text, force=force, prose=True)
        case {"log": text, "head": head, "logger": logger}:
            formatter = redact.RedactingFormatter(head.replace("%", "%%") + "%(message)s")
            return formatter.format(logging.makeLogRecord({"name": logger, "msg": text}))
        case {"growing": text, "step": step}:
            return growing(text, step, case.get("before", 0))
        case {"patterns": patterns, "source": source, "texts": texts}:
            return with_patterns(patterns, source, texts)
    raise ValueError(case)


def growing(text, step, before):
    """What the person sees while a reply comes in, `step` letters at a time. The text comes after `before` words. The
    answer does not have these words."""
    words = "x " * before
    text = words + text
    reply = shown = ""
    clear = []
    for start in range(0, len(text), step):
        reply, end = stream_consumer_redact.redact_settled(reply + text[start:start + step], shown, done=False)
        shown = reply[:end]
        clear.append(end)
    reply, end = stream_consumer_redact.redact_settled(reply, shown, done=True)
    return {"clear": clear, "shown": shown.removeprefix(words), "text": reply.removeprefix(words)}


def with_patterns(patterns, source, texts):
    lines = []
    handler = logging.Handler()
    handler.emit = lambda record: lines.append(f"{record.levelname} {record.getMessage()}")
    redact.logger.addHandler(handler)
    redact.logger.setLevel(logging.DEBUG)
    try:
        count = redact.register_redaction_patterns(patterns, source)
        return {"count": count, "log": lines, "texts": [redact.redact_sensitive_text(text) for text in texts]}
    finally:
        redact._reset_plugin_redaction_patterns()
        redact.logger.removeHandler(handler)


def changed(value, change):
    match value:
        case str():
            return change(value)
        case list():
            return [changed(item, change) for item in value]
        case dict():
            return {name: changed(item, change) for name, item in value.items()}
    return value


def with_marks(value):
    return changed(value, lambda text: LONG_WORD.sub(rf"\g<0>{MARK}", text))


def without_marks(value):
    return changed(value, lambda text: text.replace(MARK, ""))


if not os.environ.get("HERMES_HOME"):
    sys.exit("Set HERMES_HOME to an empty folder.")
if WORK == "answers":
    cases = json.loads(Path(ARGUMENTS[0]).read_text())
    print("[", ",\n".join(json.dumps(with_marks(answer(without_marks(case)))) for case in cases), "]", sep="\n")
elif WORK == "serve":
    for line in sys.stdin:
        print(json.dumps(answer(json.loads(line))), flush=True)
else:
    sys.exit(__doc__)
