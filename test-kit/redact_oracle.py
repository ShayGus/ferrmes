"""Asks the filter for keys of Hermes v1.0.8 what is right for the Rust package `ferrmes-redact`.

    redact_oracle.py HERMES answers CASES      prints the answers to the cases of a JSON file
    redact_oracle.py HERMES serve              answers each case that comes in, one in a line. The random test uses it.

HERMES is the folder with the source of Hermes. Run it with the Python of the test environment (see README.md) and with
HERMES_HOME set to an empty folder.

A case has one text under the name of the function that gets it, and settings such as "always" or "secret_file". A "long" text is a list
of parts, each with the number of times that it comes, and it can have the "patterns" of a plugin. A case with "known"
has the values that a password manager or a page got before its "texts" or the parts of its "stream". An "output" is
the one of a command, and "/homes/one/" stands for the folder of the profile. The texts are the
ones of the tests of Hermes (MIT, see HERMES-LICENSE) and some more, and all keys in them are made up. So that no
scanner takes one for a real key, each long word of the files has a `¦` after eight letters. The program takes it out
again.
"""

import importlib
import itertools
import json
import logging
import os
import re
import sys
from pathlib import Path

HERMES, WORK, *ARGUMENTS = sys.argv[1:]
sys.path.insert(0, HERMES)

from agent import redact, redact_phone_policy, redact_secret_sources, redact_vault_values
from agent.redaction.exact_stream import ExactValueStreamScrubber, redact_exact_values
from gateway import stream_consumer_redact
from hermes_constants import get_hermes_home

redact._is_under_hermes_home = lambda path: path.startswith("/homes/one/")

MARK = "¦"
LONG_WORD = re.compile(r"[A-Za-z0-9_-]{8}(?=[A-Za-z0-9_-]{4})")


def answer(case):
    redact._REDACT_ENABLED = not case.get("off")
    keeps_phone_numbers = bool(case.get("keeps_phone_numbers"))
    redact_phone_policy.chat_keeps_phone_numbers = lambda: keeps_phone_numbers
    force = bool(case.get("always"))
    kinds = {name: bool(case.get(name)) for name in ("code_file", "file_read", "secret_file")}

    def redacted(text):
        return redact.redact_sensitive_text(text, force=force, redact_url_credentials=bool(case.get("in_addresses")), keep_phone_numbers=keeps_phone_numbers, **kinds)

    match case:
        case {"redact": text}:
            return redacted(text)
        case {"long": parts}:
            redact.register_redaction_patterns(case.get("patterns"))
            text = redacted("".join(part * times for part, times in parts))
            redact._reset_plugin_redaction_patterns()
            return {"length": len(text), "start": text[:100], "end": text[-100:]}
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
            record = {"name": logger, "msg": text, "exc_text": case.get("details")}
            return formatter.format(logging.makeLogRecord(record))
        case {"growing": text, "steps": steps}:
            return growing(text, steps, case.get("before", 0), *case.get("plugins", ([], [])))
        case {"part": text, "shown": shown, "done": done}:
            return part(text, shown, done)
        case {"plugins": plugins, "texts": texts}:
            return with_plugins(plugins, texts, redacted)
        case {"output": text, "of": command}:
            return redact.redact_terminal_output(text, command, force=force)
        case {"known": steps, "texts": texts}:
            return with_known_values(steps, texts)
        case {"known": steps, "stream": parts}:
            return with_known_values(steps, [], parts)
    raise ValueError(case)


def growing(text, steps, before, first, later):
    """What the person sees while a reply comes in. Each number of `steps` is the length of one part, and after the last
    one they start again. The text comes after `before` words. The answer does not have these words. Hermes loads the
    module for a growing reply with the first one, so after the plugins `first` and before the plugins `later`."""
    if first or later:
        try:
            for source, patterns in first:
                redact.register_redaction_patterns(patterns, source)
            importlib.reload(stream_consumer_redact)
            for source, patterns in later:
                redact.register_redaction_patterns(patterns, source)
            return growing(text, steps, before, [], [])
        finally:
            redact._reset_plugin_redaction_patterns()
            importlib.reload(stream_consumer_redact)
    words = "x " * before
    text = words + text
    reply = shown = ""
    clear = []
    start = 0
    for step in itertools.cycle(steps):
        if start >= len(text):
            break
        reply, end = stream_consumer_redact.redact_settled(reply + text[start:start + step], shown, done=False)
        # So the lengths and the last text are enough to compare each text that the person sees.
        assert reply[:end].startswith(shown)
        shown = reply[:end]
        clear.append(end)
        start += step
    reply, end = stream_consumer_redact.redact_settled(reply, shown, done=True)
    return {"clear": clear, "shown": shown.removeprefix(words), "text": reply.removeprefix(words)}


def part(text, shown, done):
    text, end = stream_consumer_redact.redact_settled(text, shown, done=done)
    return {"clear": end, "text": text}


def with_plugins(plugins, texts, redacted):
    """Each plugin adds its patterns to the ones before it. The answer has the log and the texts after each plugin. The
    log is as in its file, so its lines have no keys either."""
    lines = []
    formatter = redact.RedactingFormatter("%(levelname)s %(message)s")
    handler = logging.Handler()
    handler.emit = lambda record: lines.append(formatter.format(record))
    redact.logger.addHandler(handler)
    redact.logger.setLevel(logging.DEBUG)
    answers = []
    try:
        for source, patterns in plugins:
            try:
                count = redact.register_redaction_patterns(patterns, source)
            except Exception as error:
                count = str(error)
            answers.append({"count": count, "log": lines[:], "texts": [redacted(text) for text in texts]})
            lines.clear()
        return answers
    finally:
        redact._reset_plugin_redaction_patterns()
        redact.logger.removeHandler(handler)


def with_known_values(steps, texts, parts=None):
    """A step adds the values of a password manager or of a page, or takes all values of pages away. The answer has each
    text before a cut, and as the result of a tool. For the parts of a stream, it has what each part lets out, and the
    rest."""
    try:
        for step in steps:
            match step:
                case {"origin": origin, "values": values}:
                    least = redact_secret_sources.MIN_KNOWN_SECRET_CHARS if step.get("typed") else 8
                    redact_secret_sources.publish_secret_source_values(
                        get_hermes_home(), dict(values), origin=origin, min_chars=least)
                case {"vault": value}:
                    redact_vault_values.register_vault_redaction_value(value)
                case "clear_vault":
                    redact_vault_values.clear_vault_redaction_values()
        if parts is not None:
            stream = ExactValueStreamScrubber()
            return [*map(stream.feed, parts), stream.flush()]
        return [
            {"cut": redact_exact_values(text), "result": redact_secret_sources.redact_secret_source_values(text)}
            for text in texts
        ]
    finally:
        redact_secret_sources._VALUES_BY_HOME.clear()
        redact_vault_values._VAULT_REDACTION_VALUES.clear()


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
