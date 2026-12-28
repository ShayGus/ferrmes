use std::collections::HashSet;

use ferrmes_yaml::Yaml;

/// The settings of `config.yaml` that the loader reads, and the safe mode.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// Nothing when the list is missing or is no list. Then no plugin is turned on.
    pub(crate) enabled: Option<HashSet<String>>,
    pub(crate) disabled: HashSet<String>,
    /// `plugins.load_timeout_seconds`. Hermes judges it again for each plugin, and warns each time.
    pub(crate) load_timeout: Option<Yaml>,
    pub(crate) own_process: bool,
    pub(crate) safe_mode: bool,
}

impl Settings {
    /// `config` is the whole `config.yaml`, and `safe_mode` the variable `HERMES_SAFE_MODE`.
    #[must_use]
    pub fn new(config: &Yaml, safe_mode: Option<&str>) -> Self {
        let setting = |name| config.get("plugins")?.get(name);
        Self {
            enabled: setting("enabled").and_then(names),
            disabled: setting("disabled").and_then(names).unwrap_or_default(),
            load_timeout: setting("load_timeout_seconds")
                .filter(|value| **value != Yaml::Null)
                .cloned(),
            own_process: setting("isolation").is_some_and(is_own_process),
            safe_mode: safe_mode.is_some_and(is_on),
        }
    }
}

/// `set(value)` of a list. Python cannot put a list or a map into a set, and Hermes then takes no entry at all.
fn names(value: &Yaml) -> Option<HashSet<String>> {
    let Yaml::List(items) = value else {
        return None;
    };
    let is_container = |item: &Yaml| {
        matches!(
            item,
            Yaml::List(_) | Yaml::Map(_) | Yaml::ListAgain | Yaml::MapAgain
        )
    };
    if items.iter().any(is_container) {
        return None;
    }
    let texts = items.iter().filter_map(|item| match item {
        Yaml::Text(text) => Some(text.clone()),
        _ => None,
    });
    Some(texts.collect())
}

/// The other values mean the process of Hermes, also one that Hermes does not know.
fn is_own_process(value: &Yaml) -> bool {
    value.to_text().trim().eq_ignore_ascii_case("host")
}

fn is_on(value: &str) -> bool {
    ["1", "true", "yes", "on"].contains(&value.trim().to_lowercase().as_str())
}
