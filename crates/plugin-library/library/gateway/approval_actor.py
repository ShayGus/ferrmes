# Copied from Hermes Agent v1.0.8, file gateway/approval_actor.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Who may answer a pending exec approval from a messaging chat.

An approval belongs to the user whose message started the turn that raised it.
``approval.gateway_wait`` records ``requester_id`` / ``requester_name`` and the
profile's ``approvals.approvers`` on the pending entry (in the turn's profile scope).
In a shared chat any admitted member sees the Allow/Deny buttons, so every surface
that resolves an approval from a chat event (button callbacks, reactions, relay prompt
responses) asks :func:`approval_refusal` first; ``/approve`` and ``/deny`` use
:func:`answerable_request_ids` and resolve exactly the ids it checked.

``approvals.approvers`` defaults to ``["*"]``: any admitted member answers, as before.
Narrowing it (``[]``, or a list of chat user ids) is the opt-in: then only the requester,
the listed ids and the platform's admins of the approval's chat scope (``allow_admin_from`` in a
DM, ``group_allow_admin_from`` in a group, as for slash commands) answer.

Under the default the chat's slash policy fills in: answering an approval IS ``/approve`` /
``/deny`` and answering a slash-command confirmation runs that command, so where the scope sets an
admin list (``allow_admin_from``) only someone allowed to run that command there (an admin, or
``user_allowed_commands``) answers, whichever way they answer. A narrowed ``approvers`` is the
explicit approval setting and takes precedence. Clarify answers run no command. Host surfaces (CLI,
TUI, Desktop, the API server and the session authority's ``session:approve`` principals) answer as
the host and never come through here.

The other prompts a chat member can answer for someone else follow the same rule through the same
:func:`may_answer`: a slash-command confirmation (:func:`slash_confirm_refusal`) and the agent's
clarify question (:func:`clarify_refusal`), each recording its authority when raised.
"""

from __future__ import annotations

from typing import Any, Iterable, Optional

# Refusal "name" of an entry with no requester recorded; ``refusal_text`` words it as admins-only.
_NO_REQUESTER = "\0no-requester"
# Refusal "name" prefix when the chat's slash policy refused the answer's command (``+ command``).
_ADMIN_ONLY = "\0admin-only:"


def _refusal(authority: dict, actor_id: Any, admin_ids: Any, extra: Any, commands: tuple[str, ...],
             admitted: bool) -> Optional[str]:
    """:func:`may_answer`'s decision: ``None`` when allowed, else what the refusal names, taken from
    the check that failed: the answer's admin-only command when the slash policy refused it, else the
    requester."""
    from gateway.slash_access import SlashAccessPolicy, _coerce_id_list, policy_for_chat_type

    actor = str(actor_id or "").strip()
    if extra is not None:
        policy = policy_for_chat_type(extra, authority.get("chat_type"))
    elif isinstance(admin_ids, SlashAccessPolicy):
        policy = admin_ids
    else:
        policy = SlashAccessPolicy(False, frozenset(str(a) for a in admin_ids), frozenset())
    approvers = _coerce_id_list(authority.get("approvers"))
    if authority.get("approvers_only") is True and commands:
        # A requester (including a peer bot) is not implicitly an approver.
        # A wildcard is not an explicit approver list. Any admitted sender may
        # deny; a sender no allowlist admitted (``admitted=False``) needs to be
        # a listed approver or admin even to deny, as without this mode.
        # ``_refusal`` returns a refusal name, not a bool: None means allowed.
        if commands == ("deny",) and admitted:
            return None if actor else _NO_REQUESTER
        if actor and "*" not in approvers and (
            actor in approvers or actor in policy.admin_user_ids
        ):
            return None
        return _NO_REQUESTER
    if "*" in approvers:
        if commands and policy.enabled and not any(policy.can_run(actor or None, c) for c in commands):
            return _ADMIN_ONLY + commands[0]
        if admitted:
            return None
    requester = str(authority.get("requester_id") or "")
    if actor and (actor == requester or actor in approvers or actor in policy.admin_user_ids):
        return None
    return str(authority.get("requester_name") or requester or _NO_REQUESTER)


def _authority_refusal(authority: Any, actor_id: Any, admin_ids: Any, extra: Any,
                       commands: tuple[str, ...] = (), admitted: bool = True) -> Optional[str]:
    # An empty authority ({}) records no restriction: anyone admitted answers, as on main. An
    # unadmitted sender (``may_answer``'s ``admitted``) needs a recorded requester to match.
    if not authority or not isinstance(authority, dict):
        return None if admitted else _NO_REQUESTER
    return _refusal(authority, actor_id, admin_ids, extra, commands, admitted)


def picker_refusal(on_selected: Any, actor_id: Any, *, extra: Any = None) -> Optional[str]:
    """``None`` when *actor_id* may use the picker card whose selection callback is *on_selected*;
    otherwise the opener's name for :func:`refusal_text`. The gateway sets the opener's
    :func:`opener_authority` on the callback as ``prompt_authority``, so every adapter's picker
    state already carries it; a callback without one is never refused. Adapters pass their
    platform ``extra`` block (its admins answer any card of that chat scope)."""
    return _authority_refusal(getattr(on_selected, "prompt_authority", None), actor_id, (), extra)


def update_prompt_refusal(actor_id: Any, *, admin_ids: Iterable[str] = (), extra: Any = None) -> Optional[str]:
    """:func:`picker_refusal` for the pending ``/update`` Yes/No prompt: the authority ``/update``
    recorded in its pending marker. No marker or no authority in it is never refused."""
    import json

    from hermes_constants import get_process_hermes_home  # where /update wrote it (gateway.run._hermes_home)

    for name in (".update_pending.claimed.json", ".update_pending.json"):
        try:
            marker = json.loads((get_process_hermes_home() / name).read_text(encoding="utf-8-sig"))
        except (OSError, ValueError):
            continue
        return _authority_refusal(marker.get("authority") if isinstance(marker, dict) else None, actor_id, admin_ids, extra)
    return None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
