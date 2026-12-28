use std::{collections::HashSet, path::Path};

use ferrmes_types::Wtf8Buf;
use pyo3::{Py, PyAny};

use crate::{
    LOG, discovery,
    gate::{self, Gate},
    python::{Loader, Manifest, PluginError, Registry},
    settings::Settings,
    value::Value,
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
    pub enabled: bool,
    /// The hooks that it registered, in that order.
    pub hooks: Vec<Value>,
    /// Why it did not load, in the words of Hermes.
    pub error: Option<Wtf8Buf>,
}

/// The plugins of one home, and what they registered.
#[derive(Debug)]
pub struct Plugins {
    /// With the manifest for Python, which knows the order of the keys.
    found: Vec<(Py<PyAny>, Plugin)>,
    registry: Registry,
}

impl Plugins {
    /// The plugins in the order of their keys.
    ///
    /// # Errors
    ///
    /// Returns the `TypeError` of Hermes when one key is a number and another one a text.
    pub fn list(&self) -> Result<Vec<&Plugin>, PluginError> {
        let objects: Vec<_> = self.found.iter().map(|(object, _)| object).collect();
        let order = self.registry.sorted_by_key(&objects)?;
        Ok(order
            .into_iter()
            .filter_map(|place| self.found.get(place))
            .map(|(_, plugin)| plugin)
            .collect())
    }

    /// The registered hooks, and how many functions wait for each one. The number 5 and the text `5` are two hooks.
    ///
    /// # Errors
    ///
    /// Returns an error when Python fails.
    pub fn hooks(&self) -> Result<Vec<(Value, usize)>, PluginError> {
        self.registry.hooks()
    }
}

impl Loader {
    /// Finds the plugins in `<home>/plugins` and loads those that are turned on. A plugin that fails does not stop the
    /// others: its [`Plugin::error`] says why.
    ///
    /// # Errors
    ///
    /// Returns an error when a plugin raises `KeyboardInterrupt`, as Hermes does, and when the own code in Python fails.
    pub fn discover(&self, home: &Path, settings: &Settings) -> Result<Plugins, PluginError> {
        let registry = self.registry(home)?;
        let home = registry.owner_home()?;
        let mut found = Vec::new();
        if settings.safe_mode {
            tracing::info!(target: LOG, "HERMES_SAFE_MODE=1 — plugin discovery skipped");
            return Ok(Plugins { found, registry });
        }
        let folder = registry.real_home()?.join("plugins");
        let manifests = self.winners(discovery::scan(self, &home, &folder, None)?)?;
        gate::warn_about_relay(settings);
        let keys: HashSet<_> = manifests
            .iter()
            .filter_map(|manifest| gate::name_in_lists(&manifest.key).map(str::to_owned))
            .collect();
        let mut waiting = Vec::new();
        for manifest in manifests {
            match gate::decide(&manifest, &keys, settings) {
                Gate::Load => waiting.push(manifest),
                Gate::Skip { enabled, error } => {
                    if enabled {
                        registry.turned_on(&manifest)?;
                    }
                    let skipped = plugin(&manifest, enabled, Vec::new(), error);
                    found.push((manifest.object, skipped));
                }
            }
        }
        for manifest in self.load_order(waiting)? {
            let loaded = match self.load(&registry, &manifest, settings)? {
                Ok(hooks) => plugin(&manifest, true, hooks, None),
                Err(error) => plugin(&manifest, false, Vec::new(), Some(error)),
            };
            found.push((manifest.object, loaded));
        }
        if !found.is_empty() {
            let enabled = found.iter().filter(|(_, plugin)| plugin.enabled).count();
            tracing::info!(
                target: LOG,
                "Plugin discovery complete: {} found, {enabled} enabled",
                found.len()
            );
        }
        Ok(Plugins { found, registry })
    }
}

fn plugin(manifest: &Manifest, enabled: bool, hooks: Vec<Value>, error: Option<Wtf8Buf>) -> Plugin {
    Plugin {
        name: manifest.name.clone(),
        key: manifest.key.clone(),
        kind: manifest.kind.clone(),
        version: manifest.version.clone(),
        description: manifest.description.clone(),
        enabled,
        hooks,
        error,
    }
}
