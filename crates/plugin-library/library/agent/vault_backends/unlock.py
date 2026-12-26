# Copied from Hermes Agent v1.0.8, file agent/vault_backends/unlock.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Per-process unlock state for external password managers.

An unlock is a session token minted by the manager's CLI from the master
password (``op signin --raw`` / ``bw unlock --raw``). The token lives in
process memory only, keyed by (profile home, backend). Settings unlocks last
until Lock or process exit; chat unlocks also end with their owner. It is held
inside a closure, so no module attribute exposes it to a plain import or a
dump of module state, and it reaches only the manager CLI call that uses it
(as that child's ``BW_SESSION`` / ``OP_SESSION*``), never ``os.environ``.
That stops casual and accidental access, not code running in this process,
which can always read its memory: the boundary for third-party plugins is
``plugins.isolation: host``. The master password itself is consumed by the
CLI call and dropped; nothing is written to disk or env.

The surface owns the prompt: ``set_unlock_prompt_callback`` is installed by
the CLI panel / TUI gateway bridge for the current thread, exactly like the
sudo-password callback. Headless contexts (cron, webhook, api_server,
single-query) can use an existing unlock but cannot prompt for one.
"""

from __future__ import annotations


class VaultPromptUnavailable(Exception):
    """Any vault prompt (unlock, save login, one-time code) raises this when nobody answered it: no
    client attached, a client without the card (an error response), a timeout. An answered decline stays
    ``""`` / ``None``, so the tool never blames the user for a prompt they never saw or never answered."""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
