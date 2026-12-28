use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

use crate::{
    LOG, discovery,
    gate::{self, Gate},
    python::{Loader, Manifest, PluginError, Registry},
    settings::Settings,
};

/// One plugin that the loader found, with the values that `hermes plugins list` shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plugin {
    pub name: String,
    /// The name in the settings and in `ctx.plugin_id`: `category/folder`, or the name of the plugin.
    pub key: String,
    pub kind: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    /// The hooks that it registered, in that order.
    pub hooks: Vec<String>,
    /// Why it did not load, in the words of Hermes.
    pub error: Option<String>,
}

/// The text of a key, and if it is a text in Hermes too: the names `7` and `"7"` are two plugins there.
type Key = (String, bool);

/// The plugins of one home, and what they registered.
#[derive(Debug)]
pub struct Plugins {
    found: BTreeMap<Key, Plugin>,
    registry: Registry,
}

impl Plugins {
    /// The plugins in the order of their keys.
    pub fn list(&self) -> impl Iterator<Item = &Plugin> {
        self.found.values()
    }

    /// The registered hooks, and how many functions wait for each one.
    ///
    /// # Errors
    ///
    /// Returns an error when Python fails.
    pub fn hooks(&self) -> Result<BTreeMap<String, usize>, PluginError> {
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
        let mut found = BTreeMap::new();
        if settings.safe_mode {
            tracing::info!(target: LOG, "HERMES_SAFE_MODE=1 — plugin discovery skipped");
            return Ok(Plugins { found, registry });
        }
        let folder = registry.real_home()?.join("plugins");
        // A later plugin with the same key wins.
        let manifests: BTreeMap<_, _> = discovery::scan(self, &home, &folder, None)?
            .into_iter()
            .map(|manifest| (key(&manifest), manifest))
            .collect();
        gate::warn_about_relay(settings);
        let keys: HashSet<_> = manifests
            .values()
            .filter_map(|manifest| manifest.key_in_lists.clone())
            .collect();
        let mut waiting = BTreeMap::new();
        for (key, manifest) in manifests {
            match gate::decide(&manifest, &keys, settings) {
                Gate::Load => {
                    waiting.insert(manifest.key.clone(), manifest);
                }
                Gate::Skip { enabled, error } => {
                    if enabled {
                        registry.turned_on(&manifest)?;
                    }
                    found.insert(key, plugin(&manifest, enabled, Vec::new(), error));
                }
            }
        }
        for name in self.load_order(&waiting)? {
            let Some(manifest) = waiting.remove(&name) else {
                continue;
            };
            let loaded = match self.load(&registry, &manifest, settings)? {
                Ok(hooks) => plugin(&manifest, true, hooks, None),
                Err(error) => plugin(&manifest, false, Vec::new(), Some(error)),
            };
            found.insert(key(&manifest), loaded);
        }
        if !found.is_empty() {
            let enabled = found.values().filter(|plugin| plugin.enabled).count();
            tracing::info!(
                target: LOG,
                "Plugin discovery complete: {} found, {enabled} enabled",
                found.len()
            );
        }
        Ok(Plugins { found, registry })
    }
}

fn key(manifest: &Manifest) -> Key {
    (manifest.key.clone(), manifest.key_in_lists.is_some())
}

fn plugin(manifest: &Manifest, enabled: bool, hooks: Vec<String>, error: Option<String>) -> Plugin {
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
