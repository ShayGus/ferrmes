# Copied from Hermes Agent v1.0.8, file tools/mcp/errors.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""MCP connection/transport error classification: URL validation, TLS client certs, identity
headers, redirect header stripping, exception-group unwrapping, auth/session-expired/
method-not-found detection and connect-error formatting. Split from tools/mcp/client.py."""

from typing import Literal as _Literal
from hermes_platform import declaration
from hermes_platform.resolver.availability import Availability

LivenessState = _Literal[
    "app_not_running",
    "hermes_not_connected",
    "endpoint_unavailable",
    "no_interactive_session",
    "version_too_old",
    "missing_app",
    "unsupported_gpu",
]
Retry = _Literal["after_user_action", "never_here"]


def _action(state: LivenessState, app_name: str, gpu_label: str) -> tuple[str, Retry]:
    actions: dict[LivenessState, tuple[str, Retry]] = {
        "app_not_running": (f"Start {app_name}, then try again.", "after_user_action"),
        "hermes_not_connected": (f"Reconnect {app_name} in Hermes, then try again.", "after_user_action"),
        "endpoint_unavailable": (f"Open {app_name} and enable its local connection, then try again.", "after_user_action"),
        "no_interactive_session": (f"Open an interactive desktop session and start {app_name}, then try again.", "never_here"),
        "version_too_old": (f"Update {app_name}, then try again.", "after_user_action"),
        "missing_app": (f"Install {app_name}, then try again.", "after_user_action"),
        "unsupported_gpu": (f"Use {app_name} on a machine with {gpu_label}.", "never_here"),
    }
    return actions[state]


_AVAILABILITY_PROBLEMS: dict[str, LivenessState] = {
    "missing_app": "missing_app",
    "unsupported_os": "missing_app",
    "unsupported_gpu": "unsupported_gpu",
    "version_too_old": "version_too_old",
}


def availability_problem(available: Availability) -> LivenessState | None:
    """The unavailable state an install-time availability verdict maps to; None when it is not a problem."""
    return _AVAILABILITY_PROBLEMS.get(available.state)


def describe(decl: declaration.Declaration, available: Availability, liveness_state: LivenessState,
             display_name: str | None = None) -> str:
    """Compose one unavailable-state sentence with one user action.

    ``display_name`` overrides the declaration's slug when the caller knows the plugin's
    catalog/manifest title — the Plugins tab does, and a raw slug reads like an error code."""
    app_name = display_name or decl.name
    gpu = declaration.gpu_label(decl.required_gpu)
    action, _retry = _action(liveness_state, app_name, gpu)
    if liveness_state == "missing_app" and available.state == "unsupported_os":
        reason = f"{app_name} is not supported on this operating system."
        action = "Use a supported operating system."
    elif liveness_state == "missing_app":
        reason = f"{app_name} is not installed."
        if available.min_version:
            action = f"Install {app_name} {available.min_version} or newer, then try again."
    elif liveness_state == "unsupported_gpu":
        reason = f"{app_name} needs {gpu}; none was found on this machine."
    elif liveness_state == "version_too_old":
        found = f" version {available.version}" if available.version else ""
        minimum = f"; version {available.min_version} or newer is required" if available.min_version else ""
        reason = f"{app_name}{found} is too old{minimum}."
    elif liveness_state == "no_interactive_session":
        reason = f"{app_name} needs an interactive desktop session."
    elif liveness_state == "endpoint_unavailable":
        reason = f"{app_name}'s local endpoint is unavailable."
    elif liveness_state == "hermes_not_connected":
        reason = f"{app_name}'s MCP connection is missing."
    else:
        reason = f"{app_name} is not running."
    return f"{reason} {action}"

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
