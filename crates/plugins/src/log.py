# The functions with "Hermes:" in their text are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""Joins `logging` of Python with the log of ferrmes, for the gateway and for `plugins install`.

`ferrmes_library` has to be imported before.
"""

import logging
import sys
from collections.abc import Callable
from contextlib import suppress

from hermes_cli.plugins import _PLUGINS_DEBUG

logger = logging.getLogger("hermes_cli.plugins")

# These libraries write too much, so Hermes takes only their warnings: `_NOISY_LOGGERS` in hermes_logging.py.
NOISY_LOGGERS = """
    openai openai._base_client httpx httpx2 httpcore asyncio hpack hpack.hpack grpc modal urllib3 urllib3.connectionpool
    websockets charset_normalizer markdown_it
""".split()
# The number and the name of the level, the name of the logger, the text, and the lines below it.
Write = Callable[[int, str, str, str, str], None]


class LogHandler(logging.Handler):
    def __init__(self, write: Write):
        super().__init__()
        self.write = write

    def emit(self, record: logging.LogRecord) -> None:
        try:
            self.write(record.levelno, record.levelname, record.name.removeprefix("hermes_agent."),
                       record.getMessage(), details(record))
        except Exception:  # A value can fail or have no UTF-8 form. Hermes prints that error, and its log has no such line.
            self.handleError(record)


def details(record: logging.LogRecord) -> str:
    """The error and the place in the code that belong to a line of the log, as `logging.Formatter` writes them."""
    lines = logging.Formatter()
    error = record.exc_text or (lines.formatException(record.exc_info) if record.exc_info else "")
    place = lines.formatStack(record.stack_info) if record.stack_info else ""
    return "\n".join(filter(None, (error, place)))


def connect(level: int, write: Write) -> None:
    """`level` is the lowest one that some file of the log takes."""
    root = logging.getLogger()
    root.addHandler(LogHandler(write))
    root.setLevel(level)
    for name in NOISY_LOGGERS:
        logging.getLogger(name).setLevel(logging.WARNING)
    if _PLUGINS_DEBUG:
        show_all_lines()
    # Hermes: _line_buffer_piped_stdout in hermes_logging.py. A program without a stdout has None here.
    if sys.stdout is not None and not sys.stdout.line_buffering:
        with suppress(OSError, ValueError):
            sys.stdout.reconfigure(line_buffering=True)


def show_all_lines() -> None:
    """With `HERMES_PLUGINS_DEBUG=1`, a person who writes a plugin sees on stderr what the loader does.

    Hermes: _install_plugin_debug_handler in hermes_cli/plugins.py.
    """
    handler = logging.StreamHandler(sys.stderr)
    handler.setLevel(logging.DEBUG)
    handler.setFormatter(logging.Formatter("[plugins] %(levelname)s %(message)s"))
    logger.addHandler(handler)
    logger.setLevel(logging.DEBUG)
    logger.propagate = True
    logger.debug("HERMES_PLUGINS_DEBUG=1 — verbose plugin discovery logging enabled")
