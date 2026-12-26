# Copied from Hermes Agent v1.0.8, file agent/anchors.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Extract and rank exact identifiers for lean compaction summaries."""

# Anchor ledger: mechanically harvested exact identifiers, no LLM, so needle facts
# (SHAs, ids, error strings) cannot be paraphrased away; also a session_search map.
_LEAN_ANCHOR_HEADING = "## Anchor Index (mechanically extracted, exact)"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
