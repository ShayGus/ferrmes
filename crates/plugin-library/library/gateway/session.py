# Copied from Hermes Agent v1.0.8, file gateway/session.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Gateway session management: message sources, the persisted routing index (SessionStore),
explicit resets and the dynamic "Current Session Context" system prompt section."""

import asyncio
from dataclasses import dataclass, field
from typing import Optional, Any
from .config import Platform

_CHAT_TYPE_PREFIX = {"group": "group: ", "channel": "channel: "}


@dataclass
class SessionSource:
    """Where a message originated: routes responses, feeds the system-prompt
    context block, and records origin for cron delivery."""
    platform: Platform
    chat_id: str
    chat_name: Optional[str] = None
    chat_type: str = "dm"  # "dm", "group", "channel", "thread"
    user_id: Optional[str] = None
    user_name: Optional[str] = None
    thread_id: Optional[str] = None  # forum topics, Discord threads, etc.
    chat_topic: Optional[str] = None  # channel topic/description (Discord, Slack)
    user_id_alt: Optional[str] = None  # platform-specific stable alt ID (Signal UUID, Feishu union_id)
    chat_id_alt: Optional[str] = None  # Signal group internal ID
    is_bot: bool = False  # message author is a bot/webhook (Discord)
    _transport_adapter_ref: Any = field(default=None, init=False, repr=False, compare=False)
    # Platform-neutral SCOPE discriminator (Discord guild / Slack workspace / Matrix server) driving
    # isolation. ``guild_id`` is a deprecated alias: both written, ``scope_id`` wins on read.
    scope_id: Optional[str] = None
    guild_id: Optional[str] = None
    parent_chat_id: Optional[str] = None  # parent channel when chat_id is a thread
    message_id: Optional[str] = None  # triggering message (pin/reply/react)
    role_authorized: bool = False  # adapter granted access via role, not user ID
    # Multiplex profile this message routes to (None => active/default); namespaces the key.
    profile: Optional[str] = None
    # Transport-local fail-closed signal: explicit profile route whose target is not served.
    profile_route_rejected: bool = field(default=False, repr=False, compare=False)
    # Discord auto-thread metadata: explicit so pre-existing/renamed threads are never renamed.
    auto_thread_created: bool = False
    auto_thread_initial_name: Optional[str] = None
    # Discord auto-thread continuity: the thread id a CHANNEL message WILL be delivered into, so
    # the initiating message and later in-thread follow-ups share ONE session.
    prospective_thread_id: Optional[str] = None
    # The adapter declares this chat's session shared by every participant even though the
    # sender id is kept (Telegram observe mode: commands keep user_id for slash access checks).
    shared_session: bool = False
    # Wire-INVISIBLE trust signal (never in to_dict/from_dict, so a peer cannot forge it): came
    # over the authenticated relay WebSocket. ``platform`` is the UNDERLYING platform, not
    # ``relay``, so authz must key upstream trust off THIS flag.
    delivered_via_upstream_relay: bool = False
    # Wire-INVISIBLE: the key of a conversation its chat moved past, still run from the apps
    # (gateway/session_detached.py). It replaces the chat's key, so nothing keyed by route reaches
    # the chat's current conversation, and delivery goes nowhere.
    detached_route: Optional[str] = field(default=None, repr=False, compare=False)

    def __post_init__(self) -> None:
        # Mirror scope_id/guild_id onto each other (scope_id wins) so readers of EITHER agree.
        if self.scope_id is None and self.guild_id is not None:
            self.scope_id = self.guild_id
        elif self.scope_id is not None:
            self.guild_id = self.scope_id

    @staticmethod
    def _describe(chat_type: str, user_label: str, chat_label: str) -> str:
        if chat_type == "dm":
            return f"DM with {user_label}"
        return f"{_CHAT_TYPE_PREFIX.get(chat_type, '')}{chat_label}"

    @property
    def description(self) -> str:
        """Human-readable description of the source."""
        if self.platform == Platform.LOCAL:
            return "CLI terminal"
        user, chat = self.user_name or self.user_id or "user", self.chat_name or self.chat_id
        desc = self._describe(self.chat_type, user, chat)
        return f"{desc}, thread: {self.thread_id}" if self.thread_id else desc

    # Wire layout (order matters for byte-stable JSON): always-present, then truthy-only
    # optionals around the dual-written scope pair.
    _ALWAYS_FIELDS = ("chat_id", "chat_name", "chat_type", "user_id", "user_name", "thread_id", "chat_topic")
    _OPTIONAL_PRE_SCOPE = ("user_id_alt", "chat_id_alt")
    _OPTIONAL_POST_SCOPE = ("parent_chat_id", "message_id", "profile")
    _OPTIONAL_TAIL = ("auto_thread_initial_name", "prospective_thread_id")

    def to_dict(self) -> dict[str, Any]:
        d = {"platform": self.platform.value}
        d.update((name, getattr(self, name)) for name in self._ALWAYS_FIELDS)

        def _optional(names) -> None:
            d.update((name, v) for name in names if (v := getattr(self, name)))

        _optional(self._OPTIONAL_PRE_SCOPE)
        # Dual-write scope_id + deprecated guild_id alias during the migration.
        scope = self.scope_id if self.scope_id is not None else self.guild_id
        if scope:
            d["scope_id"] = d["guild_id"] = scope
        _optional(self._OPTIONAL_POST_SCOPE)
        if self.auto_thread_created:
            d["auto_thread_created"] = True
        _optional(self._OPTIONAL_TAIL)
        if self.shared_session:
            d["shared_session"] = True
        return d

    from_dict = __import__("ferrmes_library").MissingMember()


_MAX_PROMPT_METADATA_CHARS = 240


def neutralize_untrusted_inline_text(value: Any, *, max_chars: int = _MAX_PROMPT_METADATA_CHARS) -> str:
    """Collapse untrusted text to a single inert line, unquoted.

    For inline call sites (e.g. a ``[Name]`` turn prefix) where JSON-quoting would visibly change
    rendering. Embedded newlines are the injection vector (a display name masquerading as a new
    markdown section); collapsing them keeps a normal value byte-identical, a hostile one inert.
    """
    text = str(value).replace("\r\n", "\n").replace("\r", "\n").replace("\n", " ")
    text = "".join(ch if ch >= " " or ch == "\t" else " " for ch in text)
    text = " ".join(text.split())
    if max_chars and len(text) > max_chars:
        text = text[: max_chars - 3] + "..."
    return text


def _session_key_namespace(profile: Optional[str]) -> str:
    """``agent:<ns>`` prefix for a session key: default/None profile → ``agent:main``
    (BYTE-IDENTICAL to every historical key); named profile → ``agent:<name>`` so two
    profiles serving the same chat never collide. A profile literally named ``main`` would
    otherwise produce the default's namespace and share every session (routing index, agent
    cache, store) with it, so it is marked ``main~``: ``~`` is outside the profile-id alphabet,
    so the marked form can never be another profile's id."""
    if not profile or profile == "default":
        return "agent:main"
    return "agent:main~" if profile == "main" else f"agent:{profile}"


class AsyncSessionStore:
    """Async boundary for the synchronous, thread-safe SessionStore."""

    def __init__(self, store: "SessionStore") -> None:
        self._store = store

    def __getattr__(self, name: str):
        attr = getattr(self._store, name)
        if not callable(attr):
            return attr

        async def _offloaded(*args, **kwargs) -> Any:
            return await asyncio.to_thread(attr, *args, **kwargs)

        return _offloaded

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
