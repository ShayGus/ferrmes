# Copied from Hermes Agent v1.0.8, file speech/transcription/local.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Local STT backends.

faster-whisper loading (CUDA->CPU fallback, Apple Silicon pinning), the
anti-hallucination transcribe kwargs and segment gate, and the local whisper CLI
(``local_command``) provider. The cached-model singleton and idle-unload watcher
stay in ``transcription_tools`` (module state) and are read from it lazily.
"""

from __future__ import annotations

import logging
from typing import Optional
from speech.transcription.settings import (
    DEFAULT_LOCAL_MODEL,
    GROQ_MODELS,
    RETIRED_GROQ_MODELS,
    OPENAI_MODELS,
    STT_MODEL_CATALOG,
)

# Log-record parity with the origin module.
logger = logging.getLogger("speech.transcription.transcriber")


def _normalize_local_model(model_name: Optional[str]) -> str:
    """Return a valid faster-whisper size; cloud-only names (``whisper-1`` …) fall back to the default with a warning."""
    if not model_name:
        return DEFAULT_LOCAL_MODEL
    if model_name in OPENAI_MODELS | GROQ_MODELS | RETIRED_GROQ_MODELS:
        logger.warning(
            "STT model '%s' is a cloud-only name and cannot be used with the local "
            "provider. Falling back to '%s'. Set stt.local.model to a valid "
            "faster-whisper size (%s).",
            model_name, DEFAULT_LOCAL_MODEL, ", ".join(STT_MODEL_CATALOG["local"]))
        return DEFAULT_LOCAL_MODEL
    return model_name

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
