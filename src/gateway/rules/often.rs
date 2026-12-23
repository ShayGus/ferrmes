//! Functions that Rust has, and that the running gateway still leaves to Python.
//!
//! A message between Python and Rust costs about 0.2 milliseconds. These functions are small, and Python calls them many
//! times for one answer, so Rust would make each answer slower. The tests of Hermes check the Rust ones. When the
//! callers of a function are in Rust, it goes out of this list. `test-kit/measure.py --calls` shows what belongs here.

pub(super) const OFTEN: &[&str] = &[
    "gateway.authz_mixin:GatewayAuthorizationMixin._authorization_home_for_source",
    "gateway.authz_mixin:GatewayAuthorizationMixin._delivery_adapter_for",
    "gateway.authz_mixin:GatewayAuthorizationMixin._intake_adapter_for",
    "gateway.authz_mixin:GatewayAuthorizationMixin._names_receiving_bot",
    "gateway.authz_mixin:GatewayAuthorizationMixin._primary_adapters",
    "gateway.authz_mixin:GatewayAuthorizationMixin._transport_owner",
    "gateway.bot_peer_notices:automatic_notices_allowed",
    "gateway.owner_identity:same_owner",
    "gateway.platforms.base:_platform_name",
    "gateway.platforms.base:_reply_anchor_for_event",
    "gateway.platforms.base:_thread_metadata_for_event",
    "gateway.platforms.base:_thread_metadata_for_source",
    "gateway.response_filters:display_kind_for_event",
    "gateway.response_filters:display_metadata_for_event",
    "gateway.response_filters:persisted_user_metadata_for_event",
    "gateway.session:SessionEntry.to_dict",
    "gateway.session:SessionSource.to_dict",
    "gateway.session:_session_key_namespace",
    "gateway.session:build_session_key",
    "gateway.session_dm_threads:dm_thread_key_source",
    "gateway.session_dm_threads:telegram_extra_for",
    "gateway.session_identity:identity_of",
    "gateway.session_route_identity:_canonical",
    "gateway.session_route_identity:_named_entry",
    "gateway.session_route_identity:resolved_route",
    "gateway.session_route_identity:same_route",
    "gateway.slash_commands:GatewaySlashCommandsMixin._cached_agent_for",
    "gateway.slash_commands:GatewaySlashCommandsMixin._resident_agent_for",
    "gateway.status:_get_process_start_time",
    "gateway.status:_utc_now_iso",
    "gateway.status:parse_active_agents",
];
