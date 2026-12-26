# Copied from Hermes Agent v1.0.8, file gateway/platforms/session_model.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Credential-free adapter results; raw picker inputs remain inside core."""

from typing import TypedDict


class SessionModelSettings(TypedDict):
    """Detached display snapshot, not runtime credentials or a provider request route."""

    session_key: str
    model: str
    provider: str
    base_url: str


class SessionModelPickerProvider(TypedDict):
    """Detached picker presentation row; operational endpoints and credentials are excluded."""

    slug: str
    name: str
    models: list[str]
    total_models: int
    is_current: bool


class _SessionModelSettingsMixin:
    get_session_model_settings = __import__("ferrmes_library").MissingMember()

    list_session_model_picker_providers = __import__("ferrmes_library").MissingMember()

    _session_model_settings_context = __import__("ferrmes_library").MissingMember()

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
