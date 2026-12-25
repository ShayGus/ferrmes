# Copied from Hermes Agent v1.0.8, file agent/redact.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Regex-based secret redaction for logs and tool output.

Short tokens (< 18 chars) are fully masked; longer ones keep the first 6 and
last 4 characters for debuggability.
"""

import re

# Python ``repr`` uses single-quoted mapping fields, so opaque credentials in
# tracebacks and pytest failure introspection bypass the double-quoted JSON rule
# above: ``{'BRAVE_API_KEY': 'opaque-value'}``. Capture identifier-shaped keys
# here, then apply the canonical high-confidence key policy in the callback.
_PYTHON_REPR_SECRET_KEYS = frozenset({
    "access_token",
    "refresh_token",
    "id_token",
    "auth_token",
    "token",
    "api_key",
    "apikey",
    "client_secret",
    "secret",
    "password",
    "passwd",
    "private_key",
    "credential",
    "credentials",
    "authorization",
    "bearer",
    "secret_value",
    "raw_secret",
    "secret_input",
    "key_material",
})
_PYTHON_REPR_ENV_SUFFIXES = (
    "_API_KEY",
    "_TOKEN",
    "_SECRET",
    "_PASSWORD",
    "_PASSWD",
    "_CREDENTIAL",
    "_CREDENTIALS",
)
# Casefolded credential suffixes for mixed/camel-case key names
# (``UserPassword``, ``sessionToken``, ``clientApiKey``). Suffix-only so
# ``token_count`` / ``password_policy`` metadata keys never match. Widened per
# OpenHands/software-agent-sdk#4508.
_PYTHON_REPR_CREDENTIAL_SUFFIXES = (
    "apikey",
    "api_key",
    "token",
    "secret",
    "password",
    "passwd",
    "credential",
    "credentials",
)
# mask_secret strips EVERY control char (incl. \n/\t, C1, DEL, zero-width) so a
# masked secret never emits multiline or invisible bytes into display output.
_DISPLAY_CONTROL_RE = re.compile(r"[\x00-\x1f\x7f\x80-\x9f\u200b-\u200f\u202a-\u202e\u2060-\u2064]")


def mask_secret(value: str, *, head: int = 4, tail: int = 4, floor: int = 12,
                placeholder: str = "***", empty: str = "") -> str:
    """Mask a secret for display (``hermes config`` / ``status`` / ``dump``):
    ``sk-p...7890``; shorter than ``floor`` (after control-byte stripping) →
    ``placeholder``; falsy → ``empty``."""
    value = _DISPLAY_CONTROL_RE.sub("", value) if value else value
    if not value:
        return empty
    return placeholder if len(value) < floor else f"{value[:head]}...{value[-tail:]}"


def _is_python_repr_secret_key(key: str) -> bool:
    """Return True for exact secret keys or credential-suffixed key names."""
    folded = key.casefold()
    if folded in _PYTHON_REPR_SECRET_KEYS:
        return True
    if key.isupper() and key.endswith(_PYTHON_REPR_ENV_SUFFIXES):
        return True
    # Mixed/camel-case keys ending in a credential word (``UserPassword``,
    # ``sessionToken``, ``clientApiKey``) — the exact-set and uppercase-suffix
    # rules above miss these. Suffix-only matching keeps metadata names like
    # ``TOKEN_COUNT`` / ``PASSWORD_POLICY`` / ``SECRET_NAME`` untouched.
    # Class widened per OpenHands/software-agent-sdk#4508 (their dict-entry
    # redaction was uppercase-only and leaked mixed-case keys).
    if folded.endswith(_PYTHON_REPR_CREDENTIAL_SUFFIXES):
        return True
    # Names ending in ``key`` where a qualifier says which kind of key it is:
    # ``aws_secret_access_key``, ``SECRET_KEY``, ``privateKey``, ``signing_key``,
    # ``encryption_key``, ``master_key``, ``hmac_key``. A bare ``key``, ``public_key``,
    # ``hotkey`` and ``key_id`` stay untouched — they name cache keys, limits and ids.
    return _is_qualified_key_name(key)


_KEY_SECRET_QUALIFIERS = frozenset({
    "secret", "private", "signing", "encryption", "encrypt", "master", "hmac",
    "symmetric", "access",
})


def _key_name_words(key: str) -> list[str]:
    """Split a field name into lower-case words: ``aws_secret_access_key`` and
    ``awsSecretAccessKey`` both give ``[aws, secret, access, key]``."""
    spaced = re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", key)
    return [w for w in re.split(r"[^A-Za-z0-9]+", spaced.lower()) if w]


def _is_qualified_key_name(key: str) -> bool:
    """True for a ``…key`` field name whose qualifier makes it a credential.

    ``access`` is in the qualifier set because AWS pairs an access-key id with the
    secret that signs with it, and the id alone still identifies an account; it is
    never a value safe to print in a chat approval card.
    """
    words = _key_name_words(key)
    if len(words) < 2 or words[-1] != "key":
        return False
    return any(w in _KEY_SECRET_QUALIFIERS for w in words[:-1])


def is_secret_field_name(key: object) -> bool:
    """True when a mapping field named ``key`` holds a credential — the repr-field policy, for callers
    that mask structured config by field instead of by text."""
    return isinstance(key, str) and _is_python_repr_secret_key(key)


REDACTION_UNAVAILABLE = "[redaction-unavailable]"
# Control chars + Unicode line separators (NEL, LS, PS) that log aggregators treat as breaks:
# interpolated text must not forge a log line.
_LOG_UNSAFE_CHARS = re.compile(r"[\x00-\x1f\x7f\x85\u2028\u2029]")

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
