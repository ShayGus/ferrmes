# Copied from Hermes Agent v1.0.8, file tools/delegate_task_tool.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The ``delegate_task`` model tool: its schema, the description built for each session, the shaping of a
model-sent call and the registration. ``agent.subagents.spawn.delegate_task`` does the work."""

_ONESHOT_DESCRIPTION_DELIVERY = "Parallel children are joined and their results return in this tool call.\n\n"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
