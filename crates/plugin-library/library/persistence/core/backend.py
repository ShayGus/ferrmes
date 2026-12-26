# Copied from Hermes Agent v1.0.8, file persistence/core/backend.py.
# Copyright (c) 2025 Nous Research. MIT License: see HERMES-LICENSE.
# copy_library.py made this file. Do not change it by hand.
"""What a backend presents to the assembly.

A backend is assembled over the stores it serves and opens one store handle per profile through ``PersistenceBackend.open(scope)``. The handle carries one named repository attribute per capability, each declared on ``PersistenceStore`` with its protocol, the backend's declared capabilities and the awaitable view ``aio``; no verb takes a scope. The admin doors answer the physical admin capability, or ``AdminUnsupported`` on a backend without it.
"""

from __future__ import annotations

from typing import Protocol, runtime_checkable
from ..authority.admissions import AdmissionRepository
from ..authority.bindings import SessionBindingRepository
from ..authority.coordination import CoordinationRepository
from ..authority.runtime import SessionRuntimeRepository
from ..conversation.lineage import LineageRepository
from ..conversation.messages import MessageRepository
from ..conversation.search import SessionSearch
from ..conversation.sessions import SessionRepository
from ..conversation.usage import UsageAnalytics, UsageRepository
from ..gateway.hosted_rooms import (
    HostedRoomAttachmentRepository,
    HostedRoomDriverRepository,
    HostedRoomPeerRepository,
    HostedRoomPolicyRepository,
    HostedRoomReplicaRepository,
    HostedRoomRepository,
)
from ..gateway.routing import RoutingRepository
from ..housekeeping.maintenance import SessionMaintenance
from ..housekeeping.profile_identity import ProfileIdentityRepository
from ..housekeeping.state_meta import StateMetaRepository
from ..workers.executions import WorkerExecutionRepository
from .aio import AwaitableStore
from .capabilities import PersistenceCapabilities
from .context import ProfileScope
from .health import StorageHealth


@runtime_checkable
class PersistenceStore(Protocol):
    """One store handle bound to one profile: its repositories as named attributes beside these facts."""

    scope: ProfileScope
    read_only: bool
    capabilities: PersistenceCapabilities
    aio: AwaitableStore
    health: StorageHealth
    sessions: SessionRepository
    messages: MessageRepository
    lineage: LineageRepository
    search: SessionSearch
    usage: UsageRepository
    usage_analytics: UsageAnalytics
    admissions: AdmissionRepository
    runtime: SessionRuntimeRepository
    bindings: SessionBindingRepository
    coordination: CoordinationRepository
    routing: RoutingRepository
    hosted_rooms: HostedRoomRepository
    hosted_room_peers: HostedRoomPeerRepository
    hosted_room_replicas: HostedRoomReplicaRepository
    hosted_room_driver: HostedRoomDriverRepository
    hosted_room_policy: HostedRoomPolicyRepository
    hosted_room_attachments: HostedRoomAttachmentRepository
    worker_executions: WorkerExecutionRepository
    maintenance: SessionMaintenance
    state_meta: StateMetaRepository
    profile_identity: ProfileIdentityRepository

    def serves_same_store(self, other: PersistenceStore) -> bool:
        """Whether ``other`` serves the same store as this handle, the same generation of it included: a write through
        either is read through the other. False for another profile's store, and once the store was replaced under
        one of the two handles (the older one stays on the generation it held)."""
        ...

__import__("ferrmes_library").watch(__name__)  # a name that is not here gives an error with its full name
