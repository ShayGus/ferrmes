//! The webhooks: a service sends an event with an HTTP request, and the agent works on it. It is
//! `gateway/platforms/webhook*.py` of Hermes.

pub(super) mod adapter;
pub(super) mod batch;
pub(super) mod batcher;
pub(super) mod coalesce;
pub(super) mod coalescer;
pub(super) mod delivery;
pub(super) mod filters;
pub(super) mod identity;
pub(super) mod ingress;
pub(super) mod listener;
pub(super) mod mcp;
pub(super) mod replay;
pub(super) mod request;
pub(super) mod routes;
pub(super) mod seen;
pub(super) mod send;
pub(super) mod signature;
pub(super) mod template;
pub(super) mod work;
