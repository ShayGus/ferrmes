//! Finds and loads the plugins for a Hermes home, as Hermes v1.0.8 does.
//!
//! A plugin can register hooks and middleware, and a [`Turn`] calls them. No part of ferrmes begins a turn yet. It can also
//! register slash commands for the chats: see [`Loader::run_command`]. The hooks of the gateway, which are folders of their
//! own, work: see [`Loader::send_to_hooks`]. `README.md` names what is missing.
//!
//! Rust finds the plugins in folders, decides which ones load, and watches the time. The Python files have the parts
//! that work with Python objects: `manifests.py` what a plugin says about itself, `catalog.py` what the catalog of
//! Hermes took back, `manager.py` what each home has loaded and how it goes away again, `activation.py` what a loaded
//! plugin gives to a running gateway, `turn.py` the calls of a turn, `commands.py` the slash commands, and `loader.py` the
//! rest.

mod commands;
mod discovery;
mod dispatch;
mod gate;
mod hooks;
mod install;
mod log;
mod loop_watchdog;
mod manifest;
mod places;
mod plugins;
mod python;
mod settings;
mod turn;
mod value;
mod yaml;

pub use commands::{CommandCall, PluginCommand};
pub use dispatch::{
    AdapterSendFn, AdapterSendOutcome, PostAdmissionResult, PreCommandCall, PreDispatchResult,
    TranscriptAppendFn,
};
pub use hooks::HookExit;
pub use install::{Dependencies, Enable, Install, InstallEnd, end_by_interrupt};
pub use loop_watchdog::{LoopLimits, Watched};
pub use places::{Places, Source, project_plugins_notice};
pub use plugins::{Plugin, Plugins};
pub use python::{Loader, LogLine, PluginError, Surroundings};
pub use settings::{Rules, Settings};
pub use turn::Turn;
pub use value::Value;
