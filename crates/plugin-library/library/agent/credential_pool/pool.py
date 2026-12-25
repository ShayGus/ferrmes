# Copied from Hermes Agent v1.0.8, file agent/credential_pool/pool.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""CredentialPool: live rows, persistence, refresh, rotation and leases."""

from __future__ import annotations

DEFAULT_MAX_CONCURRENT_PER_CREDENTIAL = 1
# --- Per-provider singleton refresh plumbing -------------------------------
#
# Providers whose OAuth singleton lives in auth.json ``providers.<id>.tokens`` (Codex, xAI): log names (sync-message
# form, "<name> OAuth" form), ``hermes_cli.auth`` refresh function and terminal-error predicate (looked up at call time
# so tests can patch them).
_TOKENS_SINGLETON_PROVIDERS: dict[str, tuple[str, str, str, str]] = {
    "openai-codex": ("Codex", "Codex", "refresh_codex_oauth_pure", "_is_terminal_codex_oauth_refresh_error"),
    "xai-oauth": ("xAI OAuth", "xAI", "refresh_xai_oauth_pure", "_is_terminal_xai_oauth_refresh_error"),
}
# Built-in providers whose pooled OAuth entries ``_refresh_entry_impl`` can actually refresh. Plugin
# providers are refreshable when their profile ships ``refresh_credential`` (see
# ``hermes_cli.auth_plugin_providers.is_refreshable_oauth_provider``); any other provider is returned
# unchanged by that path, so callers must not report a refresh for them.
REFRESHABLE_OAUTH_PROVIDERS = frozenset({"anthropic", "nous", *_TOKENS_SINGLETON_PROVIDERS})

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
