# Copied from Hermes Agent v1.0.8, file agent/agent_init_session.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Session plumbing an agent sets up at construction: publishing its session id, and naming the storage
interface handle it writes its own store through."""


def writer_interface(persistence, store):
    """``persistence`` when it is a writer's handle beside ``store``, else None: no store, no handle, or a reader
    beside a store that is a client of the file's owner (a managed worker's, the classic CLI's), whose calls stay
    on that store."""
    return persistence if store is not None and persistence is not None and not persistence.read_only else None


def agent_interface(agent):
    """The agent's storage interface handle for its own store (:func:`writer_interface`), or None."""
    return writer_interface(getattr(agent, "persistence", None), getattr(agent, "_session_db", None))

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
