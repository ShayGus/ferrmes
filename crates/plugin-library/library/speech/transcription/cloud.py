# Copied from Hermes Agent v1.0.8, file speech/transcription/cloud.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Cloud STT providers.

OpenAI-SDK-shaped backends (groq, openai, deepinfra), Mistral Voxtral, REST multipart
backends (xAI, ElevenLabs), Gemini Transcribe (Interactions API, inline audio), and OpenAI audio credential resolution (config > keyless
local server > env > managed Nous gateway). Facade-owned state and helpers
(``_HAS_OPENAI``, ``_resolve_provider_key``, ``_resolve_stt_language``, ``_load_stt_config``)
are read lazily from ``speech.transcription.transcriber``.
"""

from __future__ import annotations

import json
import re
from typing import Any
from speech.transcription.settings import STTResponseError

# Voxtral-style ``language xx <asr_text> ...`` prefix some SDK responses carry.
_ASR_TEXT_RE = re.compile(
    r"\s*language\s+[\w.-]+(?:\s*<audio_language>[^<]*</audio_language>)?\s*<asr_text>\s*(?P<text>.*)",
    flags=re.IGNORECASE | re.DOTALL)


def _unwrap_json_transcript_layers(text: str) -> str:
    """Unwrap nested ``{ "text": "<json string>" }`` envelopes in a transcript.

    Some OpenAI-compatible gateways (observed on Bifrost) double-encode: the
    outer response's ``text`` field holds a *stringified* inner
    ``{ text, usage, ... }`` object, so a single unwrap leaves raw JSON in the
    user's message. Unwrap while the whole string is a JSON object with a
    string ``text``; bounded so genuine dictation of JSON code (or a
    non-``text`` JSON payload) passes through unchanged."""
    for _ in range(8):
        candidate = text.strip()
        if not candidate.startswith("{"):
            break
        try:
            parsed = json.loads(candidate)
        except (ValueError, TypeError):
            break
        if not isinstance(parsed, dict) or not isinstance(parsed.get("text"), str):
            break
        text = parsed["text"]
        if not text.strip():
            break
    return text


def _extract_transcript_text(transcription: Any) -> str:
    """Normalize text / object / dict transcription responses to a plain string.

    A *structured* response (SDK object or JSON dict) whose ``text`` is missing or
    non-string must never reach ``str(transcription)``: that renders the object repr
    (``Transcription(text=None, logprobs=None, usage=None, error='...')``), which
    every caller then logged and returned as a successful transcript, and the desktop
    injected as the user's message (#78098). Such a response raises its provider
    ``error`` instead, so the callers' existing failure paths report it; a structured
    response carrying neither text nor error is an error in its own right.
    Unrecognized scalars keep the legacy stringification."""
    if isinstance(transcription, str):
        text = transcription.strip()
    else:
        is_mapping = isinstance(transcription, dict)
        value = transcription.get("text") if is_mapping else getattr(transcription, "text", None)
        if isinstance(value, str):
            text = value.strip()
        elif is_mapping or hasattr(transcription, "text"):
            error = transcription.get("error") if is_mapping else getattr(transcription, "error", None)
            raise STTResponseError(str(error) if error else "Transcription response contained no text")
        else:
            text = str(transcription).strip()
    text = _unwrap_json_transcript_layers(text).strip()
    match = _ASR_TEXT_RE.match(text)
    return match.group("text").strip() if match else text

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
