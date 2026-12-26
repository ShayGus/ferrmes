# Copied from Hermes Agent v1.0.8, file persistence/workers/vocabulary.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The worker family's shared vocabulary: the execution-id separator, the message fields the worker wire carries, the row annotation keys, the names of the ``model_config`` keys a worker writes, the sidecar and constructor key sets and the receipt bounds.
"""

from __future__ import annotations

#: The row state the owner stamps on each written message and returns to the worker, ``None`` meaning absent.
ROW_ANNOTATION_KEYS = ("_row_id", "timestamp", "_db_row_snapshot", "_canonical_row", "message_uid", "_tool_call_uids", "_tool_call_uid")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
