use std::collections::HashSet;

use ferrmes_types::Wtf8Buf;

use crate::{
    log::{self, DEBUG, WARNING},
    manifest::Manifest,
    places::Source,
    python::PluginError,
    settings::Settings,
    value::Value,
};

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
    /// It does not load here.
    Skip(Skipped),
}

pub(crate) struct Skipped {
    /// `None` for a plugin that is on, and that another part of Hermes loads.
    pub(crate) error: Option<Wtf8Buf>,
    /// The level and the text of its line in the log. It comes after the list of the plugins has the error.
    pub(crate) line: (u8, Wtf8Buf),
}

/// `keys` are the keys of all plugins. An entry of a list that is the key of a plugin never names another one.
pub(crate) fn decide(manifest: &Manifest, keys: &HashSet<String>, settings: &Settings) -> Gate {
    let key = &manifest.key;
    let skip = |error: Option<&str>, level, start: &str, end: &str| {
        let error = error.map(Into::into);
        let line = [start.as_ref(), key.text(), end.as_ref()];
        let line = (level, line.into_iter().collect());
        Gate::Skip(Skipped { error, line })
    };
    let name = name_in_lists(&manifest.name).filter(|name| !keys.contains(*name));
    let listed = name_in_lists(key);
    let old = listed.map_or(&[][..], old_names).iter().copied();
    let names: Vec<_> = listed.into_iter().chain(name).chain(old).collect();
    let is_in = |list: &HashSet<String>| names.iter().any(|name| list.contains(*name));
    let is_enabled = settings.enabled.as_ref().is_some_and(is_in);

    if names.iter().any(|name| RELAY.contains(name)) {
        let error = format!(
            "removed — Relay lifecycle is owned by ferrmes core; configure a standard user or system Relay \
             plugins.toml, or use {RELAY_SETTING} for an explicit user-file override"
        );
        let log_error = format!(
            "removed — Relay lifecycle is owned by Hermes core; configure a standard user or system Relay \
             plugins.toml, or use {RELAY_SETTING} for an explicit user-file override"
        );
        return skip(
            Some(&error),
            WARNING,
            "Refusing to load removed Hermes Relay plugin '",
            &format!("'; {log_error}"),
        );
    }
    if is_in(&settings.disabled) {
        if is_enabled {
            return skip(
                Some("listed in both plugins.enabled and plugins.disabled — disabled wins"),
                WARNING,
                "Plugin '",
                "' is listed in both plugins.enabled and plugins.disabled; the disable wins and it will not load — \
                 remove it from one of the two lists",
            );
        }
        let error = "disabled via config";
        return skip(Some(error), DEBUG, "Skipping disabled plugin '", "'");
    }
    match manifest.kind.as_str() {
        "exclusive" => {
            return skip(
                Some("exclusive plugin — activate via <category>.provider config"),
                DEBUG,
                "Skipping '",
                "' (exclusive, handled by category discovery)",
            );
        }
        "model-provider" => {
            let end = "' (model-provider, handled by providers/ discovery)";
            return skip(None, DEBUG, "Skipping '", end);
        }
        "backend" if manifest.source == Source::Bundled => return Gate::LoadNow,
        "platform" if manifest.source == Source::Bundled => return Gate::Defer,
        _ => {}
    }
    if !is_enabled {
        let error = [
            "not enabled in config (run `hermes plugins enable ".as_ref(),
            key.text(),
            "` to activate)".as_ref(),
        ];
        let line = [
            "Skipping '".as_ref(),
            key.text(),
            "' (not in plugins.enabled)".as_ref(),
        ];
        return Gate::Skip(Skipped {
            error: Some(error.into_iter().collect()),
            line: (DEBUG, line.into_iter().collect()),
        });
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

/// For a plugin that the catalog of Hermes took back.
pub(crate) fn removed(manifest: &Manifest, error: Wtf8Buf) -> Skipped {
    let line = [
        "Refusing to load plugin '".as_ref(),
        manifest.key.text(),
        "' — ".as_ref(),
        &error,
        "; run `hermes plugins remove`".as_ref(),
    ];
    let line = (WARNING, line.into_iter().collect());
    Skipped {
        error: Some(error),
        line,
    }
}

pub(crate) fn warn_about_relay(settings: &Settings) -> Result<(), PluginError> {
    let mut stale: Vec<_> = settings
        .enabled
        .iter()
        .flatten()
        .map(String::as_str)
        .filter(|name| RELAY.contains(name))
        .collect();
    stale.sort_unstable();
    if stale.is_empty() {
        return Ok(());
    }
    let line = format!(
        "Removed Hermes plugin {} is still listed in plugins.enabled; remove it and configure a standard user or \
         system Relay plugins.toml, or use {RELAY_SETTING} for an explicit user-file override",
        stale.join(", ")
    );
    log::warn(&[line.as_str().as_ref()])
}
