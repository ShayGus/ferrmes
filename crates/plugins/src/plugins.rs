use std::{
    collections::HashSet,
    ffi::OsString,
    fmt,
    path::{Path, PathBuf},
};

use ferrmes_types::Wtf8Buf;
use ferrmes_yaml::Yaml;
use pyo3::{call::PyCallArgs, prelude::*};

use crate::{
    discovery,
    gate::{self, Gate, Skipped},
    log,
    manifest::Manifest,
    places::Source,
    python::{Loader, PluginError},
    settings::Rules,
    value::{PythonText, Value},
    yaml,
};

/// One plugin that the loader found, with the values that `hermes plugins list` shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    /// A text, or another value that `plugin.yaml` gives.
    pub name: Value,
    /// The name in the settings and in `ctx.plugin_id`: `category/folder`, or the name of the plugin.
    pub key: Value,
    pub kind: String,
    pub version: String,
    pub description: Value,
    pub source: Source,
    pub enabled: bool,
    /// The tools that it registered, in that order.
    pub tools: Vec<Value>,
    pub hooks: Vec<Value>,
    pub middleware: Vec<Value>,
    /// Its slash commands.
    pub commands: Vec<Value>,
    /// Why it did not load, in the words of Hermes.
    pub error: Option<Wtf8Buf>,
}

/// The plugins of one home, and what they registered. The process keeps them for the home, so a second value for the same
/// home shows the same plugins.
pub struct Plugins {
    pub(crate) manager: Py<PyAny>,
}

impl fmt::Debug for Plugins {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Plugins").finish_non_exhaustive()
    }
}

impl Plugins {
    /// Finds the plugins in `<home>/plugins`, in the places of the [`Rules`](crate::Rules) and in the installed Python
    /// packages, and loads those that are turned on. A plugin that fails does not stop the others: its [`Plugin::error`]
    /// says why.
    ///
    /// It does nothing after an earlier search that did not fail. With `force`, it first unloads all plugins, and reads the
    /// rules and all plugins again.
    ///
    /// # Errors
    ///
    /// Returns an error when a plugin raises `KeyboardInterrupt`, as Hermes does, when the name of the home leads to
    /// another folder now, and when the own code in Python fails. The next call searches again then.
    pub fn discover(&self, force: bool) -> Result<(), PluginError> {
        Python::attach(|python| {
            self.manager
                .call_method1(python, "discover_and_load", (force,))?;
            Ok(())
        })
    }

    /// Takes back what one plugin or all of them registered. `plugin` is the key or the name of the plugin. Returns whether
    /// there was something. The code of the plugin stays in Python until the plugin loads again.
    ///
    /// # Errors
    ///
    /// Returns an error when a plugin raises `KeyboardInterrupt` or `SystemExit` while it ends.
    pub fn unload(&self, plugin: Option<&str>) -> Result<bool, PluginError> {
        self.call("unload", (plugin,))
    }

    /// The plugins in the order of their keys.
    ///
    /// # Errors
    ///
    /// Returns the `TypeError` of Hermes when one key is a number and another one a text.
    pub fn list(&self) -> Result<Vec<Plugin>, PluginError> {
        self.call("described", ())
    }

    /// The registered hooks, and how many functions wait for each one. The number 5 and the text `5` are two hooks.
    ///
    /// # Errors
    ///
    /// Returns an error when Python fails.
    pub fn hooks(&self) -> Result<Vec<(Value, usize)>, PluginError> {
        self.call("hook_counts", ())
    }

    /// The home without links. Hermes names the files of plugins below it.
    pub(crate) fn real_home(&self) -> Result<PathBuf, PluginError> {
        Python::attach(|python| Ok(self.manager.getattr(python, "scope_key")?.extract(python)?))
    }

    /// The name of the profile that leads to this home now. Hermes looks again before each plugin.
    pub(crate) fn owner_home(&self) -> Result<OsString, PluginError> {
        self.call("owner_home", ())
    }

    /// Notes a plugin whose code did not run here.
    pub(crate) fn record(&self, manifest: &Manifest, state: State) -> Result<(), PluginError> {
        let (is_on, error, is_deferred) = match state {
            State::On => (true, None, false),
            State::Deferred => (true, None, true),
            State::Off(error) => (false, Some(PythonText(error)), false),
        };
        Python::attach(|python| {
            let arguments = (&manifest.object, is_on, error.as_ref(), is_deferred);
            self.manager.call_method1(python, "record", arguments)?;
            Ok(())
        })
    }

    fn call<A, T>(&self, method: &str, arguments: A) -> Result<T, PluginError>
    where
        A: for<'py> PyCallArgs<'py>,
        T: for<'a, 'py> FromPyObject<'a, 'py>,
    {
        Python::attach(|python| {
            let answer = self.manager.call_method1(python, method, arguments)?;
            Ok(answer.extract(python).map_err(Into::into)?)
        })
    }
}

/// How a plugin stands whose code did not run here.
pub(crate) enum State {
    On,
    /// Its code waits until something needs the platform.
    Deferred,
    /// Why it does not load.
    Off(Wtf8Buf),
}

/// Takes one plugin of `described` in `manager.py`.
impl<'py> FromPyObject<'_, 'py> for Plugin {
    type Error = PyErr;

    fn extract(plugin: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        let (
            name,
            key,
            kind,
            version,
            description,
            source,
            enabled,
            tools,
            hooks,
            middleware,
            commands,
            error,
        ) = plugin.extract()?;
        let error: Option<PythonText> = error;
        Ok(Self {
            name,
            key,
            kind,
            version,
            description,
            source,
            enabled,
            tools,
            hooks,
            middleware,
            commands,
            error: error.map(|PythonText(error)| error),
        })
    }
}

impl Loader {
    /// Finds and loads the plugins. `discover_and_load` in `manager.py` calls it. Returns false in the safe mode, which
    /// loads nothing.
    pub(crate) fn search(&self, plugins: &Plugins) -> Result<bool, PluginError> {
        let home = plugins.owner_home()?;
        let rules = self.rules(Path::new(&home));
        let Rules { places, settings } = &rules;
        if settings.safe_mode {
            log::info(&["HERMES_SAFE_MODE=1 — plugin discovery skipped".as_ref()])?;
            return Ok(false);
        }
        let user = plugins.real_home()?.join("plugins");
        let mut manifests = discovery::folders(self, &home, &user, places)?;
        let entry_points = self.entry_points(&manifests)?;
        let line = format!("  entrypoints: {} manifest(s)", entry_points.len());
        log::debug(&[line.as_str().as_ref()])?;
        manifests.extend(entry_points);
        gate::warn_about_relay(settings)?;
        let manifests = self.winners(manifests)?;
        let is_empty = manifests.is_empty();
        let keys: HashSet<_> = manifests
            .iter()
            .filter_map(|manifest| gate::name_in_lists(&manifest.key).map(str::to_owned))
            .collect();
        let skip = |manifest: &Manifest, skipped: Skipped| {
            let Skipped { error, line } = skipped;
            plugins.record(manifest, error.map_or(State::On, State::Off))?;
            log::write(log::LOADER, line.0, &[&line.1])
        };
        let mut waiting = Vec::new();
        for manifest in manifests {
            match gate::decide(&manifest, &keys, settings) {
                Gate::Load => {
                    let removed = if manifest.source == Source::Bundled {
                        None
                    } else {
                        self.removal_error(&home, &manifest)?
                    };
                    if let Some(error) = removed {
                        skip(&manifest, gate::removed(&manifest, error))?;
                    } else {
                        waiting.push(manifest);
                    }
                }
                Gate::LoadNow => self.load(plugins, &manifest, &rules)?,
                Gate::Defer => {
                    plugins.record(&manifest, State::Deferred)?;
                    self.load_client_tools(plugins, &manifest)?;
                }
                Gate::Skip(skipped) => skip(&manifest, skipped)?,
            }
        }
        let entries = yaml::object(settings.value(&["entries"]).unwrap_or(&Yaml::Null))?;
        for manifest in self.load_order(waiting)? {
            self.check(&manifest, &entries)?;
            self.load(plugins, &manifest, &rules)?;
        }
        if !is_empty {
            let (found, enabled): (usize, usize) = plugins.call("counts", ())?;
            let line = format!("Plugin discovery complete: {found} found, {enabled} enabled");
            log::info(&[line.as_str().as_ref()])?;
        }
        Ok(true)
    }
}
