# Copied from Hermes Agent v1.0.8, file hermes_scope.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""The runtime scope: which tenant, agent and actor the current activity serves.

Import-safe, stdlib-only, like ``hermes_constants``. Binding and deriving profile state from a
scope lives in ``agent/runtime_scope.py``; this module holds only the values and the context-local
slot, so ``hermes_constants``, ``agent.secret_scope`` and ``terminal_backends.terminal_scope`` can ask "is a
scope bound, and for which agent?" without importing anything heavier.

Every activity a gateway runs for a profile binds a :class:`Scope`: a turn, cache eviction, a
cron tick, a notifier, a deferred callback. A turn binds a :class:`TurnScope`, which adds the
session, the turn and the turn's :class:`Fence`. The actor is always present: the person a turn
serves, or a :class:`System` reason for work no person started. Every scope also names the agent's
owner (one :class:`Principal` for a personal agent, one :class:`Group` for a shared one) and
whether the activity may administer the agent. On a local install the tenant is
:data:`LOCAL_TENANT`, the agent is the profile home path, the actor and owner are
:data:`LOCAL_OWNER`, and it may administer.

The scope and the profile state readers use (the ``HERMES_HOME`` override behind
``get_hermes_home()``, the secret mapping behind ``get_secret()``, the terminal policy) are ONE
immutable :class:`ScopeState` in one context variable, so they cannot drift apart. A bind is one
change to that value; a reset removes its change and replays the later ones, dropping any made
inside a scope the result no longer has (:func:`pop_state`). An out-of-order, repeated or stale
reset therefore lands on a state whole binds produce, never one profile's home next to another's
secrets. Whether a change is allowed while a scope is bound (another profile moves the whole
scope; a hosted scope refuses) is decided in ``agent/runtime_scope.py``.
"""

from __future__ import annotations

from contextvars import copy_context
from dataclasses import dataclass, field, replace
from typing import Callable, ParamSpec, TypeVar, cast

_P = ParamSpec("_P")
_R = TypeVar("_R")
LOCAL_TENANT = "local"


@dataclass(frozen=True)
class Principal:
    """A person: the member of a tenant an activity acts for."""

    id: str

    def __post_init__(self) -> None:
        if not isinstance(self.id, str) or not self.id:
            raise ValueError("Principal.id must be a non-empty string")


@dataclass(frozen=True)
class System:
    """Work no person started (boot probes, config reloads): names why it runs."""

    reason: str

    def __post_init__(self) -> None:
        if not isinstance(self.reason, str) or not self.reason:
            raise ValueError("System.reason must be a non-empty string")


@dataclass(frozen=True)
class Group:
    """A set of a tenant's principals that owns shared agents. Membership lives with the identity
    provider, not here: a scope carries only what the signed claim granted."""

    id: str

    def __post_init__(self) -> None:
        if not isinstance(self.id, str) or not self.id:
            raise ValueError("Group.id must be a non-empty string")


Actor = Principal | System
Owner = Principal | Group
# The single user of a local install. Local installs have one person, so every local activity
# acts for them; a shared deployment resolves the actor from the signed inbound frame instead.
LOCAL_OWNER = Principal("owner")


def _positive_int(value: object, what: str) -> None:
    if type(value) is not int or value < 1:
        raise ValueError(f"{what} must be a positive int")


@dataclass(frozen=True)
class Fence:
    """The lease a turn runs under: the owner epoch of the replica that claimed it and the
    session's runtime generation at the claim. A store checks it against the session's current
    lease on every write the turn makes, so a superseded owner's late write is rejected."""

    epoch: int
    generation: int

    def __post_init__(self) -> None:
        _positive_int(self.epoch, "Fence.epoch")
        _positive_int(self.generation, "Fence.generation")


_UNSET_OWNER: Owner = cast(Owner, None)
_UNSET_ADMIN: bool = cast(bool, None)


@dataclass(frozen=True)
class Scope:
    """Who an activity serves: ``(tenant, agent, actor)``, plus the agent's owner and whether the
    activity may administer the agent (its keys, settings, plugins, cron, deletion). Any turn,
    administering or not, still updates the agent's memory and skills.

    ``owner`` and ``can_administer`` are keyword-only. A local scope may omit them: the owner is
    the local person (the actor when it is a person, else :data:`LOCAL_OWNER`) and it may
    administer. A hosted scope must name both, as its identity verifier read them from a signed
    claim; who administers is decided there (in Hermes Cloud: a personal agent's owner, and the
    org's owners and admins for an agent owned by the org or a group), never here."""

    tenant: str
    agent: str
    actor: Actor
    owner: Owner = field(default=_UNSET_OWNER, kw_only=True)
    can_administer: bool = field(default=_UNSET_ADMIN, kw_only=True)

    def __post_init__(self) -> None:
        if not isinstance(self.tenant, str) or not self.tenant:
            raise ValueError("Scope.tenant must be a non-empty string")
        if not isinstance(self.agent, str) or not self.agent:
            raise ValueError("Scope.agent must be a non-empty string")
        if not isinstance(self.actor, (Principal, System)):
            raise TypeError("Scope.actor must be a Principal or a System")
        if self.owner is None or self.can_administer is None:
            if not self.is_local:
                raise ValueError("a hosted Scope must name its owner and whether it may administer")
            if self.owner is None:
                object.__setattr__(self, "owner", self.actor if isinstance(self.actor, Principal) else LOCAL_OWNER)
            if self.can_administer is None:
                object.__setattr__(self, "can_administer", True)
        if not isinstance(self.owner, (Principal, Group)):
            raise TypeError("Scope.owner must be a Principal or a Group")
        if type(self.can_administer) is not bool:
            raise TypeError("Scope.can_administer must be a bool")

    @property
    def is_local(self) -> bool:
        return self.tenant == LOCAL_TENANT

    def home(self) -> str | None:
        """The profile home this scope's state lives in: the agent path on a local install.

        ``None`` for a hosted scope, whose state lives behind the storage ports rather than in a
        directory."""
        return self.agent if self.is_local else None

    def for_turn(self, session: str, turn: str, fence: Fence) -> TurnScope:
        """This scope as one turn of *session*, run under *fence*."""
        return TurnScope(self.tenant, self.agent, self.actor, session, turn, fence,
                         owner=self.owner, can_administer=self.can_administer)


@dataclass(frozen=True)
class TurnScope(Scope):
    """A :class:`Scope` for one turn: adds the session the turn belongs to, the turn id and the
    :class:`Fence` it was claimed under."""

    session: str
    turn: str
    fence: Fence

    def __post_init__(self) -> None:
        Scope.__post_init__(self)
        if not isinstance(self.session, str) or not self.session:
            raise ValueError("TurnScope.session must be a non-empty string")
        if not isinstance(self.turn, str) or not self.turn:
            raise ValueError("TurnScope.turn must be a non-empty string")
        if not isinstance(self.fence, Fence):
            raise TypeError("TurnScope.fence must be a Fence")

    def for_turn(self, session: str, turn: str, fence: Fence) -> TurnScope:
        return replace(self, session=session, turn=turn, fence=fence)


def carry(fn: Callable[_P, _R]) -> Callable[_P, _R]:
    """Wrap *fn* to run in a fresh copy of the caller's ``contextvars`` context.

    Threads and executor workers do not inherit the caller's bound :class:`ScopeState`; wrapping a
    target or callback with ``carry(fn)`` preserves the bound profile home, secrets, and terminal
    policy across thread hops and stays safe to invoke repeatedly.
    """
    captured = copy_context()

    def _run(*args: _P.args, **kwargs: _P.kwargs) -> _R:
        return captured.copy().run(fn, *args, **kwargs)

    return _run

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
