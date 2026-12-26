# Copied from Hermes Agent v1.0.8, file speech/voice/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Voice mode shared by the CLI, TUI and desktop app.

- ``mode``: push-to-talk capture and playback.
- ``live_engines``: the live (speech-to-speech) engine table, ``auto`` resolution, status and sessions.
- ``live_policy``: the persona, delegation policy, hand-off tools and greeting every live engine shares.
- ``live`` / ``grok_live`` / ``gemini_live`` / ``elevenlabs_live``: the GPT-Live, Grok Voice, Gemini Live
  and ElevenLabs Realtime engines.
- ``client_config``: the resolver behind ``/api/audio/voice-config``.
- ``grok_live_client``: the Python client of Grok Voice for the CLI and Discord voice channels.
- ``live_delegation``: live-voice hand-offs to Hermes turns for those Python surfaces.
- ``wake_gate``: the wake-name gate for shared voice channels.
"""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
