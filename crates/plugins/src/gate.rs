use std::collections::HashSet;

use ferrmes_types::{Wtf8, Wtf8Buf};

use crate::{LOG, log, manifest::Manifest, places::Source, settings::Settings, value::Value};

/// Hermes took these plugins into its own code.
const RELAY: [&str; 2] = ["nemo_relay", "observability/nemo_relay"];
const RELAY_SETTING: &str = "HERMES_NEMO_RELAY_PLUGINS_TOML";

/// The plugins that were a part of Hermes once, with the names that the settings had for them then.
const OLD_NAMES: [(&str, &[&str]); 10] = [
    ("langfuse", &["observability/langfuse"]),
    ("google-meet", &["google_meet"]),
    ("teams-pipeline", &["teams_pipeline"]),
    ("google", &["model-providers/google"]),
    ("yuanbao", &["platforms/yuanbao", "yuanbao-platform"]),
    ("dingtalk", &["platforms/dingtalk", "dingtalk-platform"]),
    ("wecom", &["platforms/wecom", "wecom-platform"]),
    ("weixin", &["platforms/weixin", "weixin-platform"]),
    ("qqbot", &["platforms/qqbot", "qqbot-platform"]),
    ("feishu", &["platforms/feishu", "feishu-platform"]),
];

/// What `gate_manifest` decides about one plugin.
pub(crate) enum Gate {
    /// It loads in the order that the plugins need.
    Load,
    /// It loads before the gate looks at the next plugin.
    LoadNow,
    /// It is on, and its code waits until something needs the platform.
    Defer,
    /// It is on, and another part of Hermes loads it.
    Elsewhere,
    /// Why it does not load.
    Skip(Wtf8Buf),
}

/// `keys` are the keys of all plugins. An entry of a list that is the key of a plugin never names another one.
pub(crate) fn decide(manifest: &Manifest, keys: &HashSet<String>, settings: &Settings) -> Gate {
    let skip = |error: &str| Gate::Skip(error.into());
    let key = &manifest.key;
    let name = name_in_lists(&manifest.name).filter(|name| !keys.contains(*name));
    let listed = name_in_lists(key);
    let old = listed.map_or(&[][..], old_names).iter().copied();
    let names: Vec<_> = listed.into_iter().chain(name).chain(old).collect();
    let is_in = |list: &HashSet<String>| names.iter().any(|name| list.contains(*name));
    let is_enabled = settings.enabled.as_ref().is_some_and(is_in);

    if names.iter().any(|name| RELAY.contains(name)) {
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
        "model-provider" => return Gate::Elsewhere,
        "backend" if manifest.source == Source::Bundled => return Gate::LoadNow,
        "platform" if manifest.source == Source::Bundled => return Gate::Defer,
        _ => {}
    }
    if !is_enabled {
        let mut error = Wtf8Buf::from("not enabled in config (run `hermes plugins enable ");
        error.push_wtf8(key.text());
        error.push_str("` to activate)");
        return Gate::Skip(error);
    }
    Gate::Load
}

fn old_names(key: &str) -> &'static [&'static str] {
    let old = OLD_NAMES.iter().find(|(plugin, _)| *plugin == key);
    old.map_or(&[], |(_, names)| names)
}

/// `plugin_identity`: a list in the settings can mean only a text.
pub(crate) fn name_in_lists(name: &Value) -> Option<&str> {
    match name {
        Value::Text(text) => text.as_str().ok().filter(|text| !text.trim().is_empty()),
        Value::Other { .. } => None,
    }
}

pub(crate) fn warn_about_removal(manifest: &Manifest, error: &Wtf8) {
    log::warn(&[
        "Refusing to load plugin '".as_ref(),
        manifest.key.text(),
        "' — ".as_ref(),
        error,
        "; run `hermes plugins remove`".as_ref(),
    ]);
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
