# Copied from Hermes Agent v1.0.8, file tools/context.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""What a running tool call can ask Hermes, read from the thread or context it runs on.

**Interruption.** Interrupt signaling is per thread, so interrupting one agent session does not
kill tools in other sessions (the gateway runs many agents in one process). The agent passes its execution thread id to set_interrupt(); tools call
is_interrupted(), which checks the CURRENT thread.

**Hosted scope.** What a hosted scope may run is an allowlist of tools and one switch for
host-state features. In a hosted scope nothing tenant-supplied may execute on this host or touch its filesystem, and no
agent may read or write state this host keeps for its profile. Two decisions enforce that. Each is
made in one function and is deny-by-default, so a new tool or feature stays off in a hosted scope
until someone shows it acts only through the agent's sandbox:

* :func:`hosted_tool_refusal` — a tool runs in a hosted scope only if it is on
  :data:`HOSTED_TOOL_ALLOWLIST`, the tools whose every effect goes through the agent's own sandbox
  (``terminal_backends.hosted_scope``). Everything else (memory, recall, todo, vision, browser, web,
  MCP, connectors, catalog, delegation, skills, cron, ...) is refused before its handler. The agent
  loop asks once per call, in ``agent.tool_executor._dispatch_authorized_once``: the one function every
  sequential, concurrent and batched call goes through, whatever executes it (inline agent tools,
  memory-provider and context-engine tools, the registry, connectors). The execution primitives also
  ask, for callers outside the loop: ``ToolRegistry.dispatch`` (execute_code RPC, the session kernel,
  the MCP bridge, plugin ``dispatch_tool``), the inline-executor table and connector dispatch.
* :func:`host_feature_enabled` — the agent features outside tool dispatch that read or write this
  host's state for the profile, or run here (:data:`HOST_FEATURES`). Every one is off in a hosted
  scope; each site asks this one function. They come back per agent through storage ports.

A local install (no scope, or a local one) is untouched: neither set is consulted, and every
function here answers "allowed", with one exception. The features that start a command the profile's
own files name (:data:`RUNS_PROFILE_COMMANDS`) are also off while a plugin runs this process's
profile elsewhere (``hermes_cli.profiles_run_elsewhere``): that backend writes those files and starts
the commands itself, so no host process does, whichever command asks (``hermes hooks test``,
``hermes mcp test``, a process that was already running when the profile was marked).

**Worker threads.** A bare ``threading.Thread`` / ``ThreadPoolExecutor`` worker starts with an empty
``contextvars.Context`` and no thread-local approval/sudo callbacks, so tool dispatch inside it
silently loses the approval ContextVars (gateway sessions then auto-approve dangerous commands)
and the CLI callbacks (``prompt_dangerous_approval`` cannot reach the user, GHSA-qg5c-hvr5-hjgr).
Call :func:`propagate_context_to_thread` **on the parent thread** (it snapshots at call time) and
use the result as the worker target; callbacks are installed for the worker's lifetime and
always cleared on exit.

**Coroutines.** ``run_async`` runs a coroutine from sync code on a loop that stays open (never
``asyncio.run`` per call): cached httpx/AsyncOpenAI clients stay bound to a live loop, so their GC
cleanup can't hit "Event loop is closed". The main thread shares one loop; worker threads own
thread-local loops.

**Progress.** Live progress from inside a running tool call (MCP ``notifications/progress``) goes
onto the agent's ``tool_progress_callback`` as ``tool.progress`` events. The executor binds a relay for each dispatched call (``bound_tool_progress``); a tool reads it on its
own thread with ``current_tool_progress()`` and may invoke the result from any thread (the MCP client
fires it on the MCP event loop). Emission is throttled per call so a chatty server cannot flood the
UI; the first update and the one reaching ``total`` always pass.

**Call identity.** ``CallIds`` holds the ids of one tool call for hooks and middleware.
"""

from __future__ import annotations


class ToolNotStarted(RuntimeError):
    """Raised by ``before_tool_handler`` to keep a handler from starting: an expected refusal the model
    reads as the call's result, not a dispatch crash."""

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
