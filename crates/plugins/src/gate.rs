use std::collections::HashSet;

use ferrmes_yaml::Yaml;

use crate::{LOG, python::Manifest, settings::Settings};

/// Hermes took these plugins into its own code.
const RELAY: [&str; 2] = ["nemo_relay", "observability/nemo_relay"];
const RELAY_SETTING: &str = "HERMES_NEMO_RELAY_PLUGINS_TOML";

/// What `gate_manifest` decides about one plugin.
pub(crate) enum Gate {
    Load,
    Skip {
        enabled: bool,
        error: Option<String>,
    },
}

/// `keys` are the keys of all plugins. An entry of a list that is the key of a plugin never names another one.
pub(crate) fn decide(manifest: &Manifest, keys: &HashSet<String>, settings: &Settings) -> Gate {
    let skip = |error: String| Gate::Skip {
        enabled: false,
        error: Some(error),
    };
    let key = manifest.key.to_text();
    let name = name_in_lists(&manifest.name).filter(|name| !keys.contains(*name));
    let names = [name_in_lists(&manifest.key), name];
    let is_in = |list: &HashSet<String>| names.iter().flatten().any(|name| list.contains(*name));
    let is_enabled = settings.enabled.as_ref().is_some_and(is_in);

    if names.iter().flatten().any(|name| RELAY.contains(name)) {
        let error = format!(
            "removed — Relay lifecycle is owned by Hermes core; configure a standard user or system Relay \
             plugins.toml, or use {RELAY_SETTING} for an explicit user-file override"
        );
        tracing::warn!(target: LOG, "Refusing to load removed Hermes Relay plugin '{key}'; {error}");
        return skip(error);
    }
    if is_in(&settings.disabled) {
        if is_enabled {
            tracing::warn!(
                target: LOG,
                "Plugin '{key}' is listed in both plugins.enabled and plugins.disabled; the disable wins and it will \
                 not load — remove it from one of the two lists"
            );
            return skip(
                "listed in both plugins.enabled and plugins.disabled — disabled wins".into(),
            );
        }
        return skip("disabled via config".into());
    }
    match manifest.kind.as_str() {
        "exclusive" => {
            return skip("exclusive plugin — activate via <category>.provider config".into());
        }
        // Another part of Hermes loads it.
        "model-provider" => {
            return Gate::Skip {
                enabled: true,
                error: None,
            };
        }
        _ => {}
    }
    if !is_enabled {
        return skip(format!(
            "not enabled in config (run `hermes plugins enable {key}` to activate)"
        ));
    }
    Gate::Load
}

/// `plugin_identity`: a list in the settings can mean only a text.
pub(crate) fn name_in_lists(name: &Yaml) -> Option<&str> {
    match name {
        Yaml::Text(text) if !text.trim().is_empty() => Some(text),
        _ => None,
    }
}

pub(crate) fn warn_about_relay(settings: &Settings) {
    let mut stale: Vec<_> = settings
        .enabled
        .iter()
        .flatten()
        .map(String::as_str)
        .filter(|name| RELAY.contains(name))
        .collect();
    stale.sort_unstable();
    if !stale.is_empty() {
        tracing::warn!(
            target: LOG,
            "Removed Hermes plugin {} is still listed in plugins.enabled; remove it and configure a standard user or \
             system Relay plugins.toml, or use {RELAY_SETTING} for an explicit user-file override",
            stale.join(", ")
        );
    }
}
