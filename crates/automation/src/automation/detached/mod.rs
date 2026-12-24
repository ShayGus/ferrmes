//! A chat can go to a new conversation while a window of the desktop still shows the old one. The old one lives on,
//! and its answers go only to the window.

pub(super) mod chats;
pub(super) mod entry;
pub(super) mod routes;

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "authority",
    "entry",
    "evt",
    "first",
    "live",
    "loop",
    "origin",
    "runner",
    "source",
    "store",
];
