# Copied from Hermes Agent v1.0.8, file tools/skill_provenance.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Skill write-origin provenance: a ContextVar separating background-review skill writes from foreground
user-directed writes (the curator only curates skills the self-improvement review fork created; skills a user
asked for belong to the user). run_agent.py binds the origin before each tool loop, mirroring
AIAgent._memory_write_origin: ``token = set_current_write_origin(...)`` / ``reset_current_write_origin(token)``."""

BACKGROUND_REVIEW = "background_review"  # sentinel used by run_agent._spawn_background_review

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
