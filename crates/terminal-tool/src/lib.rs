//! The `terminal` tool of Hermes Agent v1.0.8: it runs shell commands on the computer of the gateway.

mod answer;
mod askpass;
mod background;
mod capture;
mod child_env;
mod env_policy;
mod errors;
mod evidence;
mod guidance;
mod handoff;
mod hints;
mod home;
mod host;
mod lifecycle_guard;
mod loggers;
mod paths;
mod processes;
mod programs;
mod questions;
mod quick;
mod request;
mod script;
mod settings;
mod shell;
mod shells;
mod skill_lock;
mod sudo;
mod terminal;
mod text;

#[cfg(test)]
mod hermes_texts;

pub use host::{CloseFolder, CommandRules, EnvMap, Host};
pub use lifecycle_guard::{gateway_lifecycle_block, scan_gateway_lifecycle};
pub use programs::{Program, Programs, Stop, stop_programs};
pub use quick::QuickEnd;
pub use sudo::{SudoPrompt, SudoUser};
pub use terminal::{OpenShell, TerminalTool};
