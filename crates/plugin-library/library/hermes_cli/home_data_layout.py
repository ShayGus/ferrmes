# Copied from Hermes Agent v1.0.8, file hermes_cli/home_data_layout.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Machine-specific state excluded from portable home transfers."""

from __future__ import annotations

# Bitwarden / 1Password secret-value caches and the Photon sidecar auth token, as POSIX paths relative to
# a home. They sit at its top, where a sandbox can hide a file by path (a writable folder above a hidden
# file can be renamed). Hermes regenerates them on use, so backups leave them out.
SECRET_CACHE_FILES = ("bws_cache.json", "bws_cache.enc.json", "op_cache.json", "photon-sidecar.json")
# Where earlier releases kept the same files, in folders the agent can write. Hermes deletes a copy
# there unread on first use.
LEGACY_SECRET_CACHE_PATHS = (
    "cache/bws_cache.json", "cache/bws_cache.enc.json", "cache/op_cache.json", "runtime/photon-sidecar.json",
)
# Credential stores for every guard that lists them.
SECRET_CACHE_STORES = (*SECRET_CACHE_FILES, *LEGACY_SECRET_CACHE_PATHS)
# `hermes proxy start`'s caller token and the ``.proxy_token.<random>.tmp`` file it stages beside it
# (hermes_cli.proxy.cli). Valid only for the proxy that wrote it, so a backup neither archives nor restores them.
PROXY_TOKEN_FILE = "proxy_token"
# The home's dotenv files: provider secrets, and the 1Password service-account token that
# load_hermes_dotenv() bootstraps from (it resolves every op:// reference the account can read).
HOME_ENV_FILES = (".env", ".op.env")
# Credential trees under a home, as POSIX paths relative to it. Stores resolved by get_hermes_dir()
# are listed at both the current platforms/... location and the legacy one.
CREDENTIAL_STORE_DIRS = (
    "mcp-tokens", "vault", "pairing", "platforms/pairing",
    "whatsapp/session", "platforms/whatsapp/session", "matrix/store", "platforms/matrix/store",
    "backend_migration",  # a backend migration's backups: the copy of .env, a hand-started backend's environment
)
# Home subpaths the agent must not rewrite with generic file tools or destroy from the shell without a
# prompt. Session transcripts (state.db, sessions/) are application-owned state whose rewrite can
# falsify history and break resume/compression; CREDENTIAL_STORE_DIRS (vault/ holds key + ciphertext
# side by side), browser-profile/ (copied cookies / Login Data) and webapp/ (the Webapp's browser
# credential and its grants to native apps) hold credential material. skills/ and memories/ are
# deliberately NOT here: they are user-editable content, and write approval for them (memory/skills
# ``write_approval``) is enforced by the memory/skill subsystem tools, not the generic write path
# (#60440 tracks closing that gap for write_file/patch). Control files (auth.json,
# config.yaml, webhook_subscriptions.json) are deliberately NOT here (#45947): read-denied, but the
# user may ask to edit them.
HERMES_PROTECTED_SUBPATHS = (
    "state.db", "sessions", "browser-profile", "webapp", *CREDENTIAL_STORE_DIRS)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
