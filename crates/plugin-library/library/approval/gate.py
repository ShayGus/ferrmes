# Copied from Hermes Agent v1.0.8, file approval/gate.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Dangerous command approval -- the gate flow and per-session state.

Owns the session state (approvals, yolo, gateway queues, denial breaker), the guard
entry points (``check_all_command_guards``, ``check_preconfirmed_command_guards``,
``check_execute_code_guard``, ``request_tool_approval`` / ``_run_approval_gate``) and the
shared human-decision engine behind them. Leaves: ``approval_detection`` (hardline/dangerous patterns), ``approval_context``
(contextvars, config readers), ``approval_floors`` (pre-gate blocks, allowlist match),
``approval_prompt`` (CLI prompt, plugin transports, MCP elicitation), ``approval_gateway_wait``
(blocking gateway round-trip), ``approval_smart`` (guardian LLM), ``approval_human_wait``.
Leaves read facade-owned state (``_lock``, queues, denial breaker) back through ``approval.gate`` at
call time; sibling-defined names are imported from their defining module.
"""

from approval.detection.patterns import (
    _SCAN_INCOMPLETE_DESCRIPTION,
    detect_content_rule_keys,
    detect_dangerous_command,
    hardline_scan_incomplete,
)


def _command_findings(command: str) -> list[tuple[str, str]]:
    """``[(pattern_key, description)]`` that each need their own consent; empty when clean. The first
    match plus every content-level rule (credential upload, invisible Unicode), so an approved
    pipe-to-shell cannot wave through the credential upload in the same command; overlapping verb
    rules keep the first key only. A command the hardline scan could not read to the end also
    carries the scan-incomplete finding, so a remembered grant for its first match cannot run it."""
    is_dangerous, pattern_key, description = detect_dangerous_command(command)
    if not is_dangerous:
        return []
    findings = [(pattern_key, description)] + [
        (key, key) for key in detect_content_rule_keys(command) if key != pattern_key]
    if pattern_key != _SCAN_INCOMPLETE_DESCRIPTION and hardline_scan_incomplete(command):
        findings.append((_SCAN_INCOMPLETE_DESCRIPTION, _SCAN_INCOMPLETE_DESCRIPTION))
    return findings

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
