//! The model servers that have a name in `config.yaml`: `providers:`, and the older list `custom_providers:`.
//!
//! The rules and the texts of the log are from `hermes_cli/config_providers.py`, `hermes_cli/runtime_provider_custom.py`
//! and `hermes_cli/providers.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::BTreeSet,
    sync::{Mutex, PoisonError},
};

use ferrmes_redact::python::is_space;
use ferrmes_yaml::Yaml;
use reqwest::Url;
use serde_json::{Map, Value};
use tracing::warn;

use super::is_python_truthy;

const LOG: &str = "hermes_cli.config";

/// One server with a name.
#[derive(Clone, Debug, Default)]
pub(super) struct Server {
    pub(super) name: String,
    /// Its key in `providers:`. The older list has none.
    pub(super) key: Option<String>,
    pub(super) base_url: String,
    pub(super) secret: Secret,
    pub(super) api_mode: Option<String>,
    pub(super) headers: Vec<(String, String)>,
    pub(super) body: Map<String, Value>,
    /// The size of the context window of each model that has no size of its own.
    pub(super) context_length: Option<i64>,
    models: Vec<(String, Option<i64>)>,
    pub(super) usual_model: Option<String>,
    /// Whether Hermes asks the server for its models.
    pub(super) is_asked: bool,
}

/// Where the key of a server is.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Secret {
    pub(super) text: Option<String>,
    pub(super) variable: Option<String>,
    pub(super) is_from_a_command: bool,
}

impl Secret {
    /// Whether the settings of the server say where its key is.
    pub(super) fn is_declared(&self) -> bool {
        self.text.is_some() || self.variable.is_some() || self.is_from_a_command
    }

    /// The key that Hermes keeps in its store of keys. A word that cannot be a key counts only if the settings have no
    /// other place for one.
    pub(super) fn stored(&self) -> Option<&str> {
        let is_alone = self.variable.is_none() && !self.is_from_a_command;
        let text = self.text.as_deref();
        text.filter(|key| is_alone || super::config::is_key(key))
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Server {
    /// `custom:<name>`, the name of the server that stays when a person changes the shown one.
    pub(super) fn slug(&self) -> String {
        slug(self.key.as_deref().unwrap_or(&self.name))
    }

    pub(super) fn window_of(&self, model: &str) -> Option<i64> {
        let (_, tokens) = self.models.iter().find(|(name, _)| name == model)?;
        *tokens
    }

    /// The names of the models in `models`, each once (`_declared_model_ids`).
    pub(super) fn listed_models(&self) -> Vec<String> {
        each_once(self.models.iter().map(|(name, _)| &**name))
    }

    /// The model as the settings write it, if they name it for this server.
    pub(super) fn declared(&self, model: &str) -> Option<&str> {
        let models = self.models.iter().map(|(name, _)| name);
        models
            .chain(&self.usual_model)
            .map(String::as_str)
            .find(|name| name.to_lowercase() == model.to_lowercase())
    }

    pub(super) fn is_named(&self, wanted: &str) -> bool {
        names(&self.name, self.key.as_deref()).contains(wanted)
    }

    /// `_match_new_style_provider`: the entry as the person wrote it.
    fn as_written(key: &Yaml, entry: &Yaml) -> Option<Self> {
        let first = |names: &[&str]| names.iter().find_map(|name| filled(entry.get(name)));
        let text = |names: &[&str]| {
            let text = first(names)?.to_text().trim().to_owned();
            (!text.is_empty()).then_some(text)
        };
        let key = key.to_text().trim().to_owned();
        Some(Self {
            name: text(&["name"]).unwrap_or_else(|| key.clone()),
            key: Some(key),
            base_url: text(&["api", "url", "base_url"])?,
            secret: Secret {
                text: text(&["api_key"]),
                variable: text(&["key_env", "api_key_env"]),
                is_from_a_command: first(&["key_cmd"]).is_some(),
            },
            api_mode: first(&["api_mode", "transport"]).and_then(api_mode_of),
            headers: headers(entry),
            body: body(entry),
            context_length: size(entry),
            ..Self::default()
        })
    }

    /// `_normalize_custom_provider_entry`: the entry with the names of other programs and with a checked address.
    fn checked(key: Option<&Yaml>, entry: &Yaml) -> Option<Self> {
        let Yaml::Map(fields) = entry else {
            return None;
        };
        let key = key.map(|key| key.to_text().trim().to_owned());
        let key = key.filter(|key| !key.is_empty());
        let shown = key.as_deref().unwrap_or("?");
        warn_about_names(shown, entry, fields);
        let get = |name: &str| {
            entry.get(name).or_else(|| {
                let mut others = OTHER_NAMES.iter().filter(|(_, ours)| *ours == name);
                others.find_map(|(other, _)| entry.get(other))
            })
        };
        // Here, unlike in `as_written`, only a text counts.
        let text = |names: &[&str]| match names.iter().find_map(|name| filled(get(name)))? {
            Yaml::Text(text) => Some(text.trim().to_owned()).filter(|text| !text.is_empty()),
            _ => None,
        };
        let base_url = ["base_url", "url", "api"].into_iter().find_map(|name| {
            let address = text(&[name])?;
            if has_place_for_a_value(&address) || is_address(&address) {
                return Some(address);
            }
            warn!(
                target: LOG,
                "providers.{shown}: '{name}' value '{address}' is not a valid URL (no scheme or host) — skipped"
            );
            None
        })?;
        let name = filled(entry.get("name")).map(|name| name.to_text().trim().to_owned());
        Some(Self {
            name: name
                .filter(|name| !name.is_empty())
                .or_else(|| key.clone())?,
            base_url,
            secret: Secret {
                text: text(&["api_key"]),
                variable: text(&["key_env", "api_key_env"]),
                is_from_a_command: text(&["key_cmd"]).is_some(),
            },
            api_mode: ["api_mode", "transport"]
                .iter()
                .find_map(|name| filled(get(name)))
                .and_then(api_mode_of),
            headers: headers(entry),
            body: body(entry),
            context_length: get("context_length")
                .filter(|size| matches!(size, Yaml::Integer(_)))
                .and_then(above_zero),
            models: models(entry.get("models")),
            usual_model: text(&["model", "default_model"]),
            is_asked: !matches!(
                entry.get("discover_models"),
                Some(Yaml::Bool(_) | Yaml::Text(_))
            ) || is_asked(entry),
            key,
        })
    }
}

/// All servers of the settings, the older list first (`get_compatible_custom_providers`).
pub(super) fn all(file: &Yaml) -> Vec<Server> {
    let old = match file.get("custom_providers") {
        None | Some(Yaml::Null) => &[][..],
        Some(Yaml::List(old)) => old,
        Some(other) => {
            let class = match other {
                Yaml::Map(_) => "dict",
                Yaml::Text(_) => "str",
                Yaml::Bool(_) => "bool",
                Yaml::Float(_) => "float",
                _ => "int",
            };
            warn!(
                target: LOG,
                "custom_providers is a {class}, expected a list — skipping legacy entries; 'providers:' entries are \
                 still used. Move provider configs to the 'providers:' section."
            );
            &[]
        }
    };
    let old = old.iter().filter_map(|entry| Server::checked(None, entry));
    let new = entries(file).iter().filter(|(_, entry)| is_on(entry));
    let new = new.filter_map(|(key, entry)| Server::checked(Some(key), entry));
    let mut keys = BTreeSet::new();
    let mut places = BTreeSet::new();
    let mut all = Vec::new();
    for server in old.chain(new) {
        let key = server.key.as_ref().map(|key| key.to_lowercase());
        let place = (
            server.name.to_lowercase(),
            server.base_url.trim_end_matches('/').to_lowercase(),
            server
                .usual_model
                .as_ref()
                .map(|model| model.to_lowercase()),
        );
        if key.as_ref().is_some_and(|key| keys.contains(key)) || places.contains(&place) {
            continue;
        }
        keys.extend(key);
        places.insert(place);
        all.push(server);
    }
    all
}

/// The server that the name `wanted` means (`_select_named_custom_provider`). `all` gives the servers of the same file.
pub(super) fn find<'s>(
    file: &Yaml,
    all: impl FnOnce() -> &'s [Server],
    wanted: &str,
) -> Option<Server> {
    let wanted = hyphened(wanted);
    if wanted.is_empty() || wanted == "auto" {
        return None;
    }
    // The name of a vendor means an own server only if it is a key of `providers:`.
    let is_of_vendor = VENDORS.contains(&&*wanted);
    let is_meant =
        |key: &Yaml| !is_of_vendor || matches!(key, Yaml::Text(key) if hyphened(key) == wanted);
    let written = entries(file)
        .iter()
        .filter(|(key, entry)| is_meant(key) && is_on(entry))
        .filter_map(|(key, entry)| Server::as_written(key, entry))
        .find(|server| server.is_named(&wanted));
    if written.is_some() || is_of_vendor {
        return written;
    }
    if let Some(Yaml::Map(_)) = file.get("custom_providers") {
        warn!(
            target: "hermes_cli.runtime_provider",
            "custom_providers in config.yaml is a dict, not a list. Each entry must be prefixed with '-' in YAML. \
             Run 'hermes doctor' for details."
        );
        // They say what is wrong with them too.
        all();
        return None;
    }
    all()
        .iter()
        .find(|server| server.is_named(&wanted))
        .cloned()
}

/// The entry of `providers:` whose key a person wrote after `/model --provider` (`resolve_user_provider`). It can be off:
/// Hermes finds that out with the next message.
pub(super) fn of_key(file: &Yaml, wanted: &str) -> Option<Server> {
    let (key, entry) = entry_at(file, wanted)?;
    Server::as_written(key, entry)
}

fn entry_at<'f>(file: &'f Yaml, wanted: &str) -> Option<&'f (Yaml, Yaml)> {
    let entries = entries(file);
    let lower = wanted.to_lowercase();
    let is_exact = |key: &Yaml| matches!(key, Yaml::Text(key) if key == wanted);
    let is_alike =
        |key: &Yaml| matches!(key, Yaml::Text(key) if key.trim().to_lowercase() == lower);
    let mut exact = entries.iter().filter(|(key, _)| is_exact(key));
    let alike = || entries.iter().find(|(key, _)| is_alike(key));
    exact.next().or_else(alike)
}

/// Whether `name` is the key of an entry in `providers:` that has no address.
pub(super) fn has_no_address(file: &Yaml, name: &str) -> bool {
    entry_at(file, name).is_some_and(|(key, entry)| Server::as_written(key, entry).is_none())
}

/// The servers whose settings name the model, each with the name that `/model` gives it and the model as it is written
/// (`_configured_provider_matches`). An entry of `providers:` counts also without an address.
pub(super) fn with_model(file: &Yaml, all: &[Server], model: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut add = |name: String, model: Option<&str>| {
        let is_new = found.iter().all(|(known, _)| *known != name);
        if let Some(model) = model.filter(|_| is_new) {
            found.push((name, model.to_owned()));
        }
    };
    let mut rows = Vec::new();
    for (key, entry) in entries(file) {
        let (Yaml::Text(key_text), Yaml::Map(_)) = (key, entry) else {
            continue;
        };
        add(
            key_text.clone(),
            declared_as_written(entry, model).as_deref(),
        );
        if let Some(row) = Server::checked(Some(key), entry) {
            rows.push((key_text, row));
        }
    }
    for server in all {
        let same = rows.iter().find(|(_, row)| row.is_same(server));
        let name = same.map_or_else(
            || format!("custom:{}", server.name),
            |(key, _)| (*key).clone(),
        );
        add(name, server.declared(model));
    }
    found.sort();
    found
}

/// The model in `models`, `model` or `default_model` of an entry, as the entry writes it.
fn declared_as_written(entry: &Yaml, model: &str) -> Option<String> {
    let of_list = listed_models(entry.get("models")).into_iter();
    let usual = ["model", "default_model"].map(|name| match entry.get(name) {
        Some(Yaml::Text(name)) => name.trim().to_owned(),
        _ => String::new(),
    });
    let wanted = model.trim().to_lowercase();
    of_list
        .chain(usual)
        .find(|name| !name.is_empty() && name.to_lowercase() == wanted)
}

/// The model of the server `provider` that a person wrote as `<server>/<model>` (`_resolve_named_custom_model_id`).
pub(super) fn listed(all: &[Server], provider: &str, model: &str) -> Option<String> {
    let (server_name, wanted) = model.split_once('/')?;
    let (server_name, wanted) = (server_name.trim().to_lowercase(), wanted.trim());
    if server_name.is_empty() || wanted.is_empty() {
        return None;
    }
    let is_meant = |server: &&Server| {
        server.is_named(provider) && server.is_named(&format!("custom:{server_name}"))
    };
    let models = all
        .iter()
        .filter(is_meant)
        .flat_map(|server| &server.models);
    let mut names = models.map(|(name, _)| name);
    names
        .find(|name| name.to_lowercase() == wanted.to_lowercase())
        .cloned()
}

impl Server {
    /// `_configured_provider_identity`.
    fn is_same(&self, other: &Self) -> bool {
        self.name.to_lowercase() == other.name.to_lowercase()
            && is_same_address(&self.base_url, &other.base_url)
            && self.secret == other.secret
            && self.api_mode == other.api_mode
    }
}

/// Whether `providers.<name>.enabled` turns the server off.
pub(super) fn is_off(file: &Yaml, name: &str) -> bool {
    let entry = file.get("providers").and_then(|servers| servers.get(name));
    entry.is_some_and(|entry| matches!(entry, Yaml::Map(_)) && !is_on(entry))
}

/// Whether a vendor of models has this name in Hermes.
pub(super) fn is_vendor(name: &str) -> bool {
    VENDORS.contains(&name) || VENDOR_ALIASES.contains(&name)
}

/// Whether Hermes keeps the name for a vendor, so that only a key in `providers:` can take it.
pub(super) fn is_name_of_vendor(name: &str) -> bool {
    VENDORS.contains(&&*hyphened(name))
}

/// Two addresses of one server can differ in the letters of the host, the usual port and the last slash.
pub(super) fn is_same_address(one: &str, other: &str) -> bool {
    let plain = |address: &str| {
        let address = address.trim();
        let parsed = Url::parse(address).map_or_else(|_| address.to_owned(), String::from);
        parsed.trim_end_matches('/').to_owned()
    };
    !one.trim().is_empty() && plain(one) == plain(other)
}

/// `get_label`
pub(super) fn label(provider: &str) -> String {
    const LOCAL: [&str; 7] = [
        "custom",
        "local",
        "ollama",
        "vllm",
        "llamacpp",
        "llama.cpp",
        "llama-cpp",
    ];
    let provider = provider.trim_matches(is_space).to_lowercase();
    if LOCAL.contains(&&*provider) {
        "Custom endpoint".to_owned()
    } else {
        provider
    }
}

/// `custom_provider_slug`.
pub(super) fn slug(name: &str) -> String {
    let name = hyphened(name);
    if name.starts_with("custom:") {
        name
    } else {
        format!("custom:{name}")
    }
}

/// `custom_provider_aliases`: every name that a person can use for a server.
pub(super) fn names(name: &str, key: Option<&str>) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for name in [Some(name), key].into_iter().flatten() {
        let raw = name.trim().to_lowercase();
        if raw.is_empty() {
            continue;
        }
        let hyphened = hyphened(&raw);
        if let Some(rest) = hyphened
            .strip_prefix("custom:")
            .filter(|rest| !rest.is_empty())
        {
            names.extend([rest.to_owned(), format!("custom:{hyphened}")]);
        }
        names.extend([slug(&hyphened), hyphened, raw]);
    }
    names
}

pub(super) fn hyphened(name: &str) -> String {
    name.trim().to_lowercase().replace(' ', "-")
}

pub(super) fn entries(file: &Yaml) -> &[(Yaml, Yaml)] {
    match file.get("providers") {
        Some(Yaml::Map(entries)) => entries,
        _ => &[],
    }
}

/// `is_provider_enabled`. What is no map is not on.
pub(super) fn is_on(entry: &Yaml) -> bool {
    if !matches!(entry, Yaml::Map(_)) {
        return false;
    }
    match entry.get("enabled") {
        None => true,
        Some(Yaml::Text(text)) => !super::config::is_no(text),
        Some(other) => is_python_truthy(&other.to_json()),
    }
}

pub(super) fn filled(value: Option<&Yaml>) -> Option<&Yaml> {
    value.filter(|value| is_python_truthy(&value.to_json()))
}

/// `_discover_flag`.
pub(super) fn is_asked(entry: &Yaml) -> bool {
    match entry.get("discover_models") {
        None => true,
        Some(Yaml::Text(text)) => !["false", "no", "0"].contains(&&*text.to_lowercase()),
        Some(other) => is_python_truthy(&other.to_json()),
    }
}

/// The names of the models in `models`, in each form that the setting can have (`_declared_model_ids`).
pub(super) fn listed_models(listed: Option<&Yaml>) -> Vec<String> {
    match listed {
        Some(Yaml::Text(name)) => each_once([&**name]),
        listed => each_once(models(listed).iter().map(|(name, _)| &**name)),
    }
}

fn each_once<'n>(names: impl IntoIterator<Item = &'n str>) -> Vec<String> {
    let mut known = BTreeSet::new();
    let names = names.into_iter().map(str::trim);
    names
        .filter(|name| !name.is_empty() && known.insert(name.to_lowercase()))
        .map(str::to_owned)
        .collect()
}

fn size(entry: &Yaml) -> Option<i64> {
    above_zero(entry.get("context_length")?)
}

fn above_zero(size: &Yaml) -> Option<i64> {
    size.to_integer().filter(|size| *size > 0)
}

fn api_mode_of(setting: &Yaml) -> Option<String> {
    match setting {
        Yaml::Text(name) => api_mode(name),
        _ => None,
    }
}

/// `_parse_api_mode`: the name that Hermes uses for a way to talk to a server. A name that nobody knows is none.
pub(super) fn api_mode(name: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    let name = match &*name {
        "openai" | "openai_chat" | "openai-chat" | "chat-completions" | "chatcompletions" => {
            "chat_completions"
        }
        "responses" | "openai_responses" | "openai-responses" => "codex_responses",
        "anthropic" | "anthropic-messages" | "messages" => "anthropic_messages",
        "bedrock" | "bedrock-converse" => "bedrock_converse",
        name => name,
    };
    let is_known = [
        "chat_completions",
        "codex_responses",
        "anthropic_messages",
        "bedrock_converse",
        "codex_app_server",
    ]
    .contains(&name);
    is_known.then(|| name.to_owned())
}

/// The values can be secrets, so they never go into a log.
pub(super) fn headers(entry: &Yaml) -> Vec<(String, String)> {
    let Some(Yaml::Map(headers)) = entry.get("extra_headers") else {
        return Vec::new();
    };
    let given = headers.iter().filter(|(_, value)| *value != Yaml::Null);
    given
        .map(|(name, value)| (name.to_text(), value.to_text()))
        .collect()
}

fn body(entry: &Yaml) -> Map<String, Value> {
    match entry.get("extra_body").map(Yaml::to_json) {
        Some(Value::Object(body)) => body,
        _ => Map::new(),
    }
}

/// `_normalize_provider_models`: a map, a list of names, or a list of maps with an `id`.
fn models(models: Option<&Yaml>) -> Vec<(String, Option<i64>)> {
    match models {
        Some(Yaml::Map(models)) => {
            let is_mark = |name: &str| {
                [
                    "__discovered_model_catalog__",
                    "__explicit_model_allowlist__",
                ]
                .contains(&name)
            };
            let models = models.iter().filter_map(|(name, model)| match name {
                Yaml::Text(name) if !is_mark(name) => Some((name.clone(), size(model))),
                _ => None,
            });
            models.collect()
        }
        Some(Yaml::List(models)) => {
            let text = |name: Option<&Yaml>| match name {
                Some(Yaml::Text(name)) if !name.trim().is_empty() => Some(name.trim().to_owned()),
                _ => None,
            };
            let models = models.iter().filter_map(|model| match model {
                Yaml::Map(_) => {
                    let name = text(model.get("id")).or_else(|| text(model.get("name")))?;
                    Some((name, size(model)))
                }
                name => Some((text(Some(name))?, None)),
            });
            models.collect()
        }
        _ => Vec::new(),
    }
}

/// The fields for `model` on one of the servers at an address. Only a chat whose provider is `custom` or
/// `custom:<name>` gets some (`_custom_provider_extra_body_for_agent` in `agent/agent_init.py`).
pub(super) fn fields<'s>(
    here: impl Iterator<Item = &'s Server>,
    provider: &str,
    model: &str,
) -> Option<Map<String, Value>> {
    let provider = provider.trim().to_lowercase();
    let wanted = match provider.split_once(':') {
        None if provider == "custom" => "",
        Some(("custom", name)) => name.trim(),
        _ => return None,
    };
    let is = |name: &str, other: &str| name.trim().to_lowercase() == other.trim().to_lowercase();
    let is_wanted = |server: &&Server| {
        let names = [Some(&server.name), server.key.as_ref()];
        wanted.is_empty() || names.into_iter().flatten().any(|name| is(name, wanted))
    };
    let mut of_all_models = None;
    for server in here
        .filter(is_wanted)
        .filter(|server| !server.body.is_empty())
    {
        let usual = server.usual_model.as_deref();
        match usual.filter(|usual| !usual.trim().is_empty()) {
            None => {
                of_all_models.get_or_insert(&server.body);
            }
            Some(usual) => {
                let mut models = server.models.iter().map(|(name, _)| &**name);
                if is(usual, model) || models.any(|name| is(name, model)) {
                    return Some(server.body.clone());
                }
            }
        }
    }
    of_all_models.cloned()
}

/// `${NAME}` and `{region}` get their values later.
fn has_place_for_a_value(address: &str) -> bool {
    address
        .split_once('{')
        .is_some_and(|(_, rest)| rest.find('}').is_some_and(|end| end > 0))
}

fn is_address(address: &str) -> bool {
    Url::parse(address).is_ok_and(|url| url.has_host())
}

fn warn_about_names(shown: &str, entry: &Yaml, fields: &[(Yaml, Yaml)]) {
    static WARNED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());
    let is_new = |what: String| {
        let mut warned = WARNED.lock().unwrap_or_else(PoisonError::into_inner);
        warned.insert(what)
    };
    for (other, ours) in OTHER_NAMES.iter().skip(1) {
        let is_used = entry.get(other).is_some() && entry.get(ours).is_none();
        if is_used && is_new(format!("{shown} camel:{other}")) {
            warn!(
                target: LOG,
                "providers.{shown}: camelCase key '{other}' auto-mapped to '{ours}' (use snake_case to avoid this \
                 warning)"
            );
        }
    }
    let is_known = |name: &str| {
        KNOWN_FIELDS.contains(&name) || OTHER_NAMES.iter().any(|(other, _)| *other == name)
    };
    let names = fields.iter().map(|(name, _)| name.to_text());
    let unknown: BTreeSet<_> = names.filter(|name| !is_known(name)).collect();
    let unknown = unknown.into_iter().collect::<Vec<_>>().join(", ");
    if !unknown.is_empty() && is_new(format!("{shown} unknown:{unknown}")) {
        warn!(target: LOG, "providers.{shown}: unknown config keys ignored: {unknown}");
    }
}

/// Names of fields from other programs. The first one is also a name in Hermes, so it gives no warning.
const OTHER_NAMES: [(&str, &str); 10] = [
    ("api_key_env", "key_env"),
    ("apiKey", "api_key"),
    ("baseUrl", "base_url"),
    ("apiMode", "api_mode"),
    ("keyEnv", "key_env"),
    ("apiKeyEnv", "key_env"),
    ("defaultModel", "default_model"),
    ("contextLength", "context_length"),
    ("rateLimitDelay", "rate_limit_delay"),
    ("sessionAffinityHeader", "session_affinity_header"),
];

const KNOWN_FIELDS: [&str; 27] = [
    "provider",
    "name",
    "api",
    "url",
    "base_url",
    "api_key",
    "key_env",
    "key_cmd",
    "api_mode",
    "transport",
    "model",
    "default_model",
    "models",
    "models_discovered",
    "context_length",
    "rate_limit_delay",
    "request_timeout_seconds",
    "stale_timeout_seconds",
    "discover_models",
    "extra_body",
    "extra_headers",
    "capabilities",
    "ssl_ca_cert",
    "ssl_verify",
    "catalog_provider",
    "session_affinity_header",
    "gemini_api",
];

/// The vendors that Hermes knows. `resolve_provider` gives each of these names back as it is.
const VENDORS: &[&str] = &[
    "actual",
    "ai-gateway",
    "alibaba",
    "alibaba-cn",
    "alibaba-coding-plan",
    "alibaba-coding-plan-cn",
    "alibaba-token-plan",
    "alibaba-token-plan-cn",
    "anthropic",
    "arcee",
    "azure-foundry",
    "bedrock",
    "commandcode",
    "commandcode-anthropic",
    "deepinfra",
    "deepseek",
    "fireworks",
    "gmi",
    "huggingface",
    "kilocode",
    "kimi-coding",
    "kimi-coding-cn",
    "lmstudio",
    "meta-ai",
    "minimax",
    "minimax-cn",
    "minimax-oauth",
    "nebius-token-factory",
    "nous",
    "novita",
    "nvidia",
    "ollama-cloud",
    "openai-api",
    "openai-codex",
    "opencode-go",
    "opencode-zen",
    "openrouter",
    "qwen-oauth",
    "router",
    "stepfun",
    "tencent-tokenhub",
    "tencent-tokenplan",
    "upstage",
    "vertex",
    "xai",
    "xai-oauth",
    "xiaomi",
    "zai",
];

/// The other names of the vendors.
const VENDOR_ALIASES: &[&str] = &[
    "aci",
    "actual-computer",
    "actualcomputer",
    "ai_gateway",
    "aigateway",
    "alibaba-cloud",
    "alibaba-cloud-cn",
    "alibaba-coding",
    "alibaba-coding-cn",
    "alibaba_coding",
    "aliyun",
    "amazon",
    "amazon-bedrock",
    "arcee-ai",
    "arceeai",
    "aws",
    "aws-bedrock",
    "azure",
    "azure-ai",
    "azure-ai-foundry",
    "build-nvidia",
    "claude",
    "claude-code",
    "claude-oauth",
    "codex",
    "commandcode-chat",
    "commandcode-claude",
    "custom",
    "dashscope",
    "dashscope-cn",
    "dashscope-coding",
    "dashscope-coding-cn",
    "dashscope-token-plan",
    "dashscope-token-plan-cn",
    "deep-infra",
    "deep-seek",
    "deepinfra-ai",
    "deepseek-chat",
    "fireworks-ai",
    "fw",
    "gcp-vertex",
    "glm",
    "gmi-cloud",
    "gmicloud",
    "go",
    "google-vertex",
    "grok",
    "hf",
    "hugging-face",
    "huggingface-hub",
    "kilo",
    "kilo-code",
    "kilo-gateway",
    "kimi",
    "kimi-cn",
    "kimi-for-coding",
    "llama-cpp",
    "llama.cpp",
    "llamacpp",
    "local",
    "meta",
    "mimo",
    "mini-max",
    "minimax-china",
    "minimax-global",
    "minimax-oauth-io",
    "minimax-portal",
    "minimax_cn",
    "minimax_oauth",
    "model-api",
    "moonshot",
    "moonshot-cn",
    "msl",
    "muse",
    "muse-spark",
    "nebius",
    "nebius-tf",
    "nebius-tokenfactory",
    "nemotron",
    "nim",
    "nous-portal",
    "nousresearch",
    "novita-ai",
    "novitaai",
    "nvidia-nim",
    "ollama",
    "ollama_cloud",
    "openai_codex",
    "opencode",
    "opencode-go-sub",
    "opencode_go",
    "opencode_zen",
    "or",
    "qwen",
    "qwen-cli",
    "qwen-dashscope",
    "qwen-portal",
    "ramp",
    "ramp-router",
    "router.com",
    "solar",
    "step",
    "stepfun-coding-plan",
    "token-factory",
    "tokenfactory",
    "vercel",
    "vercel-ai-gateway",
    "vertex-ai",
    "vertexai",
    "vllm",
    "x-ai",
    "x.ai",
    "xiaomi-mimo",
    "z-ai",
    "z.ai",
    "zen",
    "zhipu",
];
