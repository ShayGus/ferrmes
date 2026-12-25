# Copied from Hermes Agent v1.0.8, file speech/transcription/settings.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Constants, result envelopes and tiny config readers shared by every STT module."""

from __future__ import annotations

DEFAULT_LOCAL_MODEL = "base"
# Per-provider model catalogs keyed by ``stt.<provider>`` section, default first. This one table
# feeds the `hermes tools` picker, the dashboard selects and the auto-correction sets below.
# DeepInfra has no static list: its picker reads the live catalog.
STT_MODEL_CATALOG = {
    "local": ["base", "tiny", "small", "medium", "large-v3", "turbo"],
    "groq": ["whisper-large-v3-turbo", "whisper-large-v3"],
    "openai": ["whisper-1", "gpt-4o-mini-transcribe", "gpt-4o-transcribe", "gpt-transcribe"],
    "mistral": ["voxtral-mini-latest", "voxtral-mini-2602"],
    "xai": ["grok-voice-transcribe-2.0", "grok-voice-transcribe-1.0"],
    "elevenlabs": ["scribe_v2", "scribe_v1"],
    "gemini": ["gemini-transcribe-1"]}
# Known model sets for auto-correction. Groq shut distil-whisper-large-v3-en down on
# 2025-08-23 (console.groq.com/docs/deprecations); a config still naming it is remapped.
OPENAI_MODELS = frozenset(STT_MODEL_CATALOG["openai"])
GROQ_MODELS = frozenset(STT_MODEL_CATALOG["groq"])
RETIRED_GROQ_MODELS = frozenset({"distil-whisper-large-v3-en"})


class STTResponseError(ValueError):
    """A provider answered with a structured object carrying no transcript text.

    Raised by ``_extract_transcript_text`` when an SDK object or JSON body reports an
    ``error`` (or neither ``text`` nor ``error``) instead of a usable transcript. The
    message is the provider's own, so the STT failure paths surface it verbatim rather
    than stringifying the response object into its repr (#78098)."""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
