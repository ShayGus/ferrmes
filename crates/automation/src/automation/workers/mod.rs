//! A worker is another program that runs a turn for the gateway. The gateway checks who the worker is, and it writes
//! what the worker says into the database.

pub(super) mod construct;
pub(super) mod helpers;
pub(super) mod request;
pub(super) mod reserve;
pub(super) mod route;
pub(super) mod running;
pub(super) mod spawn;
pub(super) mod writes;

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "agent",
    "authority",
    "connection",
    "entry",
    "holder",
    "kwargs",
    "params",
    "payload",
    "persistence",
    "policy",
    "process",
    "ref",
    "row",
    "runner",
    "source",
    "store",
    "thread",
    "units",
];
