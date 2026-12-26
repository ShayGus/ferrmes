# Copied from Hermes Agent v1.0.8, file speech/transcription/transcriber.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Speech-to-text transcription used by the gateway for voice messages.

Built-in providers: local (faster-whisper, the free default), local_command, groq, openai
(also serves the managed ``nous`` selection), mistral, xai, elevenlabs, deepinfra, gemini; plus
user-declared command providers and plugin providers. ``transcribe_audio(path)`` returns
``{"success", "transcript", "error"?, "provider"?}``. This module owns provider resolution,
the dispatcher and the cached local model + idle-unload state; backends live in
``transcription_{common,audio,local,cloud,command}``.
"""

from speech.transcription.local import _normalize_local_model

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
