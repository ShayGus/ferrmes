# Copied from Hermes Agent v1.0.8, file speech/transcription/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Speech-to-text for voice notes, voice mode, wake word and the desktop app.

- ``transcriber``: provider resolution and dispatch; ``transcribe_audio``.
- ``settings``: constants, result envelopes and config readers shared by the STT modules.
- ``audio``: audio preparation (ffmpeg, silk, CAF, silence trim).
- ``chunking``: splits cloud input over a provider's upload cap.
- ``cloud``: cloud backends.
- ``command``: the command-provider backend.
- ``local``: the faster-whisper backend.
- ``whisper_cpp``: the managed whisper.cpp command.
- ``streaming``: live transcription sessions.
- ``lease``: warm-up and release leases for the local engine.
"""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
