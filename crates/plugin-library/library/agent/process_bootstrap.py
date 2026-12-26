# Copied from Hermes Agent v1.0.8, file agent/process_bootstrap.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Process-level bootstrap helpers for ``run_agent``.

Lazy OpenAI SDK import (``_OpenAIProxy`` keeps ``isinstance`` and
``patch("agent.process_bootstrap.OpenAI")`` working), crash-resistant stdio
(``_SafeWriter``), env-only HTTP proxy resolution, and the httpcore backend that
runs sync httpx connects through the process-wide Happy Eyeballs racer
(``hermes_bootstrap``).
"""

from __future__ import annotations

import logging
import threading

logger = logging.getLogger(__name__)
_OPENAI_CLS_CACHE = None
_OPENAI_INIT_LOCK = threading.Lock()


def _load_openai_cls() -> type:
    """Import and cache ``openai.OpenAI``."""
    global _OPENAI_CLS_CACHE
    if (cls := _OPENAI_CLS_CACHE) is not None:
        return cls
    # First initialization is serialized: a concurrent caller waits until the resources are imported
    # (else it builds a client mid-import), and the class is published only after they are, so a failed
    # resource import is retried by the next call instead of being skipped for the process.
    with _OPENAI_INIT_LOCK:
        if _OPENAI_CLS_CACHE is None:
            from openai import OpenAI as cls

            if not prewarm_openai_resource_modules():
                return cls
            _OPENAI_CLS_CACHE = cls
    return _OPENAI_CLS_CACHE


def prewarm_openai_resource_modules() -> bool:
    """Import the OpenAI SDK's lazily-loaded resource packages on the calling thread.

    The SDK resolves ``client.chat`` and ``client.responses`` through
    ``cached_property`` bodies that import on first touch. When two threads
    first-touch different properties at once, each ends up holding one module
    lock and waiting for the other's (``openai.resources`` and ``resources.chat``
    via ``resources.beta``), and CPython raises ``_DeadlockError`` in the
    loser. The auto-title thread loses that race today. Importing both subtrees once,
    single-threaded, up front turns every later access into a plain attribute
    read with no module lock in play. ``_load_openai_cls`` calls this right
    after the first ``openai`` import, before any client exists. Failure is
    non-fatal (returns False): the lazy paths still work without the prewarm.
    """
    try:
        import openai.resources.chat
        import openai.resources.responses
    except (ImportError, RuntimeError):
        logger.debug("OpenAI resource prewarm failed; resources will import lazily", exc_info=True)
        return False
    return True

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
