# Copied from Hermes Agent v1.0.8, file hermes_secret_port/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Public secret store contract for callers and provider plugins."""

from .base import (
    LEVELS,
    SecretAdminRefused,
    SecretLevelRefused,
    SecretPinRefused,
    SecretStore,
    SecretStoreProvider,
    SecretWriteFailed,
    write_failure,
)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
