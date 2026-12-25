"""Collect records from one Hermes logger during a local channel comparison."""

import logging
from contextlib import contextmanager


class Records(logging.Handler):
    def __init__(self):
        super().__init__()
        self.lines = []
        self.setFormatter(logging.Formatter("%(levelname)s %(name)s: %(message)s"))

    def emit(self, record):
        self.lines.append(self.format(record))


@contextmanager
def recorded_log(name):
    logger = logging.getLogger(name)
    previous = logger.level
    handler = Records()
    logger.addHandler(handler)
    logger.setLevel(logging.INFO)
    try:
        yield handler.lines
    finally:
        logger.removeHandler(handler)
        logger.setLevel(previous)
        handler.close()
