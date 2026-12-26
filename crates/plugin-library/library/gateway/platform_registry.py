# Copied from Hermes Agent v1.0.8, file gateway/platform_registry.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Platform adapter registry.

Adapters (built-in and plugin) self-register here so the gateway can discover and
instantiate them without hardcoded if/elif chains. Plugins register via
``PluginContext.register_platform()``; ``GatewayRunner._create_adapter()`` consults the
registry first, then the legacy built-in path. Plugin side: ``platform_registry
.register(PlatformEntry(...))``; gateway side: ``create_adapter("irc", platform_config)``.
"""

import logging
from gateway.platform_adapter import (
    ApprovalCard,
    Attachment,
    ChatInfo,
    ClarifyCard,
    Dispatch,
    Inbound,
    Media,
    Outbound,
    PlatformAdapter,
    Receipt,
    ReportFailure,
)
from hermes_constants import hermes_home_key

logger = logging.getLogger(__name__)

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
