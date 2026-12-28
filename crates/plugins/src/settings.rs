use std::collections::HashSet;

use ferrmes_yaml::Yaml;

use crate::places::Places;

/// What decides which plugins of a home load.
#[derive(Clone, Debug)]
pub struct Rules {
    pub places: Places,
    pub settings: Settings,
}

/// The settings of `config.yaml` that the loader reads, and the safe mode.
#[derive(Clone, Debug)]
pub struct Settings {
    /// Nothing when the list is missing or is no list. Then no plugin is turned on.
    pub(crate) enabled: Option<HashSet<String>>,
    pub(crate) disabled: HashSet<String>,
    /// The whole part `plugins`. Python gets single values of it.
    plugins: Yaml,
    pub(crate) own_process: bool,
    pub(crate) safe_mode: bool,
}

impl Settings {
    /// `plugins` is that part of `config.yaml`, with the values of its variables and with the settings of the
    /// administrator. `safe_mode` is the variable `HERMES_SAFE_MODE`.
    #[must_use]
    pub fn new(plugins: Yaml, safe_mode: Option<&str>) -> Self {
        let setting = |name| plugins.get(name);
        Self {
            enabled: setting("enabled").and_then(names),
            disabled: setting("disabled").and_then(names).unwrap_or_default(),
            own_process: setting("isolation").is_some_and(is_own_process),
            safe_mode: safe_mode.is_some_and(is_on),
            plugins,
        }
    }

    /// The value below `plugins` that these names lead to. Nothing if it is missing or empty.
    pub(crate) fn value(&self, names: &[impl AsRef<str>]) -> Option<&Yaml> {
        let value = names
            .iter()
            .try_fold(&self.plugins, |value, name| value.get(name.as_ref()))?;
        (*value != Yaml::Null).then_some(value)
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

/// A variable that turns something on.
pub(crate) fn is_on(value: &str) -> bool {
    ["1", "true", "yes", "on"].contains(&value.trim().to_lowercase().as_str())
}
