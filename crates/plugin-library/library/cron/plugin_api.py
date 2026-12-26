# Copied from Hermes Agent v1.0.8, file cron/plugin_api.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Cron calls for plugins: schedule one named job, and read where cron delivers a job's output.

Published as a whole module (``hermes_cli/data/plugin_api.json``), so a dashboard route or a
standalone process without a ``ctx`` can use it too. Each function uses the scheduler's own job
and delivery logic. Guide: plugins/index.md § Schedule a job once and read where cron
delivers it.
"""

from __future__ import annotations

from cron.jobs import AmbiguousJobReference

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
