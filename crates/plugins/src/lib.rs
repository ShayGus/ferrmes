//! Finds and loads the folder plugins of a Hermes home, as Hermes v1.0.8 does.
//!
//! The first part of the loader. A plugin can register hooks, and nothing calls them yet. No program of ferrmes uses
//! this library. `README.md` names what is missing.
//!
//! Rust finds the plugins, decides which ones load, and watches the time. `loader.py` has the parts that work with
//! Python objects.

mod discovery;
mod gate;
mod log;
mod plugins;
mod python;
mod settings;
mod value;

pub use plugins::{Plugin, Plugins};
pub use python::{Loader, PluginError};
pub use settings::Settings;
pub use value::Value;

/// The logger of Hermes for all lines of the loader.
const LOG: &str = "hermes_cli.plugins";
