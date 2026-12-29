"""The calls of a turn into the plugins of its home. `turn.rs` uses them.

`ferrmes_library` has to be imported before.
"""

import asyncio
import contextvars
from collections.abc import Callable
from concurrent.futures import Future

from ferrmes_library import HOME
from hermes_cli.plugins import (  # noqa: F401 - Rust calls them in a turn
    ainvoke_hook, has_hook, has_middleware, hook_unused_nowait, invoke_hook)

# The mark of the turn that this code runs in.
_TURN: contextvars.ContextVar[object] = contextvars.ContextVar("ferrmes_turn", default=None)


class Turn:
    """The context variables of one turn. A value that a plugin sets in one call is there in the next one."""

    def __init__(self, home: str, variables: contextvars.Context | None = None):
        self.home = home
        self.variables = contextvars.Context() if variables is None else variables
        self.variables.run(HOME.set, home)
        self.mark = object()
        self.variables.run(_TURN.set, self.mark)

    def copy(self) -> Turn:
        return Turn(self.home, self.variables.copy())

    def run(self, function: Callable, arguments: tuple, values: dict | None) -> object:
        # A plugin can call back in the middle of a call, such as from the middleware around a request. Python refuses to
        # enter the same variables again. In a thread for a function with a time limit they are a copy, as in Hermes.
        if _TURN.get() is self.mark:
            return function(*arguments, **(values or {}))
        return self.variables.run(function, *arguments, **(values or {}))

    def start(self, event_loop: asyncio.AbstractEventLoop, function: Callable, arguments: tuple, values: dict) -> Future:
        """Runs an `async` function on a loop that runs in another thread."""
        async def in_turn() -> object:
            # `run_coroutine_threadsafe` itself gives the function only a copy of the variables.
            return await event_loop.create_task(function(*arguments, **values), context=self.variables)

        return asyncio.run_coroutine_threadsafe(in_turn(), event_loop)
