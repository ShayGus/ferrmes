# Copied from Hermes Agent v1.0.8, file agent/shell_hooks/__init__.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Shell-script hooks: ``hooks:`` config -> first-use consent per ``(event, command)`` -> callbacks on
the plugin hook manager, so every ``invoke_hook()`` site dispatches to the scripts. Stdin carries a
JSON payload ``{hook_event_name, tool_name, tool_input, session_id, cwd, profile, extra}``; stdout may
return ``{"decision"|"action": "block"|"modify", ...}`` / ``{"context": ...}``. Exit code 2 blocks a
``pre_tool_call`` even without JSON (Claude Code / Cursor). Fail open unless ``fail_closed``.

The names below are the cross-package surface. Modules:

- ``spec``: ``ShellHookSpec`` and the ``hooks:`` parser.
- ``wire``: the stdin payload and the per-event stdout directive parsers.
- ``spawn``: the single subprocess site.
- ``runner``: the per-firing callback and its failure semantics.
- ``consent``: the allowlist, the first-use prompt, the opt-in channels, script facts for the CLI.
- ``registry``: registration on the hook manager, the gateway resync, launch/process opt-ins.
- ``rewake``: ``async_rewake`` hooks, run in the background, that wake their session on exit 2.
"""

from agent.shell_hooks.consent import allowlist_entry_for, script_is_executable
from agent.shell_hooks.spec import iter_configured_hooks

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
