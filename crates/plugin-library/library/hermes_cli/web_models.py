# Copied from Hermes Agent v1.0.8, file hermes_cli/web_models.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""Pydantic request/response models for the Hermes dashboard web server."""

from __future__ import annotations

from typing import Any, Literal, Optional
from pydantic import BaseModel, ConfigDict, Field, StrictBool, StrictInt


class EnvVarUpdate(BaseModel):
    key: str
    value: str
    profile: Optional[str] = None
    # Bearer for the OPENAI_BASE_URL connectivity probe (auth-gated /v1/models otherwise looks
    # "reachable but empty"); ignored by plain PUT /api/env.
    api_key: str = ""
    # Sent by the Desktop's provider-connection forms: a key a tool panel also asks for (Gemini,
    # xAI...) then still counts as a provider setup in shared metrics.
    provider_setup: bool = False


class EnvVarDelete(BaseModel):
    key: str
    profile: Optional[str] = None


class EnvVarReveal(EnvVarDelete):
    pass


class CustomEndpointModelDetail(BaseModel):
    """One ``/v1/models`` row with the routing metadata a gateway may advertise on a
    reasoning alias (``gpt-5.6-sol-high`` → ``gpt-5.6-sol`` @ ``high``). See #93622."""
    id: str
    canonical_model: Optional[str] = None
    reasoning_effort: Optional[str] = None


class CustomEndpointUpdate(BaseModel):
    id: str = ""
    name: str
    base_url: str
    model: str
    api_key: Optional[str] = None
    # Same choices as the CLI's custom-provider setup; "" = auto-detect at runtime.
    # None (older UI payload) leaves a hand-written api_mode alone.
    api_mode: Optional[Literal["", "chat_completions", "codex_responses", "anthropic_messages"]] = None
    context_length: Optional[int] = None
    discover_models: bool = True
    make_default: bool = False
    models: Optional[list[str]] = None
    model_details: Optional[list[CustomEndpointModelDetail]] = None


class ProjectMembershipEdit(BaseModel):
    """Explicit tri-state project membership update on ``PATCH /api/sessions/{id}``."""
    model_config = ConfigDict(extra="forbid")
    state: Literal["assigned", "detached", "auto"]
    project_id: Optional[str] = None


class SessionRename(BaseModel):
    request_id: Optional[str] = None
    expected_revision: Optional[StrictInt] = Field(None, ge=0)
    expected_generation: Optional[StrictInt] = Field(None, ge=0)
    title: Optional[str] = None
    archived: Optional[StrictBool] = None
    hidden: Optional[StrictBool] = None  # also used by cross-profile reconciliation
    pinned: Optional[StrictBool] = None  # durable "keep" (Desktop pins); exempt from auto_archive
    # Read-state watermark (sessions.last_read_at): True = unread, False = read now, None = leave.
    unread: Optional[StrictBool] = None
    project_membership: Optional[ProjectMembershipEdit] = None
    profile: Optional[str] = None  # session owned by another profile (opens its state.db)


class CronJobCreate(BaseModel):
    paused: StrictBool = False
    paused_reason: Optional[str] = None
    prompt: str = ""
    schedule: str
    name: str = ""
    deliver: str = "local"
    # Finite repeat count (runs N times then completes); None = unlimited. Accepts the
    # same user-facing strings the CLI accepts ('forever'/'once'/'3'). Normalization and
    # validation happen in cron.jobs.create_job via normalize_repeat_value — the shared
    # chokepoint with the CLI and update paths — so an unparseable value 400s there.
    repeat: Optional[int | str] = None
    skills: Optional[list[str]] = None
    model: Optional[str] = None
    provider: Optional[str] = None
    base_url: Optional[str] = None
    script: Optional[str] = None
    context_from: Optional[Any] = None
    enabled_toolsets: Optional[list[str]] = None
    workdir: Optional[str] = None
    no_agent: bool = False
    # Validated in cron.jobs.create_job (unknown IANA zone / out-of-range grace -> 400).
    timezone: Optional[str] = None
    grace_minutes: Optional[int | str] = None
    # Missed-run policy: true runs one catch-up, false skips; omitted follows the default.
    catch_up: Optional[StrictBool] = None
    # Header/footer wrapping: None inherits cron.wrap_response; a bool overrides it per job.
    wrap_response: Optional[StrictBool] = None

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
