# Copied from Hermes Agent v1.0.8, file speech/voice/mode.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Voice Mode -- push-to-talk recording and playback for the CLI.

Capture via sounddevice, WAV via stdlib wave, STT via speech.transcription.transcriber,
playback via sounddevice or system players. Optional deps: the ``audio-io`` / ``stt-whisper``
extras, installed through PM (``hermes tools`` configures speech-to-text).
"""

from speech.voice_mode_transcript import is_whisper_hallucination

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
