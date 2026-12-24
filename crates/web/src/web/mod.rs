//! The web address of the gateway: the way in for the terminal, the dashboard and other programs.

mod dashboard;
mod desktop;
mod listener;
mod requests;
mod turns;
mod viewer;

use super::rules::Rule;

pub static RULES: &[&[Rule]] = &[
    dashboard::RULES,
    desktop::RULES,
    listener::RULES,
    requests::RULES,
    turns::RULES,
    viewer::RULES,
];

/// The arguments that stay in Python.
const KEPT: &[&str] = &[
    "self",
    "runner",
    "handle",
    "task",
    "web",
    "webapp",
    "scope",
    "receive",
    "listener",
    "adapter",
    "kwargs",
    "steps",
    "admitted",
    "store",
    "authority",
    "approval_notify_callback",
    "turn",
    "agent",
    "previous",
    "payload",
    "args",
    "result",
];
