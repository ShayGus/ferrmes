use std::collections::HashSet;

use ferrmes_types::Wtf8Buf;

use crate::{LOG, log, python::Manifest, settings::Settings, value::Value};

/// Hermes took these plugins into its own code.
const RELAY: [&str; 2] = ["nemo_relay", "observability/nemo_relay"];
const RELAY_SETTING: &str = "HERMES_NEMO_RELAY_PLUGINS_TOML";

/// What `gate_manifest` decides about one plugin.
pub(crate) enum Gate {
    Load,
    Skip {
        enabled: bool,
        error: Option<Wtf8Buf>,
    },
}

/// `keys` are the keys of all plugins. An entry of a list that is the key of a plugin never names another one.
pub(crate) fn decide(manifest: &Manifest, keys: &HashSet<String>, settings: &Settings) -> Gate {
    let skip = |error: &str| Gate::Skip {
        enabled: false,
        error: Some(error.into()),
    };
    let key = &manifest.key;
    let name = name_in_lists(&manifest.name).filter(|name| !keys.contains(*name));
    let names = [name_in_lists(&manifest.key), name];
    let is_in = |list: &HashSet<String>| names.iter().flatten().any(|name| list.contains(*name));
    let is_enabled = settings.enabled.as_ref().is_some_and(is_in);

    if names.iter().flatten().any(|name| RELAY.contains(name)) {
        let error = format!(
            "removed — Relay lifecycle is owned by Hermes core; configure a standard user or system Relay \
             plugins.toml, or use {RELAY_SETTING} for an explicit user-file override"
        );
        log::warn(&[
            "Refusing to load removed Hermes Relay plugin '".as_ref(),
            key.text(),
            "'; ".as_ref(),
            error.as_str().as_ref(),
        ]);
        return skip(&error);
    }
    if is_in(&settings.disabled) {
        if is_enabled {
            log::warn(&[
                "Plugin '".as_ref(),
                key.text(),
                "' is listed in both plugins.enabled and plugins.disabled; the disable wins and it will not load — \
                 remove it from one of the two lists"
                    .as_ref(),
            ]);
            return skip("listed in both plugins.enabled and plugins.disabled — disabled wins");
        }
        return skip("disabled via config");
    }
    match manifest.kind.as_str() {
        "exclusive" => {
            return skip("exclusive plugin — activate via <category>.provider config");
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
        let mut error = Wtf8Buf::from("not enabled in config (run `hermes plugins enable ");
        error.push_wtf8(key.text());
        error.push_str("` to activate)");
        return Gate::Skip {
            enabled: false,
            error: Some(error),
        };
    }
    Gate::Load
}

/// `plugin_identity`: a list in the settings can mean only a text.
pub(crate) fn name_in_lists(name: &Value) -> Option<&str> {
    match name {
        Value::Text(text) => text.as_str().ok().filter(|text| !text.trim().is_empty()),
        Value::Other { .. } => None,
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
