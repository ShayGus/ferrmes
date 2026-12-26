# Copied from Hermes Agent v1.0.8, file hermes_cli/codex_models.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Codex model discovery from API, local cache, and config."""

from __future__ import annotations

# Curated offline fallback (first-run, transient API failure). Only slugs the ChatGPT Codex
# OAuth backend actually accepts: the public API's "-pro" variants and the retired slugs in
# hermes_cli/model_retirement.py (gpt-5.5, gpt-5.4, gpt-5.4-mini, gpt-5.3-codex-spark) plus the
# older gpt-5.3-codex / gpt-5.2-codex / gpt-5.1-codex-* return HTTP 400 there ("not supported when
# using Codex with a ChatGPT account"), so listing them leaked dead picker choices (#52492). If
# OpenAI re-enables any, live discovery (_fetch_models_from_api) picks them up automatically.
DEFAULT_CODEX_MODELS: list[str] = [
    "gpt-6-sol",  # Implicit default must also work on plans without GPT-6.2.
    "gpt-6-luna",
    "gpt-5.6-sol",
    "gpt-5.6-terra",
    "gpt-5.6-luna"]

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
