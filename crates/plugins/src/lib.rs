//! Finds and loads the folder plugins of a Hermes home, as Hermes v1.0.8 does.
//!
//! A plugin can register hooks, and nothing calls them yet. `README.md` names what is missing. The hooks of the gateway,
//! which are folders of their own, work: see [`Loader::send_to_hooks`].
//!
//! Rust finds the plugins, decides which ones load, and watches the time. `loader.py` has the parts that work with
//! Python objects.

mod discovery;
mod gate;
mod hooks;
mod log;
mod plugins;
mod python;
mod settings;
mod value;

pub use hooks::HookExit;
pub use plugins::{Plugin, Plugins};
pub use python::{Loader, LogLine, PluginError, Surroundings};
pub use settings::Settings;
pub use value::Value;

/// The logger of Hermes for all lines of the loader.
const LOG: &str = "hermes_cli.plugins";
