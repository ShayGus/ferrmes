//! Group chats of bots. A room has members and a log, and one gateway writes it. A member can be a bot of this
//! gateway or a bot of another one.

pub(super) mod checks;
pub(super) mod context;
pub(super) mod driver;
pub(super) mod files;
pub(super) mod forward;
pub(super) mod hosted;
pub(super) mod import;
pub(super) mod links;
pub(super) mod log;
pub(super) mod peers;
pub(super) mod plan;
pub(super) mod remote;
pub(super) mod replicas;
pub(super) mod server;
pub(super) mod service;
mod storage;
pub(super) mod work;

/// The error of all room functions. Its other classes come from this one.
const ROOM_ERROR: &str = "persistence.gateway.hosted_rooms:HostedRoomError";

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "authorities",
    "authority",
    "claims",
    "record",
    "record_type",
    "service",
    "store",
];
