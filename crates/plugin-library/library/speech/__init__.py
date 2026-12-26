# Copied from Hermes Agent v1.0.8, file speech/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Text-to-speech, speech-to-text, voice mode and wake word for every surface.

- ``synthesis``: text-to-speech providers, delivery, streaming and local playback.
- ``transcription``: speech-to-text providers, audio preparation and live sessions.
- ``voice``: push-to-talk capture and playback, live voice sessions, the client voice config.
- ``wake_word``: the "Hey Hermes" hotword listener and its engines.
- ``audio_container``: detects an audio file's container from its magic bytes.
- ``command_provider``: user-declared shell-command providers for both directions.
- ``elevenlabs_error``: ElevenLabs error bodies as the vendor's sentence, for STT and TTS alike.
- ``voice_mode_transcript``: transcript rules for voice mode: the stop phrase and the TTS-echo guard.
"""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
