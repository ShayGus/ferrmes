//! Turns of members on other gateways. This gateway sends the turn over HTTP with a permit, keeps a receipt of it, and
//! asks for its result. A turn that perhaps reached the other gateway never starts a second time under another key.

pub(in crate::gateway::automation) mod client;
pub(in crate::gateway::automation) mod http;
pub(in crate::gateway::automation) mod poll;
pub(in crate::gateway::automation) mod transport;

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "binding",
    "client",
    "clock",
    "receipt_store",
    "route",
    "store",
];
