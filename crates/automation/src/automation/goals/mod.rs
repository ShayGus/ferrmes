//! The goal of a chat, its heartbeat, and the prompts that it repeats.

pub(super) mod after;
pub(super) mod beats;
pub(super) mod judge;
pub(super) mod managers;
pub(super) mod notices;
pub(super) mod repeat;
pub(super) mod restore;

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "adapter",
    "agent_result",
    "authority",
    "default_home",
    "entry",
    "event",
    "load",
    "manager",
    "mgr",
    "row",
    "runner",
    "self",
    "session_entry",
    "source",
    "state",
    "store",
    "warned_no_route",
    "watch",
];
