# Copied from Hermes Agent v1.0.8, file agent/credential_pool/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Persistent multi-credential pool for same-provider failover.

``entries``: Pool rows, token identity, status and cooldown rules.
``providers``: Custom endpoint keys, provider matching and pool strategy.
``pool``: CredentialPool: live rows, persistence, refresh, rotation and leases.
``seeding``: Load stored rows and reconcile singleton, environment and custom provider sources.
"""

from agent.credential_pool.entries import (
    AUTH_TYPE_API_KEY,
    AUTH_TYPE_OAUTH,
    CREDENTIAL_PERSIST_FAILED_REASON,
    CUSTOM_POOL_PREFIX,
    DEAD_MANUAL_PRUNE_TTL_SECONDS,
    EXHAUSTED_TTL_401_SECONDS,
    EXHAUSTED_TTL_429_SECONDS,
    EXHAUSTED_TTL_DEFAULT_SECONDS,
    EXHAUSTED_TTL_SOLE_CREDENTIAL_SECONDS,
    FAILURE_REASON_BILLING,
    FAILURE_REASON_BILLING_UNVERIFIED,
    NO_AVAILABLE_ENTRIES_LOG_THROTTLE_SECONDS,
    SOURCE_MANUAL,
    SOURCE_MANUAL_DEVICE_CODE,
    STATUS_DEAD,
    STATUS_EXHAUSTED,
    STATUS_OK,
    STRATEGY_FILL_FIRST,
    STRATEGY_LEAST_USED,
    STRATEGY_RANDOM,
    STRATEGY_ROUND_ROBIN,
    SUPPORTED_POOL_STRATEGIES,
    _codex_principal_identity,
    label_from_token,
)
from agent.credential_pool.pool import DEFAULT_MAX_CONCURRENT_PER_CREDENTIAL, REFRESHABLE_OAUTH_PROVIDERS
from agent.credential_pool.providers import credential_pool_entry_serves_endpoint
from agent.credential_pool_model_cooldowns import model_cooldown_until
from agent.credential_pool_timestamps import _parse_absolute_timestamp

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
