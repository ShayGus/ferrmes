//! Which variables of the environment are keys of Hermes. A command never gets them.
//!
//! The rules are copied from `terminal_backends/local_env_policy.py` of Hermes Agent v1.0.8 (MIT, see
//! `test-kit/HERMES-LICENSE`). `test-kit/terminal_oracle.py` takes the name lists in `data/` from a run of Hermes,
//! because Hermes builds them from its providers, tools and platforms.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use ferrmes_yaml::Yaml;
use regex::Regex;

use crate::text::python_strip;

/// Keys and settings of providers, tools and platforms. The user can let no name of this list through.
static PROVIDER_KEYS: LazyLock<HashSet<&str>> =
    LazyLock::new(|| include_str!("data/provider_keys.txt").lines().collect());
/// The names of the first list that come from the plugins in the package of Hermes.
static PLUGIN_KEYS: LazyLock<HashSet<&str>> =
    LazyLock::new(|| include_str!("data/plugin_keys.txt").lines().collect());
/// Keys that no program may get, not even one that works with the keys of a provider.
static ALWAYS_HIDDEN_KEYS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    include_str!("data/always_hidden_keys.txt")
        .lines()
        .collect()
});

/// The variables that hold the token of a secret store: the section, the setting that renames it, and the usual name.
const STORE_TOKENS: [(&str, &str, &str); 2] = [
    ("bitwarden", "access_token_env", "BWS_ACCESS_TOKEN"),
    (
        "onepassword",
        "service_account_token_env",
        "OP_SERVICE_ACCOUNT_TOKEN",
    ),
];

static KEY_NAME_FIELD: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|_)(?:key|token|secret|password)_env\n?$").ok());
static KEY_FIELD: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|_)(?:key|token|secret|password)\n?$").ok());
static REFERENCE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\$\{([^}]+)\}").ok());
static OTHER_SOURCE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[a-z][a-z0-9_-]*:").ok());

/// The names that the settings of one home add to the fixed lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NamedKeys {
    /// In upper case.
    names: BTreeSet<String>,
    /// Whether `HERMES_BUNDLED_PLUGINS` names a folder that is not there. Hermes then has no names of plugins.
    lacks_plugins: bool,
}

impl NamedKeys {
    /// Reads the names from the config file as it is written, before any `${NAME}` becomes a value.
    pub(crate) fn from_config(config: &Yaml, variable: impl Fn(&str) -> Option<String>) -> Self {
        let lacks_plugins = variable("HERMES_BUNDLED_PLUGINS")
            .is_some_and(|folder| !folder.is_empty() && !Path::new(&folder).is_dir());
        Self {
            names: Self::names_of(config, variable),
            lacks_plugins,
        }
    }

    fn names_of(config: &Yaml, variable: impl Fn(&str) -> Option<String>) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        let Yaml::Map(sections) = config else {
            return store_tokens(config);
        };
        for (_, section) in sections.iter().filter(|(name, _)| !is_mcp(name)) {
            collect_key_names(section, &mut names);
        }
        // The top level is a map like any other, so its own fields count too.
        collect_own_key_names(sections, &mut names);
        let mut found: BTreeSet<String> = names.iter().map(|name| name.to_uppercase()).collect();
        for template in names.iter().filter(|name| name.contains("${")) {
            let expanded = expand(template, &variable);
            let name = python_strip(&expanded);
            if !name.is_empty() && !name.contains("${") {
                found.insert(name.to_uppercase());
            }
        }
        let mut references = BTreeSet::new();
        collect_references(sections, true, &mut references);
        if let Some(Yaml::Map(servers)) = config.get("mcp_servers") {
            for (_, server) in servers {
                if let Some(Yaml::Map(headers)) = server.get("headers") {
                    for (_, value) in headers {
                        add_references(value, &mut references);
                    }
                }
            }
        }
        // `model.api` is the key of the main model. In other places `api` is an address.
        if let Some(api) = config.get("model").and_then(|model| model.get("api")) {
            add_references(api, &mut references);
        }
        found.extend(references.iter().map(|name| name.to_uppercase()));
        found.extend(store_tokens(config));
        found
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }

    /// Whether the settings name this variable, or the variable it is a numbered copy of.
    pub(crate) fn contains(&self, name: &str) -> bool {
        let upper = name.to_uppercase();
        self.names.contains(&upper) || self.names.contains(without_number(&upper))
    }
}

fn store_tokens(config: &Yaml) -> BTreeSet<String> {
    let secrets = config.get("secrets");
    let mut names = BTreeSet::new();
    for (section, setting, usual) in STORE_TOKENS {
        names.insert(usual.to_owned());
        let renamed = secrets
            .and_then(|secrets| secrets.get(section))
            .and_then(|section| section.get(setting))
            .filter(|value| is_true(value))
            .map(Yaml::to_text);
        names.extend(renamed.map(|name| name.to_uppercase()));
    }
    names
}

/// `bool(value)` of Python.
pub(crate) fn is_true(value: &Yaml) -> bool {
    match value {
        Yaml::Null => false,
        Yaml::Bool(is_true) => *is_true,
        Yaml::Integer(digits) => !digits.trim_start_matches(['-', '+', '0']).is_empty(),
        Yaml::Float(number) => *number != 0.0,
        Yaml::Text(text) => !text.is_empty(),
        Yaml::List(items) => !items.is_empty(),
        Yaml::Map(pairs) => !pairs.is_empty(),
        Yaml::Date(_) | Yaml::Time(_) | Yaml::ListAgain | Yaml::MapAgain => true,
    }
}

fn is_mcp(name: &Yaml) -> bool {
    matches!(name, Yaml::Text(name) if name == "mcp_servers")
}

/// `keyEnv` as `key_Env`. The readers of a provider accept both forms.
fn field_name(key: &Yaml) -> String {
    let mut result = String::new();
    let mut before = ' ';
    for letter in key.to_text().chars() {
        if letter.is_ascii_uppercase() && (before.is_ascii_lowercase() || before.is_ascii_digit()) {
            result.push('_');
        }
        result.push(letter);
        before = letter;
    }
    result
}

fn matches(pattern: &LazyLock<Option<Regex>>, text: &str) -> bool {
    pattern
        .as_ref()
        .is_some_and(|pattern| pattern.is_match(text))
}

fn collect_own_key_names(pairs: &[(Yaml, Yaml)], names: &mut BTreeSet<String>) {
    for (key, value) in pairs {
        if let Yaml::Text(value) = value
            && matches(&KEY_NAME_FIELD, &field_name(key))
        {
            let name = python_strip(value);
            if !name.is_empty() {
                names.insert(name.to_owned());
            }
        }
    }
}

/// The names in fields such as `api_key_env`, anywhere in the value.
fn collect_key_names(value: &Yaml, names: &mut BTreeSet<String>) {
    match value {
        Yaml::List(items) => {
            for item in items {
                collect_key_names(item, names);
            }
        }
        Yaml::Map(pairs) => {
            collect_own_key_names(pairs, names);
            for (_, value) in pairs {
                collect_key_names(value, names);
            }
        }
        _ => {}
    }
}

/// The names that a field with a key takes from the environment, as in `api_key: ${NAME}`.
fn collect_references(pairs: &[(Yaml, Yaml)], is_top: bool, names: &mut BTreeSet<String>) {
    fn walk(value: &Yaml, names: &mut BTreeSet<String>) {
        match value {
            Yaml::List(items) => items.iter().for_each(|item| walk(item, names)),
            Yaml::Map(pairs) => collect_references(pairs, false, names),
            _ => {}
        }
    }
    for (key, value) in pairs.iter().filter(|(key, _)| !(is_top && is_mcp(key))) {
        if matches!(value, Yaml::Text(_)) && matches(&KEY_FIELD, &field_name(key)) {
            add_references(value, names);
        } else {
            walk(value, names);
        }
    }
}

fn add_references(value: &Yaml, names: &mut BTreeSet<String>) {
    let (Yaml::Text(text), Some(pattern)) = (value, REFERENCE.as_ref()) else {
        return;
    };
    names.extend(
        pattern
            .captures_iter(text)
            .filter_map(|found| reference_name(&found[1]).map(str::to_owned)),
    );
}

/// The variable that the text between `${` and `}` reads. A reference to a secret store reads none.
fn reference_name(body: &str) -> Option<&str> {
    let body = python_strip(body);
    if let Some(name) = body.strip_prefix("env:") {
        let name = python_strip(name);
        (!name.is_empty()).then_some(name)
    } else {
        (!matches(&OTHER_SOURCE, body)).then_some(body)
    }
}

fn expand(text: &str, variable: impl Fn(&str) -> Option<String>) -> String {
    let Some(pattern) = REFERENCE.as_ref() else {
        return text.to_owned();
    };
    let value = |found: &regex::Captures<'_>| {
        reference_name(&found[1])
            .and_then(&variable)
            .unwrap_or_else(|| found[0].to_owned())
    };
    pattern.replace_all(text, value).into_owned()
}

/// The name without the number at its end. `KEY_2` is a copy of `KEY`, for a provider with more keys. A sign such as `²`
/// is no digit for Python.
fn without_number(name: &str) -> &str {
    static NUMBER: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"_\p{Nd}+$").ok());
    let number = NUMBER.as_ref().and_then(|pattern| pattern.find(name));
    number.map_or(name, |number| &name[..number.start()])
}

/// A secret of Hermes itself under a name that no list can hold.
pub(crate) fn is_internal_secret(name: &str) -> bool {
    let name = name.to_uppercase();
    let ends = |ends: &[&str]| ends.iter().any(|end| name.ends_with(end));
    name.starts_with("HERMES_BRIDGED_")
        || (name.starts_with("AUXILIARY_") && ends(&["_API_KEY", "_BASE_URL"]))
        || name == "HERMES_MODEL_API_KEY"
        || name == "HERMES_DELEGATION_API_KEY"
        || ((name.starts_with("HERMES_CUSTOM_") || name.starts_with("HERMES_PROVIDER_"))
            && ends(&["_API_KEY"]))
        || (name.starts_with("GATEWAY_RELAY_") && ends(&["_SECRET", "_KEY", "_TOKEN"]))
}

/// A key that no setting can let through. The names of 1Password open its vault.
pub(crate) fn is_always_hidden(name: &str) -> bool {
    let name = name.to_uppercase();
    ALWAYS_HIDDEN_KEYS.contains(name.as_str())
        || ["OP_CONNECT_HOST", "OP_CONNECT_TOKEN", "OP_SESSION"].contains(&name.as_str())
        || name.starts_with("OP_SESSION_")
}

/// A key of a provider, a tool or a platform, also with a number at its end.
pub(crate) fn is_provider_key(name: &str, named: &NamedKeys) -> bool {
    let upper = name.to_uppercase();
    let is_listed =
        |name| PROVIDER_KEYS.contains(name) && !(named.lacks_plugins && PLUGIN_KEYS.contains(name));
    is_listed(name)
        || is_listed(&upper)
        || is_listed(without_number(&upper))
        || named.contains(name)
}

/// A key that neither a skill nor the user can let through to a command.
pub(crate) fn is_key_of_hermes(name: &str, named: &NamedKeys) -> bool {
    is_internal_secret(name) || is_always_hidden(name) || is_provider_key(name, named)
}

/// A variable of the platform Buzz. Its agents need it for the program `buzz`.
pub(crate) fn is_buzz(name: &str) -> bool {
    name.to_uppercase().starts_with("BUZZ_")
}
