# `invoke` and `Run` are from Hermes Agent v1.0.8, with small changes.
# Copyright (c) 2025 Nous Research. MIT License: see test-kit/HERMES-LICENSE.
"""The slash commands of the plugins. `commands.rs` calls these functions.

`ferrmes_library` has to be imported before.
"""

import asyncio
import contextvars
import inspect
import json
from collections.abc import Awaitable, Callable
from contextlib import suppress

from ferrmes_gateway_hooks import _LOOP, _call
from ferrmes_library import HOME
from ferrmes_plugin_manager import delivery_manager, home_scope

_KEYWORD_KINDS = (inspect.Parameter.POSITIONAL_OR_KEYWORD, inspect.Parameter.KEYWORD_ONLY)
# Only a handler that names it gets it, never one with `**kwargs`. A plugin of Hermes asks the model a question with it.
SIDE_QUESTION_TOKEN = "side_question_token"


def listed(home: str) -> list[tuple[str, str | None, str, bool]]:
    """The commands in the order of their registration: the name, the description, the hint, and whether it runs beside a
    turn. The description is None when it is no text."""
    with home_scope(home):
        commands = delivery_manager().last_commands()
    return [(name, command.description if isinstance(command.description, str) else None, command.args_hint,
             command.runs_beside_turn)
            for name, command in commands if command.handler and _can_be_typed(name)]


def _can_be_typed(name: str) -> bool:
    try:
        name.encode()
    except UnicodeEncodeError:  # half of a surrogate pair
        return False
    return True


def invoke(handler: Callable, raw_args: str, context: dict[str, object]) -> object:
    """Calls the handler with the text after the name, and with the values of `context` that its parameters name.

    Hermes: invoke_plugin_command in hermes_cli/plugin_command_dispatch.py.
    """
    try:
        parameters = list(inspect.signature(handler).parameters.values())
    except (TypeError, ValueError):
        return handler(raw_args)
    # The first parameter gets the text, whatever its name is.
    if parameters and parameters[0].kind is not inspect.Parameter.KEYWORD_ONLY:
        if parameters[0].kind is inspect.Parameter.POSITIONAL_OR_KEYWORD:
            context = {k: v for k, v in context.items() if k != parameters[0].name}
        parameters = parameters[1:]
    accepted = {p.name for p in parameters if p.kind in _KEYWORD_KINDS}
    if SIDE_QUESTION_TOKEN in accepted:
        context[SIDE_QUESTION_TOKEN] = None  # As in Hermes for a chat without a running agent.
    if any(p.kind is inspect.Parameter.VAR_KEYWORD for p in parameters):
        return handler(raw_args, **context)
    return handler(raw_args, **{k: v for k, v in context.items() if k in accepted})


class Run:
    """One call of a command. `run` works in the thread of its caller, and another thread can `cancel` it.

    Hermes: _hm_run_plugin_handler in gateway/run_inbound_hooks.py.
    """

    def __init__(self, home: str, name: str, raw_args: str, source: str, variables: dict[str, str]):
        """`source` is the place and the writer of the message, as the chat has them in `state.db`. `variables` are the
        `HERMES_SESSION_*` of the message."""
        self.home, self.name, self.raw_args, self.source, self.variables = home, name, raw_args, source, variables
        # Only the thread of the loop uses these two.
        self._task: asyncio.Task | None = None
        self._is_cancelled = False

    def run(self) -> str | None:
        """The answer for the chat. None: the command says nothing."""
        try:
            # A context of its own: what the handler sets there ends with it.
            return contextvars.Context().run(self._run)
        except asyncio.CancelledError:
            return None

    def _run(self) -> str | None:
        HOME.set(self.home)
        commands = dict(delivery_manager().last_commands())
        if self.name not in commands:
            raise LookupError(f"the plugin with /{self.name} is gone")
        context = {
            "source": self._bind(), "session_id": self.variables["HERMES_SESSION_ID"],
            "session_key": self.variables["HERMES_SESSION_KEY"], "platform": self.variables["HERMES_SESSION_PLATFORM"]}
        result = invoke(commands[self.name].handler, self.raw_args, context)
        if inspect.isawaitable(result):
            result, end = _call(self.home, self._wait_for, result) or (None, None)
            if end is not None:
                raise end
        return str(result) if result else None

    def _bind(self) -> object:
        """Sets the variables of the message for `get_session_env`, and gives the source as the class that Hermes has."""
        # Here, because this library is only for plugins that ask for it, and takes time.
        from gateway import session_context
        from gateway.config import Platform
        from gateway.session import SessionSource

        session_context._session_context_engaged = True
        for name, variable in session_context._VAR_MAP.items():
            if name in self.variables:
                variable.set(self.variables[name])
        source = json.loads(self.source)
        return SessionSource(**source | {"platform": Platform(source["platform"])})

    async def _wait_for(self, result: Awaitable) -> tuple[object, BaseException | None]:
        if self._is_cancelled:
            if inspect.iscoroutine(result):
                result.close()
            return None, None
        self._task = asyncio.current_task()
        try:
            return await result, None
        except (KeyboardInterrupt, SystemExit) as error:
            # As an error of the task it would end the loop, and the program, before the chat gets its answer.
            return None, error
        finally:
            self._task = None

    def cancel(self) -> None:
        """An `async` handler gets a CancelledError. Nothing can end another one."""
        with suppress(RuntimeError):  # The loop has ended already.
            _LOOP.call_soon_threadsafe(self._cancel)

    def _cancel(self) -> None:
        self._is_cancelled = True
        if self._task is not None:
            self._task.cancel()
