//! Reads the settings that this part of the gateway uses from `config.yaml` and `.env`.

mod beside;
mod offers;
mod unnamed;

use std::{
    fmt, fs, io,
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::Duration,
};

use ferrmes_plugins::LoopLimits;
pub(super) use ferrmes_settings::{Environment, settings_alone};
use ferrmes_storage::DatabaseSettings;
use ferrmes_tools::is_truthy_value;
use ferrmes_types::str_repr;
use ferrmes_yaml::{Yaml, safe_load};
use reqwest::{
    Url,
    header::{HeaderMap, HeaderName, HeaderValue},
};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use tracing::level_filters::LevelFilter;

use super::{
    dialect::Thinking,
    servers::{self, Server},
    stopping::whole_number,
    text::strip,
    windows::{Pin, Window, window},
};
use crate::logging::{Limit, LogSettings};
pub(super) use beside::{OwnServer, is_program};
pub(super) use offers::{Current, Offer, OldEntry};

const DEFAULT_IDLE_EXIT: Duration = Duration::from_mins(10);
const DEFAULT_ATTEMPTS: NonZeroU32 = NonZeroU32::new(3).unwrap();
const DEFAULT_RECONNECTIONS: u32 = 2;
const DEFAULT_ROUNDS: u32 = 5;
const DEFAULT_NETWORK_WAIT: Duration = Duration::from_hours(6);
const DEFAULT_TIME_OF_PROGRAMS: Duration = Duration::from_secs(30);
const DEFAULT_RESTART_WARNING: Duration = Duration::from_mins(30);
const DEFAULT_SILENCE: Duration = Duration::from_mins(30);
const DEFAULT_LOOP_LIMITS: LoopLimits = LoopLimits {
    interval: Duration::from_secs(30),
    timeout: Duration::from_secs(10),
    max_strikes: 3,
};
/// Hermes sends this text to a server that needs no key.
pub(super) const NO_KEY: &str = "no-key-required";
const PROVIDER_VARIABLE: &str = "HERMES_INFERENCE_PROVIDER";

/// Whether the text of a [`RouteError`] says that nobody knows the provider.
pub(super) fn names_unknown_provider(problem: &str) -> bool {
    problem.starts_with("Unknown provider '")
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ConfigError {
    #[error("cannot read {path}", path = .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{path} has a mistake: {reason}", path = .path.display())]
    Invalid { path: PathBuf, reason: String },
}

/// The settings are complete, but this port cannot use them.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(super) enum RouteError {
    #[error("no model is set. Set `model.default` in config.yaml")]
    NoModel,
    #[error(
        "ferrmes cannot use the provider `{0}` yet. It can use only `provider: custom` with a `base_url`, or a server \
         of your own from `providers:` in config.yaml"
    )]
    Provider(String),
    #[error(
        "Unknown provider '{0}'. Check 'ferrmes model' for available providers, or run 'ferrmes doctor' to diagnose \
         config issues."
    )]
    Unknown(String),
    #[error(
        "Unknown provider '{0}'. Check 'ferrmes model' for available providers, or define it in config.yaml under \
         'providers:'."
    )]
    UnknownChoice(String),
    #[error(
        "{label} is not connected: no API key or login was found for it. Add one with `hermes auth add {name}`, or pick \
         a connected provider in /model.\n  Details: {reason}"
    )]
    NotConnected {
        label: String,
        name: String,
        reason: String,
    },
    #[error("provider '{0}' is disabled in config (providers.{0}.enabled: false)")]
    Off(String),
    #[error(
        "provider '{0}' has no endpoint configured, so the request is not sent anywhere (it would otherwise fall back \
         to OpenRouter). Set providers.{0}.base_url or model.base_url in config.yaml."
    )]
    NoEndpoint(String),
    #[error(
        "provider '{0}' resolved without credentials (no endpoint or API key configured). If this is a named custom \
         provider, use its real name (see providers: in config.yaml)."
    )]
    NoCredentials(String),
    #[error(
        "ferrmes cannot use `key_cmd` of the provider `{0}` yet. It can use only `api_key` and `key_env`"
    )]
    KeyCommand(String),
    #[error("the address of the provider `{name}` is not an http or https address: `{address}`")]
    Address { name: String, address: String },
    /// The value can be a secret, so the message does not have it.
    #[error("`extra_headers` of the provider `{name}` has a wrong header: `{header}`")]
    Header { name: String, header: String },
    #[error(
        "'{model}' is declared by multiple configured providers ({names}). Re-run with --provider <slug> to choose \
         which one to use."
    )]
    Several { model: String, names: String },
    #[error(
        "No model detected on {server} ({address}). Specify the model explicitly: /model <model-name> --provider {name}"
    )]
    NoModelOfServer {
        server: String,
        address: String,
        name: String,
    },
    #[error("ferrmes cannot use `api_mode: {0}` yet. It can use only `chat_completions`")]
    ApiMode(String),
    #[error("`model.base_url` is not an http or https address: `{0}`")]
    BaseUrl(String),
}

/// The settings from `config.yaml` and `.env`.
pub(super) struct Config {
    /// The whole file. JSON has no date and no very large number, so the sections with numbers stay in this form.
    file: Yaml,
    model: ModelSettings,
    database: DatabaseSettings,
    env: Environment,
    servers: OnceLock<Vec<Server>>,
    /// True when `config.yaml` could not be parsed at startup (even if a good copy was recovered).
    /// Hermes keeps `loop_watchdog` and `gateway.standalone` at defaults in this case.
    broken_file: bool,
}

/// The settings of the model. As in Hermes, a wrong value of one setting counts as no value, but a wrong `model` is a
/// mistake.
#[derive(Default, Deserialize)]
#[serde(default)]
struct ModelFile {
    model: Option<Model>,
    // Older files have these settings of the model here.
    #[serde(deserialize_with = "text_or_number")]
    provider: Option<String>,
    #[serde(deserialize_with = "text_or_number")]
    base_url: Option<String>,
    #[serde(deserialize_with = "text_or_number")]
    api_base: Option<String>,
    context_length: Value,
}

#[derive(Deserialize)]
#[serde(try_from = "Value")]
enum Model {
    Name(String),
    Section(Box<ModelSection>),
}

impl TryFrom<Value> for Model {
    type Error = serde_json::Error;

    fn try_from(model: Value) -> Result<Self, Self::Error> {
        // `serde` would also make a section of a list.
        if model.is_object() {
            serde_json::from_value(model).map(Self::Section)
        } else {
            serde_json::from_value(model).map(Self::Name)
        }
    }
}

/// The `model` section as it can be in the file. The first of the three names that has a text counts.
#[derive(Default, Deserialize)]
#[serde(default)]
struct ModelSection {
    default: ModelName,
    model: ModelName,
    name: ModelName,
    #[serde(deserialize_with = "text_or_number")]
    provider: Option<String>,
    #[serde(deserialize_with = "text_or_number")]
    base_url: Option<String>,
    /// The name of `base_url` in other programs.
    #[serde(deserialize_with = "text_or_number")]
    api_base: Option<String>,
    /// A key of digits is no key in Hermes, so only a text counts. The second name is from other programs.
    api_key: Value,
    api: Value,
    #[serde(deserialize_with = "text_or_number")]
    key_env: Option<String>,
    #[serde(deserialize_with = "text_or_number")]
    api_key_env: Option<String>,
    #[serde(deserialize_with = "text_or_number")]
    api_mode: Option<String>,
    context_length: Value,
}

#[derive(Default, Deserialize)]
#[serde(from = "Value")]
enum ModelName {
    #[default]
    None,
    Plain(String),
    WithProvider(Box<ModelWithProvider>),
}

impl From<Value> for ModelName {
    fn from(name: Value) -> Self {
        if name.is_object() {
            return serde_json::from_value(name).map_or(Self::None, Self::WithProvider);
        }
        text_of(name).map_or(Self::None, Self::Plain)
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ModelWithProvider {
    #[serde(deserialize_with = "text_or_number")]
    model: Option<String>,
    #[serde(deserialize_with = "text_or_number")]
    default: Option<String>,
    #[serde(deserialize_with = "text_or_number")]
    provider: Option<String>,
}

/// The settings of the model, after each one has only one place.
#[derive(Default)]
struct ModelSettings {
    name: Option<String>,
    provider: Option<String>,
    base_url: Option<String>,
    api_key: Option<String>,
    key_env: Option<String>,
    /// The name of the first setting that has a key or its variable.
    key_setting: Option<&'static str>,
    api_mode: Option<String>,
    context_length: Option<i64>,
}

impl ModelSettings {
    /// Reads the older and the other ways to write the settings, with the order of Hermes.
    fn from_file(file: ModelFile) -> Self {
        let section = match file.model {
            None => ModelSection::default(),
            Some(Model::Name(name)) => ModelSection {
                default: ModelName::Plain(name),
                ..ModelSection::default()
            },
            Some(Model::Section(section)) => *section,
        };
        let mut provider = filled(section.provider);
        let mut chosen = None;
        for name in [section.default, section.model, section.name] {
            let name = match name {
                ModelName::None => None,
                ModelName::Plain(name) => filled(Some(name)),
                ModelName::WithProvider(nested) => {
                    let nested = *nested;
                    if provider
                        .as_deref()
                        .is_none_or(|provider| provider == "auto")
                    {
                        provider = filled(nested.provider).or(provider);
                    }
                    filled(nested.model).or_else(|| filled(nested.default))
                }
            };
            chosen = chosen.or(name);
        }
        let text = |value: Value| match value {
            Value::String(text) => filled(Some(text)),
            _ => None,
        };
        let keys = [
            ("api_key", text(section.api_key)),
            ("api", text(section.api)),
        ];
        let variables = [
            ("key_env", filled(section.key_env)),
            ("api_key_env", filled(section.api_key_env)),
        ];
        let mut set = keys.iter().chain(&variables);
        let key_setting = set.find(|(_, value)| value.is_some());
        let key_setting = key_setting.map(|(name, _)| *name);
        let first = |settings: [(_, Option<String>); 2]| {
            let mut settings = settings.into_iter();
            settings.find_map(|(_, value)| value)
        };
        Self {
            name: chosen,
            provider: provider.or_else(|| filled(file.provider)),
            base_url: filled(section.base_url)
                .or_else(|| filled(file.base_url))
                .or_else(|| filled(file.api_base))
                .or_else(|| filled(section.api_base)),
            api_key: first(keys),
            key_env: first(variables),
            key_setting,
            api_mode: section.api_mode.as_deref().and_then(servers::api_mode),
            context_length: [section.context_length, file.context_length]
                .iter()
                .find_map(whole_number),
        }
    }
}

/// The text without the space around it, if it has something.
fn filled(text: Option<String>) -> Option<String> {
    Some(text?.trim().to_owned()).filter(|text| !text.is_empty())
}

/// Reads a name. A name of digits, such as `provider: 2`, is a number in YAML.
fn text_or_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    Value::deserialize(deserializer).map(text_of)
}

fn text_of(value: Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// Reads a value that can be left out. One that is `null` was not left out.
pub(super) fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    value: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(value).map(Some)
}

/// Where a chat sends its messages. It does not change during the chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Route {
    pub(super) provider: String,
    pub(super) model: String,
    /// The address in the settings.
    pub(super) base_url: String,
    pub(super) url: Url,
    pub(super) key: ApiKey,
    /// The name of the server in `/new`: the one that the settings of a chat use for it.
    pub(super) shown_provider: String,
    /// The name of the server in `state.db`, if `provider` is only `custom`.
    pub(super) saved_provider: String,
    pub(super) extras: Extras,
    /// The size that a turn uses.
    pub(super) window: Window,
    /// The size in the texts about a chat before its turn. Hermes finds it another way: `model.context_length` counts
    /// only beside a `model.base_url` there.
    pub(super) shown_window: Window,
    /// How many times the gateway opens a broken connection again at once.
    pub(super) reconnections: u32,
    /// How many times the gateway sends one message before it gives up or starts a round.
    pub(super) attempts: NonZeroU32,
    /// How many times it starts again after a longer pause, when the server should be back soon.
    pub(super) recovery_rounds: u32,
    /// How long it waits for a network.
    pub(super) network_wait: Duration,
    /// Whether two equal answers without text end the tries.
    pub(super) guards_empty_answers: bool,
    pub(super) thinking: Thinking,
    /// The server wants the thoughts back beside each call.
    pub(super) echoes_thoughts: bool,
}

impl Route {
    /// The same after a choice with `/model`: the chat then uses the name of the choice. The fields of a server with a
    /// name are in `body` already.
    pub(super) fn named(mut self, provider: &str) -> Self {
        self.provider = provider.trim().to_lowercase();
        if self.provider != "custom" {
            self.extras.body_of_address.clear();
        }
        self
    }

    /// The same for another server. `None` if this is no address of one.
    pub(super) fn at(self, base_url: &str, key: String) -> Option<Self> {
        Some(Self {
            url: chat_completions(base_url)?,
            base_url: base_url.trim_end_matches('/').to_owned(),
            key: ApiKey(key),
            extras: Extras::default(),
            ..self
        })
    }
}

/// What a person adds to each request for a server. The values can be secrets, so `Debug` shows only the names.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Extras {
    pub(super) headers: HeaderMap,
    /// The fields of the server with the name that the chat uses. A choice with `/model` keeps them.
    pub(super) body: Map<String, Value>,
    /// The fields of the address for this model, as the settings are now. Those in `body` go before them.
    pub(super) body_of_address: Map<String, Value>,
}

impl Extras {
    fn of(server: &Server) -> Result<Self, RouteError> {
        Ok(Self {
            headers: Self::headers_of(server)?,
            body: server.body.clone(),
            ..Self::default()
        })
    }

    /// The fields that go into each request.
    pub(super) fn fields(&self) -> Map<String, Value> {
        let mut fields = self.body_of_address.clone();
        fields.extend(self.body.clone());
        fields
    }

    fn headers_of(server: &Server) -> Result<HeaderMap, RouteError> {
        let mut headers = HeaderMap::new();
        for (header, value) in &server.headers {
            let name = HeaderName::try_from(header.as_str()).ok();
            let value = HeaderValue::try_from(value.as_str()).ok();
            let (Some(name), Some(mut value)) = (name, value) else {
                return Err(RouteError::Header {
                    name: server.name.clone(),
                    header: header.clone(),
                });
            };
            value.set_sensitive(true);
            headers.insert(name, value);
        }
        Ok(headers)
    }
}

impl fmt::Debug for Extras {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<_> = self.headers.keys().collect();
        let body: Vec<_> = self.body.keys().collect();
        let body_of_address: Vec<_> = self.body_of_address.keys().collect();
        f.debug_struct("Extras")
            .field("headers", &headers)
            .field("body", &body)
            .field("body_of_address", &body_of_address)
            .finish()
    }
}

/// The model and the server that a person chose with `/model`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Choice {
    pub(super) model: String,
    /// The name that finds the server again.
    pub(super) provider: String,
    /// The name of the server for the person.
    pub(super) label: String,
    pub(super) base_url: String,
    pub(super) window: Window,
    /// The size is `model.context_length`, and not one of the settings of the server.
    pub(super) is_pinned: bool,
}

/// Where the address and the key of a choice are (`_resolve_switch_credentials`).
#[derive(Debug)]
pub(super) enum Way {
    /// The chat stays at its server. Hermes looks for it again by its name.
    Same,
    /// In this entry of `providers:`, also while it is off.
    Entry(Box<Server>),
    /// Only the name says it. Two servers can have the same one, and then the first one gets the chat.
    Name,
}

/// What a chat uses while the person chose nothing with `/model`.
pub(super) struct Shown {
    pub(super) model: Option<String>,
    pub(super) provider: String,
    pub(super) base_url: Option<String>,
    /// Only the settings of a place give it here.
    pub(super) key: Option<ApiKey>,
}

/// Where the requests of one server go.
#[derive(Clone)]
struct Place {
    base_url: String,
    url: Url,
    key: String,
    shown: String,
    extras: Extras,
}

/// A key for a model server. Its `Debug` text does not show the key.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct ApiKey(String);

impl ApiKey {
    pub(super) fn of(key: String) -> Self {
        Self(key)
    }

    pub(super) fn secret(&self) -> &str {
        &self.0
    }

    /// What a server without a key gets.
    pub(super) fn none() -> Self {
        Self(NO_KEY.to_owned())
    }

    /// Nobody knew the key at the time of the choice. Each turn looks for it again.
    pub(super) const fn unknown() -> Self {
        Self(String::new())
    }

    pub(super) const fn is_unknown(&self) -> bool {
        self.0.is_empty()
    }

    /// Removes the key from a text that another program wrote.
    pub(super) fn redact(&self, text: &str) -> String {
        if self.0 == NO_KEY {
            text.to_owned()
        } else {
            text.replace(&self.0, "[key]")
        }
    }
}

#[cfg(test)]
impl Route {
    /// For tests that send nothing.
    pub(super) fn example() -> Self {
        Self {
            provider: "custom".to_owned(),
            model: "small".to_owned(),
            base_url: "http://127.0.0.1:1/v1".to_owned(),
            url: Url::parse("http://127.0.0.1:1/v1").unwrap(),
            key: ApiKey(NO_KEY.to_owned()),
            shown_provider: "custom".to_owned(),
            saved_provider: "custom".to_owned(),
            extras: Extras::default(),
            window: Window::UNKNOWN,
            shown_window: Window::UNKNOWN,
            attempts: DEFAULT_ATTEMPTS,
            reconnections: DEFAULT_RECONNECTIONS,
            recovery_rounds: DEFAULT_ROUNDS,
            network_wait: DEFAULT_NETWORK_WAIT,
            guards_empty_answers: true,
            thinking: Thinking::Unsaid,
            echoes_thoughts: false,
        }
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(..)")
    }
}

impl Config {
    /// Reads the files strictly, then returns the cached expanded settings from `LiveSettings::all`
    /// so repeated chat reads do not re-emit `hermes_cli.config` warnings.
    pub(super) async fn read(home: &Path) -> Result<Self, ConfigError> {
        let path = home.join("config.yaml");
        let text = read_if_present(&path).await?.unwrap_or_default();
        let invalid = |reason| ConfigError::Invalid {
            path: path.clone(),
            reason,
        };
        let text = String::from_utf8(text).map_err(|error| invalid(error.to_string()))?;
        let _ = parse_yaml(&text).map_err(invalid)?;
        let env = read_env(home).await?;
        let home_owned = home.to_owned();
        let file =
            tokio::task::spawn_blocking(move || super::plugins::live_settings().all(&home_owned))
                .await
                .map_err(|error| invalid(error.to_string()))?;
        let database = DatabaseSettings::from_yaml(&file, |value| value);
        let config =
            Self::from_expanded(file, env, false).map_err(|error| invalid(error.to_string()))?;
        Ok(Self { database, ..config })
    }

    /// Reads the files before logging has started (so neither broken-managed-file warnings nor
    /// `hermes_cli.config` ref warnings are consumed before `agent.log` exists).
    pub(super) async fn read_before_log(home: &Path) -> Result<Self, ConfigError> {
        let path = home.join("config.yaml");
        let text = read_if_present(&path).await?.unwrap_or_default();
        let invalid = |reason| ConfigError::Invalid {
            path: path.clone(),
            reason,
        };
        let text = String::from_utf8(text).map_err(|error| invalid(error.to_string()))?;
        let file = parse_yaml(&text).map_err(invalid)?;
        let env = read_env(home).await?;
        let managed = load_managed_async().await;
        let file = apply_overlay(&file, managed.as_ref(), &env);
        let database = DatabaseSettings::from_yaml(&file, |value| value);
        let config =
            Self::from_expanded(file, env, false).map_err(|error| invalid(error.to_string()))?;
        Ok(Self { database, ..config })
    }

    /// Builds startup settings from a last-known-good `config.yaml` copy (or `Yaml::Null` when
    /// no copy exists) with the administrator overlay on top, before logging starts.
    pub(super) async fn from_fallback(home: &Path, fallback: Yaml) -> Result<Self, ConfigError> {
        let path = home.join("config.yaml");
        let env = read_env(home).await?;
        let managed = load_managed_async().await;
        let file = apply_overlay(&fallback, managed.as_ref(), &env);
        let database = DatabaseSettings::from_yaml(&file, |value| value).keep_wal_if_unset();
        let config =
            Self::from_expanded(file, env, true).map_err(|error| ConfigError::Invalid {
                path,
                reason: error.to_string(),
            })?;
        Ok(Self { database, ..config })
    }

    /// The settings of a gateway that starts with a mistake in `config.yaml`, as Hermes does.
    pub(super) fn without_files() -> Self {
        Self {
            file: Yaml::Null,
            model: ModelSettings::default(),
            database: DatabaseSettings::unreadable(),
            env: Environment::parse(""),
            servers: OnceLock::new(),
            broken_file: true,
        }
    }

    #[cfg(test)]
    fn new(file: &Yaml, env: Environment) -> serde_json::Result<Self> {
        let file = apply_overlay(file, None, &env);
        Self::from_expanded(file, env, false)
    }

    pub(super) fn from_expanded(
        file: Yaml,
        env: Environment,
        broken_file: bool,
    ) -> serde_json::Result<Self> {
        let model: Option<ModelFile> = serde_json::from_value(file.to_json())?;
        Ok(Self {
            model: ModelSettings::from_file(model.unwrap_or_default()),
            file,
            database: DatabaseSettings::unreadable(),
            env,
            servers: OnceLock::new(),
            broken_file,
        })
    }

    /// A setting of a section, if it was not left out. One that is `null` was not left out.
    fn setting(&self, section: &str, name: &str) -> Option<&Yaml> {
        self.file.get(section)?.get(name)
    }

    pub(super) fn configure_watchdog(&self, home: &Path, env: &Environment) {
        use crate::startup_watchdog::{ENABLE_ENV, TIMEOUT_ENV, configure};
        let (enabled, timeout) = self.watchdog_settings();
        let explicit = |name| {
            std::env::var_os(name)
                .map(|value| value.to_string_lossy().into_owned())
                .or_else(|| env.value(name))
        };
        configure(
            home.to_owned(),
            super::RESTART_ME,
            explicit(ENABLE_ENV).as_deref(),
            explicit(TIMEOUT_ENV).as_deref(),
            enabled,
            timeout.as_deref(),
        );
    }

    fn watchdog_settings(&self) -> (bool, Option<String>) {
        const ENABLE: &str = "startup_watchdog";
        const TIMEOUT: &str = "startup_watchdog_timeout_seconds";
        let section = self.file.get("gateway");
        let setting = |key| section.and_then(|section| section.get(key));
        let enabled = match setting(ENABLE) {
            Some(Yaml::Null | Yaml::Bool(false)) => false,
            Some(Yaml::Text(text)) => !text.is_empty(),
            Some(Yaml::List(items)) => !items.is_empty(),
            Some(Yaml::Map(items)) => !items.is_empty(),
            Some(number @ (Yaml::Float(_) | Yaml::Integer(_))) => number.to_float() != Some(0.0),
            _ => true,
        };
        let time = match setting(TIMEOUT) {
            None => Some(crate::startup_watchdog::DEFAULT_TIMEOUT.to_string()),
            Some(Yaml::Null) => None,
            Some(Yaml::Text(text)) => Some(text.clone()),
            Some(other) => Some(other.to_string()),
        };
        (enabled, time)
    }

    /// When the loop of the hooks counts as dead. `None`: the person turned the watchdog off. A number outside its limits
    /// counts as no number.
    ///
    /// Hermes: `GatewayConfig.from_dict` in `gateway/config.py`. When `config.yaml` had a mistake at startup,
    /// Hermes uses the defaults without `config.yaml` or the administrator's file (`with_yaml_fallback`).
    pub(super) fn loop_limits(&self) -> Option<LoopLimits> {
        if self.broken_file {
            return Some(DEFAULT_LOOP_LIMITS);
        }
        let file = &self.file;
        let setting = |name| {
            file.get(name)
                .or_else(|| file.get("gateway")?.get(name))
                .cloned()
        };
        let time = |name, default, most: Duration| {
            let seconds = setting(name).and_then(|value| value.to_float());
            seconds
                .filter(|seconds| (1.0..=most.as_secs_f64()).contains(seconds))
                .map_or(default, Duration::from_secs_f64)
        };
        let strikes = setting("loop_watchdog_max_strikes").and_then(|value| value.to_integer());
        is_on(setting("loop_watchdog").as_ref(), true).then(|| LoopLimits {
            interval: time(
                "loop_watchdog_probe_interval_s",
                DEFAULT_LOOP_LIMITS.interval,
                Duration::from_hours(1),
            ),
            timeout: time(
                "loop_watchdog_probe_timeout_s",
                DEFAULT_LOOP_LIMITS.timeout,
                Duration::from_mins(10),
            ),
            max_strikes: strikes
                .and_then(|strikes| u32::try_from(strikes).ok())
                .filter(|strikes| (1..=1000).contains(strikes))
                .unwrap_or(DEFAULT_LOOP_LIMITS.max_strikes),
        })
    }

    /// `max_concurrent_sessions`: how many chats may have a turn at once. `None`: no limit.
    ///
    /// Hermes: `GatewayConfig.from_dict` in `gateway/config.py` and `coerce_max_concurrent_sessions` in
    /// `hermes_cli/active_sessions.py`. It reads the setting once, at the start.
    pub(super) fn most_sessions(&self) -> Option<usize> {
        const NAME: &str = "max_concurrent_sessions";
        if self.broken_file {
            return None;
        }
        // An empty value at the top is a value: no limit.
        let of_gateway = || self.file.get("gateway")?.get(NAME);
        let value = self.file.get(NAME).or_else(of_gateway)?;
        let number = match value {
            Yaml::Null => return None,
            Yaml::Integer(_) | Yaml::Text(_) => value.to_integer(),
            Yaml::Float(number) if number.fract() == 0.0 => value.to_integer(),
            _ => None,
        };
        let Some(number) = number else {
            let shown = match value {
                Yaml::Text(text) => str_repr(text.as_str()),
                value => value.to_text(),
            };
            tracing::warn!(
                target: "gateway.config",
                "Ignoring invalid {NAME}={shown} (expected a positive integer; 0/null disables)"
            );
            return None;
        };
        usize::try_from(number).ok().filter(|most| *most > 0)
    }

    fn number(&self, section: &str, name: &str) -> Option<f64> {
        self.setting(section, name)?.to_float()
    }

    /// How to open the `state.db` of this home. A connection that opens later takes the settings of that time.
    pub(super) fn database(&self, home: &Path) -> DatabaseSettings {
        let file = home.join(".env");
        self.database
            .clone()
            .following(home.join("config.yaml"), move || {
                let text = match fs::read(&file) {
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
                    text => text.ok()?,
                };
                let env = Environment::from_bytes(&text);
                Some(move |name: &str| env.value(name))
            })
    }

    /// The settings for `agent.log`. A value that means nothing counts as no value, and so does a zero.
    pub(super) fn log(&self) -> LogSettings {
        let setting = |name| self.setting("logging", name);
        let default = LogSettings::default();
        let level = match setting("level") {
            Some(Yaml::Text(level)) => level.to_uppercase(),
            _ => String::new(),
        };
        let level = match level.as_str() {
            "DEBUG" | "NOTSET" => LevelFilter::DEBUG,
            "WARNING" | "WARN" => LevelFilter::WARN,
            "ERROR" => LevelFilter::ERROR,
            "CRITICAL" | "FATAL" => LevelFilter::OFF,
            _ => default.level,
        };
        let size = setting("max_size_mb").filter(|size| !matches!(size, Yaml::Text(_)));
        let size = size.and_then(Yaml::to_float);
        let size = size.and_then(|size| Yaml::Float(size * 1024.0 * 1024.0).to_integer());
        // A file with a negative size or number of old files is never full.
        let limit = |number: Option<i64>, default| match number {
            None | Some(0) => Some(default),
            Some(number) => u64::try_from(number).ok(),
        };
        let limit = limit(size, Limit::default().size)
            .zip(limit(
                setting("backup_count").and_then(Yaml::to_integer),
                Limit::default().old_files,
            ))
            .map(|(size, old_files)| Limit { size, old_files });
        LogSettings { level, limit }
    }

    /// How long a gateway that a client started stays without work. `None` means that it stays.
    pub(super) fn idle_exit(&self) -> Option<Duration> {
        match self.number("gateway", "unmanaged_idle_exit_seconds") {
            None => Some(DEFAULT_IDLE_EXIT),
            Some(seconds) if seconds > 0.0 => Duration::try_from_secs_f64(seconds).ok(),
            Some(_) => None,
        }
    }

    /// Whether this profile runs its own gateway beside the one of the user.
    /// When `config.yaml` has a mistake, Hermes treats the profile as not standalone (`profile_is_standalone`).
    pub(super) fn is_standalone(&self) -> bool {
        !self.broken_file && is_standalone(&self.file)
    }

    /// How long a stop waits for the turns that run.
    pub(super) fn drain_time(&self) -> Duration {
        self.copied_time("restart_drain_timeout", "HERMES_RESTART_DRAIN_TIMEOUT")
            .unwrap_or_default()
    }

    /// How long a stop waits for the requests of programs.
    pub(super) fn drain_time_of_programs(&self) -> Duration {
        self.copied_time("cron_drain_timeout", "HERMES_CRON_DRAIN_TIMEOUT")
            .unwrap_or(DEFAULT_TIME_OF_PROGRAMS)
    }

    /// How long a restart waits for the turns before the log names them. Here the environment comes first.
    pub(super) fn restart_warning_time(&self) -> Duration {
        let variable = self.env.get("HERMES_RESTART_AFTER_TURN_TIMEOUT");
        let variable = variable.filter(|text| !text.trim().is_empty());
        let number = match variable {
            Some(text) => Yaml::Text(text).to_float(),
            None => self.number("agent", "restart_after_turn_timeout"),
        };
        number.map_or(DEFAULT_RESTART_WARNING, seconds)
    }

    /// A restart does not wait for a turn that heard nothing for this time. `None` means that it does.
    pub(super) fn longest_silence(&self) -> Option<Duration> {
        self.copied_time("gateway_timeout", "HERMES_AGENT_TIMEOUT")
            .map_or(Some(DEFAULT_SILENCE), |time| {
                Some(time).filter(|time| !time.is_zero())
            })
    }

    /// A number of seconds in `config.yaml`, or in the environment if it is not there. Hermes copies the setting
    /// into the environment as a text, also when it is empty, and there `True` and `None` are no numbers.
    fn copied_time(&self, name: &str, variable: &str) -> Option<Duration> {
        let text = match self.setting("agent", name) {
            None => self.env.get(variable)?,
            Some(setting) => setting.to_text(),
        };
        let number = Yaml::Text(text).to_float();
        number.map(seconds)
    }

    /// How long `model` thinks, or the usual model. `None`: the settings do not say it.
    pub(super) fn thinking(&self, model: Option<&str>) -> Option<Thinking> {
        let model = model.or(self.model.name.as_deref()).unwrap_or_default();
        Thinking::set_in(self.file.get("agent"), model)
    }

    /// Finds the model server for a new chat. `model` is the choice of the client, if it made one.
    pub(super) fn route(&self, model: Option<&str>) -> Result<Route, RouteError> {
        self.route_to(model, None, None)
    }

    /// The same for a chat with a `provider` of its own. `base_url` is the address that a choice with `/model` had for
    /// the provider `custom`.
    pub(super) fn route_to(
        &self,
        model: Option<&str>,
        provider: Option<&str>,
        base_url: Option<&str>,
    ) -> Result<Route, RouteError> {
        let model = model
            .map(str::to_owned)
            .or_else(|| filled(self.model.name.clone()))
            .ok_or(RouteError::NoModel)?;
        let usual = self.usual_provider();
        let named = provider
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty());
        let find = |name: &str| servers::find(&self.file, || self.servers(), name);
        let is_named = named.is_some();
        let wanted = named.unwrap_or_else(|| usual.clone());
        if wanted != usual {
            // Hermes looks for the usual server of each chat first, and its log says then what is wrong in the settings.
            find(&usual);
        }
        if servers::is_off(&self.file, &wanted) {
            return Err(RouteError::Off(wanted));
        }
        let mut place = match find(&wanted) {
            Some(server) => {
                let place = self.place_of(&server, &wanted)?;
                let chosen = base_url.filter(|address| wanted != "custom" && !address.is_empty());
                chosen.map_or(Ok(place.clone()), |address| self.moved(&place, address))?
            }
            None => self.unnamed_place(&wanted, base_url)?,
        };
        if !is_named {
            "custom".clone_into(&mut place.shown);
        }
        Ok(self.route_at("custom", &model, place))
    }

    /// The server that a person chose, while the gateway still knows the key of that choice. It counts whole, also when
    /// the settings have no such server any more. Only the headers are those of now.
    pub(super) fn route_kept(
        &self,
        model: &str,
        provider: &str,
        base_url: &str,
        key: ApiKey,
        body: Map<String, Value>,
    ) -> Result<Route, RouteError> {
        let wanted = provider.trim().to_lowercase();
        let url = chat_completions(base_url).ok_or(RouteError::BaseUrl(base_url.to_owned()))?;
        let base_url = base_url.trim_end_matches('/').to_owned();
        let headers = self.headers_for(&wanted, &base_url, key.secret())?;
        let place = Place {
            shown: wanted.clone(),
            key: key.0,
            extras: Extras {
                headers,
                body,
                ..Extras::default()
            },
            base_url,
            url,
        };
        Ok(self.route_at(&wanted, model, place))
    }

    /// `model` on this server, with the settings that all servers have.
    fn route_at(&self, provider: &str, model: &str, place: Place) -> Route {
        let model = without_own_prefix(provider, model);
        let body_of_address = self.fields_at(provider, &model, &place.base_url);
        let saved_provider = self.saved_provider(&place.base_url);
        Route {
            provider: provider.to_owned(),
            thinking: Thinking::from_settings(self.file.get("agent"), &model),
            window: self.window_with(self.pin_of_turn(), &model, &place.base_url),
            shown_window: self.window_with(self.pin(), &model, &place.base_url),
            model,
            base_url: place.base_url,
            url: place.url,
            key: ApiKey(place.key),
            shown_provider: place.shown,
            saved_provider,
            extras: Extras {
                body_of_address,
                ..place.extras
            },
            reconnections: self
                .env
                .get("HERMES_STREAM_RETRIES")
                .and_then(|count| count.trim().parse().ok())
                .unwrap_or(DEFAULT_RECONNECTIONS),
            attempts: self
                .count("api_max_retries")
                .map_or(DEFAULT_ATTEMPTS, |count| {
                    NonZeroU32::new(count).unwrap_or(NonZeroU32::MIN)
                }),
            recovery_rounds: self.count("auto_recovery_cycles").unwrap_or(DEFAULT_ROUNDS),
            network_wait: self.number("agent", "offline_wait_minutes").map_or(
                DEFAULT_NETWORK_WAIT,
                |minutes| {
                    Duration::try_from_secs_f64(minutes.max(0.0) * 60.0).unwrap_or(Duration::MAX)
                },
            ),
            guards_empty_answers: self.guards_empty_answers(),
            echoes_thoughts: self
                .setting("model", "reasoning_echo")
                .is_some_and(|echoes| is_truthy_value(&echoes.to_json())),
        }
    }

    /// The server of a choice with `/model` whose address in the settings is another one by now. The chat stays at the
    /// address that it had. Another host gets no key, and the headers belong to an address
    /// (`resolve_override_runtime_kwargs`).
    fn moved(&self, place: &Place, address: &str) -> Result<Place, RouteError> {
        let base_url = address.trim_end_matches('/').to_owned();
        if base_url == place.base_url {
            return Ok(place.clone());
        }
        let url = chat_completions(&base_url).ok_or(RouteError::BaseUrl(address.to_owned()))?;
        let headers = self.with_headers(&base_url);
        let headers = headers.map(Extras::headers_of).transpose()?;
        Ok(Place {
            key: if url.origin() == place.url.origin() {
                place.key.clone()
            } else {
                NO_KEY.to_owned()
            },
            extras: Extras {
                headers: headers.unwrap_or_default(),
                ..place.extras.clone()
            },
            shown: place.shown.clone(),
            base_url,
            url,
        })
    }

    /// The provider for each chat without one of its own. The variable counts only if the settings name none.
    fn usual_provider(&self) -> String {
        self.written_provider()
            .or_else(|| Some(self.env.get(PROVIDER_VARIABLE)?.to_lowercase()))
            .unwrap_or_else(|| "auto".to_owned())
    }

    /// `model.provider`.
    fn written_provider(&self) -> Option<String> {
        filled(self.model.provider.clone()).map(|name| name.to_lowercase())
    }

    /// The name that `state.db` has for a server at this address: the usual one of the settings if it is there, or else
    /// the first one that is (`session_provider_identity`).
    fn saved_provider(&self, base_url: &str) -> String {
        let usual = self.usual_provider();
        let is_usual_here = !["", "custom", "auto"].contains(&&*usual)
            && servers::find(&self.file, || self.servers(), &usual)
                .is_some_and(|server| servers::is_same_address(&server.base_url, base_url));
        if is_usual_here {
            return usual;
        }
        let here = self.servers_at(base_url).next();
        here.map_or_else(|| "custom".to_owned(), Server::slug)
    }

    /// `_custom_provider_extra_body_for_agent` with the servers of the settings.
    pub(super) fn fields_at(
        &self,
        provider: &str,
        model: &str,
        base_url: &str,
    ) -> Map<String, Value> {
        let is_here = |server: &&Server| unnamed::is_same_text(&server.base_url, base_url);
        let here = self.servers().iter().filter(is_here);
        servers::fields(here, provider, model).unwrap_or_default()
    }

    /// All servers with a name. The log gets the mistakes in them once for each reading of the file.
    fn servers(&self) -> &[Server] {
        self.servers.get_or_init(|| servers::all(&self.file))
    }

    /// `model.context_length`.
    fn pin(&self) -> Pin<'_> {
        Pin {
            tokens: self.model.context_length,
            model: self.model.name.as_deref(),
            base_url: self
                .model
                .base_url
                .as_deref()
                .filter(|address| !address.is_empty()),
        }
    }

    /// The same for a turn: without a `model.base_url`, the size belongs to the server that `model.provider` names.
    fn pin_of_turn(&self) -> Pin<'_> {
        let mut pin = self.pin();
        if pin.base_url.is_none() {
            let usual = servers::hyphened(&self.usual_provider());
            let server = self.servers().iter().find(|server| server.is_named(&usual));
            pin.base_url = server.map(|server| &*server.base_url);
        }
        pin
    }

    /// The model, or the usual one, and its size on the server of the settings. `None`: there is no model.
    pub(super) fn shown_window(&self, model: Option<&str>) -> Option<(String, Window)> {
        let model = model.filter(|model| !model.is_empty()).map(str::to_owned);
        let model = model.or_else(|| filled(self.model.name.clone()))?;
        let window = match self.route(Some(&model)) {
            Ok(route) => route.shown_window,
            Err(_) => self.window_at(&model, self.model.base_url.as_deref().unwrap_or_default()),
        };
        Some((model, window))
    }

    /// The size of a model on the server at `base_url`, for the texts about a chat before its turn.
    pub(super) fn window_at(&self, model: &str, base_url: &str) -> Window {
        self.window_with(self.pin(), model, base_url)
    }

    /// The model and the provider of the settings as they stand there. No server has to be there.
    pub(super) fn usual_model(&self) -> (Option<String>, Option<String>) {
        (
            filled(self.model.name.clone()),
            filled(self.model.provider.clone()),
        )
    }

    fn window_with(&self, pin: Pin<'_>, model: &str, base_url: &str) -> Window {
        let overrides = self.file.get("model_overrides");
        window(model, base_url, pin, self.servers(), overrides)
    }

    /// `_resolve_named_custom_runtime` of Hermes.
    fn place_of(&self, server: &Server, wanted: &str) -> Result<Place, RouteError> {
        if server.secret.is_from_a_command {
            return Err(RouteError::KeyCommand(server.name.clone()));
        }
        if let Some(mode) = &server.api_mode
            && mode != "chat_completions"
        {
            return Err(RouteError::ApiMode(mode.clone()));
        }
        let base_url = server.base_url.trim_end_matches('/').to_owned();
        let url = chat_completions(&base_url).ok_or_else(|| RouteError::Address {
            name: server.name.clone(),
            address: base_url.clone(),
        })?;
        Ok(Place {
            key: self.key_of(server, &url, &base_url),
            shown: match wanted {
                "custom" => server.slug(),
                name => name.to_owned(),
            },
            extras: Extras::of(server)?,
            base_url,
            url,
        })
    }

    /// Hermes keeps the key of a server in its store of keys, which takes also a word that cannot be a key. Only a
    /// server on this computer gets none then.
    fn key_of(&self, server: &Server, url: &Url, base_url: &str) -> String {
        let secret = &server.secret;
        let stored = secret.stored().map(str::to_owned);
        if let Some(key) = stored.filter(|key| is_key(key) || !is_loopback(url)) {
            return key;
        }
        let of_host = || {
            let key = key_for(&self.env, url, base_url, false);
            key.filter(|_| !secret.is_declared())
        };
        self.credential_of(server)
            .or_else(of_host)
            .unwrap_or_else(|| NO_KEY.to_owned())
    }

    /// `_config_base_url_trustworthy_for_bare_custom`: `model.base_url` can still be the address of another provider.
    fn is_for_custom(&self, base_url: &str) -> bool {
        let is_here = || Url::parse(base_url).is_ok_and(|url| is_loopback(&url));
        self.means_custom() || is_here()
    }

    /// Whether `model.provider` means a server without a name.
    fn means_custom(&self) -> bool {
        let written = self.written_provider();
        written.is_some_and(|name| name == "custom" || is_word_for_custom(&name))
    }

    /// The model of a place with settings of its own, and its server, as `/model` names them (`channel_override_route`).
    /// A provider without a model counts only if the settings of the server have a usual model.
    pub(super) fn shown_place(&self, model: Option<String>, provider: Option<&str>) -> Shown {
        let usual = self.usual_provider();
        let provider = provider
            .map(|name| name.trim().to_lowercase())
            .filter(|name| !name.is_empty());
        let of_server =
            || servers::find(&self.file, || self.servers(), provider.as_deref()?)?.usual_model;
        let model = model.or_else(of_server);
        let of_place = model.as_deref().zip(provider.as_deref());
        let route = of_place
            .and_then(|(model, provider)| self.route_to(Some(model), Some(provider), None).ok());
        let named = provider.filter(|name| model.is_some() && *name != usual);
        let named = named.map(|name| match &route {
            Some(route) => route.shown_provider.clone(),
            None => name,
        });
        let (base_url, key) = match route {
            Some(route) => (Some(route.base_url), Some(route.key)),
            None => (filled(self.model.base_url.clone()), None),
        };
        Shown {
            model: model.or_else(|| filled(self.model.name.clone())),
            provider: named.unwrap_or_else(|| self.usual_name()),
            base_url,
            key,
        }
    }

    /// The provider of the settings as the person wrote it.
    fn usual_name(&self) -> String {
        filled(self.model.provider.clone())
            .or_else(|| self.env.get(PROVIDER_VARIABLE))
            .unwrap_or_else(|| "custom".to_owned())
    }

    /// The model and the server for the words of `/model`: `switch_model` of Hermes. The chat now uses the provider `now`.
    /// `base_url` is its address if a person chose it. Without a model, the error has the address to ask for one.
    /// `is_free`: the text before a `/` in the name of the model can be another server.
    pub(super) fn choose(
        &self,
        model: &str,
        provider: Option<&str>,
        now: Option<&str>,
        base_url: Option<&str>,
        is_free: bool,
    ) -> Result<(Choice, Way), RouteError> {
        let now = now.map_or_else(|| self.usual_name(), |name| name.trim().to_owned());
        let (model, name, source) = match provider {
            Some(provider) => {
                let name = provider.trim().to_lowercase();
                (model.to_owned(), name, Source::Words)
            }
            None => self.with_model(&self.with_slash(model, &now), now, is_free)?,
        };
        let wanted = name.to_lowercase();
        let provider_text = || provider.unwrap_or(&name).to_owned();
        let choice = |provider: String, label: String, shown: &str, address: &str| {
            let model = self.without_server(&model, &provider);
            if model.is_empty() {
                return Err(RouteError::NoModelOfServer {
                    server: shown.to_owned(),
                    address: address.to_owned(),
                    name: provider_text(),
                });
            }
            let way = match source {
                Source::Chat => Way::Same,
                Source::Words | Source::Settings | Source::Model => Way::Name,
            };
            Ok((self.choice_at(model, provider, label, address), way))
        };
        if provider.is_none() && servers::has_no_address(&self.file, &name) {
            return Err(RouteError::NotConnected {
                label: wanted.clone(),
                name,
                reason: RouteError::Unknown(wanted).to_string(),
            });
        }
        if let Some(server) = servers::of_key(&self.file, &name) {
            let key = server.key.clone().unwrap_or_default();
            let label = servers::label(&key);
            let is_of_vendor = servers::is_name_of_vendor(&key);
            let provider = if is_of_vendor { server.slug() } else { key };
            let (choice, way) = choice(provider, label, &server.name, &server.base_url)?;
            let is_whole = match source {
                Source::Words => true,
                Source::Settings => !is_of_vendor,
                Source::Chat | Source::Model => false,
            };
            let entry = || Way::Entry(Box::new(server));
            return Ok((choice, if is_whole { entry() } else { way }));
        }
        if wanted != "custom" && servers::is_name_of_vendor(&wanted) {
            return Err(RouteError::Provider(wanted));
        }
        let all = self.servers();
        let named = |name: &str| all.iter().find(|server| server.is_named(name));
        // Only a person who writes `custom` means the first server with a name. A chat that is there already stays.
        let first = || {
            all.first()
                .filter(|_| wanted == "custom" && provider.is_some())
        };
        if let Some(server) = named(&wanted).or_else(first) {
            let label = server.name.clone();
            return choice(server.slug(), label, &server.name, &server.base_url);
        }
        // A server of the older list can have spaces in its name, and Hermes keeps the name so.
        if let Some(server) = named(&servers::hyphened(&wanted)) {
            return choice(name.clone(), wanted, &server.name, &server.base_url);
        }
        let is_auto = provider.is_none() && wanted == "auto";
        let is_word = provider.is_none() && is_word_for_custom(&wanted);
        let is_unnamed = wanted == "custom" || is_auto || is_word;
        let usual = || filled(self.model.base_url.clone());
        let base_url = filled(base_url.map(str::to_owned)).or_else(usual);
        if let Some(base_url) = base_url.filter(|_| is_unnamed) {
            let (name, label) = if is_auto {
                ("auto", "auto")
            } else {
                ("custom", "Custom endpoint")
            };
            choice(name.to_owned(), label.to_owned(), label, &base_url)
        } else {
            Err(RouteError::UnknownChoice(provider_text()))
        }
    }

    pub(super) fn choice_at(
        &self,
        model: String,
        provider: String,
        label: String,
        base_url: &str,
    ) -> Choice {
        let pin = self.pin();
        Choice {
            window: self.window_with(pin, &model, base_url),
            is_pinned: pin.of(&model, base_url).is_some_and(|tokens| tokens > 0),
            base_url: base_url.trim_end_matches('/').to_owned(),
            model,
            provider,
            label,
        }
    }

    /// `vendor:model` is `vendor/model` in Hermes, but only if somebody has the name of the vendor: the models of some
    /// servers have a colon of their own (`_convert_vendor_colon_slug`).
    fn with_slash(&self, model: &str, now: &str) -> String {
        let now = now.to_lowercase();
        let is_kept = model.contains('/') || now.starts_with("custom") || now == "ollama";
        let parts = model.split_once(':').filter(|_| !is_kept);
        let converted = parts.and_then(|(vendor, name)| {
            let (vendor, name) = (vendor.trim().to_lowercase(), name.trim());
            let is_vendor = servers::is_vendor(&vendor) && !is_word_for_custom(&vendor);
            let is_known = is_vendor
                || servers::of_key(&self.file, &vendor).is_some()
                || servers::find(&self.file, || self.servers(), &vendor).is_some();
            (is_known && !vendor.is_empty() && !name.is_empty()).then(|| format!("{vendor}/{name}"))
        });
        converted.unwrap_or_else(|| model.to_owned())
    }

    /// The model without the name of its own server in front.
    fn without_server(&self, model: &str, provider: &str) -> String {
        let of_unnamed = || {
            let (server, name) = model.split_once(['/', ':'])?;
            let is_same = server.trim().eq_ignore_ascii_case("custom") && !name.trim().is_empty();
            is_same.then(|| name.trim().to_owned())
        };
        let provider = provider.to_lowercase();
        let found = if provider == "custom" {
            of_unnamed()
        } else if provider.starts_with("custom:") {
            servers::listed(self.servers(), &provider, model)
        } else {
            None
        };
        found.unwrap_or_else(|| model.to_owned())
    }

    /// The server of a new choice, with its key.
    pub(super) fn route_of(&self, choice: &Choice, way: &Way) -> Result<Route, RouteError> {
        let (model, provider) = (Some(&*choice.model), Some(&*choice.provider));
        let Way::Entry(entry) = way else {
            return self.route_to(model, provider, None);
        };
        let wanted = choice.provider.to_lowercase();
        if servers::is_off(&self.file, &choice.provider) {
            return Err(RouteError::Off(wanted));
        }
        // Another server can have the same name. Hermes takes from it all that is not in the entry, also the key.
        let found = servers::find(&self.file, || self.servers(), &wanted);
        let mut server = found.unwrap_or_else(|| (**entry).clone());
        if self.credential_of(entry).is_some() {
            server.secret = entry.secret.clone();
        }
        server.base_url.clone_from(&entry.base_url);
        server.headers.clone_from(&entry.headers);
        let place = self.place_of(&server, &wanted)?;
        Ok(self.route_at("custom", &choice.model, place))
    }

    /// Finds the provider for a model without the name of one: the one whose settings name the model, or else the one
    /// whose key is before the model (`_resolve_provider_prefix`), or else `now`.
    fn with_model(
        &self,
        model: &str,
        now: String,
        is_free: bool,
    ) -> Result<(String, String, Source), RouteError> {
        let found = servers::with_model(&self.file, self.servers(), model);
        let is_now = |name: &str| {
            let server = servers::of_key(&self.file, name);
            name == now || server.is_some_and(|server| server.is_named(&now.to_lowercase()))
        };
        if let Some((_, model)) = found.iter().find(|(name, _)| is_now(name)) {
            return Ok((model.clone(), now, Source::Chat));
        }
        match &found[..] {
            [] => Ok(match self.before_model(model).filter(|_| is_free) {
                Some((name, model)) if name == now => (model, name, Source::Chat),
                Some((name, model)) => (model, name, Source::Model),
                None => (model.to_owned(), now, Source::Chat),
            }),
            [(name, model)] => Ok((model.clone(), name.clone(), Source::Settings)),
            several => Err(RouteError::Several {
                model: model.to_owned(),
                names: several
                    .iter()
                    .map(|(name, _)| name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            }),
        }
    }

    /// The key of `providers:` in front of a model, and the model.
    fn before_model(&self, model: &str) -> Option<(String, String)> {
        let (name, model) = model.split_once('/')?;
        let (name, model) = (name.trim().to_lowercase(), model.trim());
        let has = |name: &str| {
            let mut entries = servers::entries(&self.file).iter();
            entries.any(|(key, _)| key.to_text().trim().to_lowercase() == name)
        };
        let of_custom = || Some("custom").filter(|name| has(name));
        let name = if has(&name) {
            name
        } else {
            of_custom()
                .filter(|_| is_word_for_custom(&name))?
                .to_owned()
        };
        (!name.is_empty() && !model.is_empty()).then(|| (name, model.to_owned()))
    }

    /// Only a clear no turns the guard off.
    fn guards_empty_answers(&self) -> bool {
        let guard = self.setting("agent", "empty_response_guard");
        match guard.and_then(|guard| guard.get("enabled")) {
            Some(Yaml::Bool(is_on)) => *is_on,
            Some(Yaml::Text(text)) => {
                !["0", "false", "no", "off"].contains(&text.trim().to_lowercase().as_str())
            }
            _ => true,
        }
    }

    fn count(&self, name: &str) -> Option<u32> {
        let count = self.setting("agent", name)?.to_integer()?.max(0);
        Some(u32::try_from(count).unwrap_or(u32::MAX))
    }
}

/// What named the server of a choice.
#[derive(Clone, Copy)]
enum Source {
    /// The words after the command.
    Words,
    /// The models in the settings of a server.
    Settings,
    /// The text before the model.
    Model,
    /// Nothing did, so the chat stays.
    Chat,
}

/// See [`Config::is_standalone`].
pub(super) fn is_standalone(file: &Yaml) -> bool {
    is_on(
        file.get("gateway")
            .and_then(|section| section.get("standalone")),
        false,
    )
}

/// `_gateway_bool` of Hermes: a word that is no yes and no no counts as no value.
fn is_on(value: Option<&Yaml>, default: bool) -> bool {
    match value {
        None | Some(Yaml::Null) => default,
        Some(Yaml::Text(text)) => is_yes(text) || default && !is_no(text),
        Some(Yaml::List(list)) => !list.is_empty(),
        Some(Yaml::Map(map)) => !map.is_empty(),
        Some(value) => value.to_float() != Some(0.0),
    }
}

/// Whether Hermes takes the text for a yes.
pub(super) fn is_yes(text: &str) -> bool {
    ["1", "true", "yes", "on"].contains(&text.trim().to_lowercase().as_str())
}

/// Whether a setting says yes. A text must be one of the known words.
///
/// Hermes: `is_truthy_value` in `utils/env.py`.
pub(super) fn says_yes(value: &Value) -> bool {
    match value {
        Value::String(text) => is_yes(text),
        value => is_truthy_value(value),
    }
}

/// Whether Hermes takes the text for a no. Other texts are none of both.
pub(super) fn is_no(text: &str) -> bool {
    ["0", "false", "no", "off"].contains(&text.trim().to_lowercase().as_str())
}

/// A time below zero is zero.
fn seconds(number: f64) -> Duration {
    Duration::try_from_secs_f64(number.max(0.0)).unwrap_or(Duration::MAX)
}

async fn read_if_present(path: &Path) -> Result<Option<Vec<u8>>, ConfigError> {
    match tokio::fs::read(path).await {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(ConfigError::Read {
            path: path.to_owned(),
            source,
        }),
    }
}

fn parse_yaml(text: &str) -> Result<Yaml, String> {
    match safe_load(text) {
        Ok(file @ (Yaml::Map(_) | Yaml::Null)) => Ok(file),
        Ok(_) => Err("the top level is not a mapping".to_owned()),
        Err(error) => Err(error.to_string()),
    }
}

fn chat_completions(base_url: &str) -> Option<Url> {
    let mut url = Url::parse(base_url)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend(["chat", "completions"]);
    Some(url)
}

pub(super) async fn read_env(home: &Path) -> Result<Environment, ConfigError> {
    let text = read_if_present(&home.join(".env"))
        .await?
        .unwrap_or_default();
    tokio::task::spawn_blocking(move || Environment::from_bytes(&text))
        .await
        .map_err(|error| ConfigError::Invalid {
            path: home.join(".env"),
            reason: error.to_string(),
        })
}

async fn load_managed_async() -> Option<Yaml> {
    tokio::task::spawn_blocking(ferrmes_settings::read_managed_config)
        .await
        .ok()
        .flatten()
}

fn apply_overlay(file: &Yaml, managed: Option<&Yaml>, env: &Environment) -> Yaml {
    let expand = |text: String| {
        if text.contains("${") {
            env.expand(&text)
        } else {
            text
        }
    };
    ferrmes_settings::apply_managed_overlay(Some(file), managed, &expand, &expand)
}

/// `_loopback_hostname` of Hermes.
fn is_loopback(url: &Url) -> bool {
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    ["localhost", "127.0.0.1", "[::1]", "0.0.0.0"].contains(&host)
}

/// Names of programs for a server on this computer. For Hermes they mean `custom`.
fn is_word_for_custom(name: &str) -> bool {
    ["local", "ollama", "vllm"].contains(&name)
}

/// `normalize_model_for_provider` of Hermes: with a server of one's own, `custom/` or `custom:` is no part of the name.
fn without_own_prefix(provider: &str, model: &str) -> String {
    let name = strip(model);
    let is_own = provider == "custom" || is_word_for_custom(provider);
    match name.split_once(['/', ':']) {
        Some((prefix, rest))
            if is_own && strip(prefix).to_lowercase() == "custom" && !strip(rest).is_empty() =>
        {
            strip(rest).to_owned()
        }
        _ => name.to_owned(),
    }
}

/// `has_usable_secret` of Hermes: a word that stands in the examples of the documentation is no key.
pub(super) fn is_key(key: &str) -> bool {
    let key = key.trim().to_lowercase();
    let only_x = |text: &str| !text.is_empty() && text.chars().all(|sign| sign == 'x');
    let words = [
        "*",
        "**",
        "***",
        "changeme",
        "your_api_key",
        "your_api_key_here",
        "your-api-key",
        "placeholder",
        "example",
        "dummy",
        "null",
        "none",
    ];
    let is_example = words.contains(&&*key)
        || key.starts_with("your_") && key.ends_with("_here")
        || ["sk-", "ghp_", "hf_"]
            .iter()
            .any(|start| key.strip_prefix(start).is_some_and(only_x))
        || only_x(&key.replace([' ', '-', '_'], ""));
    key.chars().count() >= 4 && !is_example
}

/// A key that belongs to the host of the address. A key never goes to another host.
fn key_for(env: &Environment, url: &Url, base_url: &str, with_ollama: bool) -> Option<String> {
    let host = url.host_str()?.trim_end_matches('.');
    let is_host = |domain: &str| is_host(url, domain);
    let key = |name: &str| env.get(name).filter(|key| is_key(key));
    let own_server = env
        .get("OPENAI_BASE_URL")
        .is_some_and(|own| own.trim_end_matches('/') == base_url.trim_end_matches('/'));
    let is_openai = is_host("openai.com") || is_host("openai.azure.com") || own_server;
    [
        (with_ollama && is_host("ollama.com"), "OLLAMA_API_KEY"),
        (is_openai, "OPENAI_API_KEY"),
        (is_host("openrouter.ai"), "OPENROUTER_API_KEY"),
    ]
    .into_iter()
    .filter(|(belongs, _)| *belongs)
    .find_map(|(_, name)| key(name))
    .or_else(|| key(&vendor_key(host)?))
}

/// `base_url_host_matches` of Hermes: the host is the domain or a part of it.
fn is_host(url: &Url, domain: &str) -> bool {
    let host = url.host_str().unwrap_or_default().trim_end_matches('.');
    host.strip_suffix(domain)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// The variable for the key of a host: `api.deepseek.com` gives `DEEPSEEK_API_KEY`.
///
/// The name comes from the last part but one. So `api.deepseek.com.example.org` gives
/// `EXAMPLE_API_KEY`, and the other key stays here.
fn vendor_key(host: &str) -> Option<String> {
    let parts: Vec<_> = host
        .split('.')
        .filter(|part| !part.is_empty())
        .skip_while(|part| ["api", "www"].contains(part))
        .collect();
    let [.., vendor, last] = parts[..] else {
        return None;
    };
    let is_address = host.contains(':') || last.contains(|sign: char| sign.is_ascii_digit());
    let vendor = vendor
        .replace(|sign: char| !sign.is_alphanumeric(), "_")
        .to_uppercase();
    // These three have their own rules in `key_for`.
    let has_own_rule = ["OPENAI", "OPENROUTER", "OLLAMA"].contains(&vendor.as_str());
    let is_name = vendor.starts_with(char::is_alphabetic);
    (is_name && !is_address && !has_own_rule).then(|| format!("{vendor}_API_KEY"))
}

#[cfg(test)]
mod tests {
    use ferrmes_prompt::WindowSource;
    use ferrmes_storage::{Store, StoreOptions};

    use super::*;

    fn config(yaml: &str, env: &str) -> Config {
        Config::new(&parse_yaml(yaml).unwrap(), Environment::parse(env)).unwrap()
    }

    fn route(yaml: &str, env: &str) -> Route {
        config(yaml, env).route(None).unwrap()
    }

    #[test]
    fn the_name_of_a_model_loses_only_the_prefix_custom() {
        for (model, name) in [
            ("custom/other", "other"),
            ("custom:other", "other"),
            ("Custom/ a b ", "a b"),
            (" custom /x", "x"),
            ("custom/a/b", "a/b"),
            ("custom/", "custom/"),
            ("custom: ", "custom:"),
            ("a:custom/b", "a:custom/b"),
            ("ollama/x", "ollama/x"),
            ("/x", "/x"),
        ] {
            assert_eq!(without_own_prefix("custom", model), name, "{model}");
            assert_eq!(without_own_prefix("ollama", model), name, "{model}");
        }
        assert_eq!(without_own_prefix("other", " custom/x "), "custom/x");
    }

    #[test]
    fn a_custom_provider_gives_the_address_the_model_and_the_key() {
        let yaml = "
model:
  provider: custom
  base_url: http://127.0.0.1:8080/v1/
  default: small-model
  api_key: secret-1
  context_length: 200000
agent:
  api_max_retries: 1
unknown_section: {a: [1, 2]}
";
        assert_eq!(
            route(yaml, ""),
            Route {
                reconnections: DEFAULT_RECONNECTIONS,
                recovery_rounds: DEFAULT_ROUNDS,
                network_wait: DEFAULT_NETWORK_WAIT,
                guards_empty_answers: true,
                provider: "custom".to_owned(),
                model: "small-model".to_owned(),
                base_url: "http://127.0.0.1:8080/v1".to_owned(),
                url: Url::parse("http://127.0.0.1:8080/v1/chat/completions").unwrap(),
                key: ApiKey("secret-1".to_owned()),
                shown_provider: "custom".to_owned(),
                saved_provider: "custom".to_owned(),
                extras: Extras::default(),
                window: Window {
                    tokens: 200_000,
                    source: WindowSource::Settings,
                },
                shown_window: Window {
                    tokens: 200_000,
                    source: WindowSource::Settings,
                },
                attempts: NonZeroU32::MIN,
                thinking: Thinking::Level("medium".to_owned()),
                echoes_thoughts: false,
            }
        );
        let chosen = config(yaml, "").route(Some("large-model")).unwrap();
        assert_eq!(chosen.model, "large-model");
    }

    #[test]
    fn the_log_uses_only_settings_that_mean_something() {
        let log = |settings: &str| config(&format!("logging: {{{settings}}}"), "").log();
        let default = LogSettings::default();
        let limit = |size, old_files| Some(Limit { size, old_files });
        for (settings, level) in [
            ("level: debug", LevelFilter::DEBUG),
            ("level: Warn", LevelFilter::WARN),
            ("level: ERROR", LevelFilter::ERROR),
            ("level: fatal", LevelFilter::OFF),
            ("level: loud", LevelFilter::INFO),
            ("level: ''", LevelFilter::INFO),
        ] {
            assert_eq!(
                log(settings),
                LogSettings { level, ..default },
                "{settings}"
            );
        }
        for (settings, limit) in [
            ("max_size_mb: 1, backup_count: 7", limit(1_048_576, 7)),
            ("max_size_mb: 0.5", limit(524_288, 3)),
            ("max_size_mb: 0, backup_count: 0", limit(5_242_880, 3)),
            ("max_size_mb: -1", None),
            ("backup_count: -1", None),
        ] {
            assert_eq!(
                log(settings),
                LogSettings { limit, ..default },
                "{settings}"
            );
        }
        assert_eq!(config("logging: 5", "").log(), default);
    }

    #[test]
    fn a_key_goes_only_to_the_host_that_it_belongs_to() {
        let env = "OPENAI_API_KEY=openai-1\nexport OPENROUTER_API_KEY='router-1'\n";
        let key = |base_url: &str, env: &str| {
            let yaml = format!("model: {{provider: custom, default: m, base_url: '{base_url}'}}");
            route(&yaml, env).key.secret().to_owned()
        };
        assert_eq!(key("https://api.openai.com/v1", env), "openai-1");
        assert_eq!(key("https://openrouter.ai/api/v1", env), "router-1");
        assert_eq!(key("https://notopenai.com/v1", env), NO_KEY);
        assert_eq!(key("http://127.0.0.1:1/v1", env), NO_KEY);
        let own = format!("{env}OPENAI_BASE_URL=http://127.0.0.1:1/v1/\n");
        assert_eq!(key("http://127.0.0.1:1/v1", &own), "openai-1");
    }

    #[test]
    fn a_key_can_come_from_a_named_variable() {
        let env = "MY_KEY=mine\n";
        let model = "provider: custom, default: m, base_url: 'http://127.0.0.1:1/v1'";
        for key in [
            "api_key: '${MY_KEY}'",
            "api_key: '${env:MY_KEY}'",
            "key_env: MY_KEY",
        ] {
            assert_eq!(
                route(&format!("model: {{{model}, {key}}}"), env)
                    .key
                    .secret(),
                "mine",
                "{key}"
            );
        }
        let missing = format!("model: {{{model}, api_key: '${{FERRMES_TEST_NOT_SET}}'}}");
        // As `the usual key without a value` in `model_routes.json`.
        let key = route(&missing, env).key;
        assert_eq!(key.secret(), "${FERRMES_TEST_NOT_SET}");
    }

    #[test]
    fn a_key_for_the_vendor_of_the_host_goes_only_to_that_host() {
        // The cases of `test_model_probe_credentials.py` and `test_runtime_provider_resolution.py`.
        let env = "DEEPSEEK_API_KEY=deepseek-1\nOLLAMA_API_KEY=ollama-1\nOPENAI_API_KEY=openai-1\n\
                   MY_LAB_API_KEY=lab-1\nEXAMPLE_API_KEY=\n";
        for (base_url, key) in [
            ("https://api.deepseek.com/v1", "deepseek-1"),
            ("https://API.DeepSeek.com./v1", "deepseek-1"),
            ("https://www.api.my-lab.io/v1", "lab-1"),
            ("https://ollama.com/v1", "ollama-1"),
            ("https://api.deepseek.com.attacker.test/v1", NO_KEY),
            ("https://ollama.example/v1", NO_KEY),
            ("https://api.openai.example/v1", NO_KEY),
            ("https://api.example.com/v1", NO_KEY),
            ("https://deepseek/v1", NO_KEY),
            ("http://localhost:1/v1", NO_KEY),
            ("http://[::1]:1/v1", NO_KEY),
        ] {
            let yaml = format!("model: {{provider: custom, default: m, base_url: '{base_url}'}}");
            assert_eq!(route(&yaml, env).key.secret(), key, "{base_url}");
        }
        assert_eq!(vendor_key("10.0.0.7"), None);
        assert_eq!(vendor_key("api.1host.com"), None);
    }

    #[test]
    fn older_ways_to_write_the_model_work() {
        // The cases of `test_cli_init.py`, from line 587.
        let url = "https://example.com/v1";
        for (yaml, model) in [
            // Settings at the top fill only what the section does not have.
            (format!("base_url: {url}\nmodel: some-model"), "some-model"),
            (format!("base_url: {url}\nmodel: {{default: m}}"), "m"),
            (
                format!("base_url: https://old.example\nmodel: {{default: m, base_url: '{url}'}}"),
                "m",
            ),
            (format!("model: {{default: m, api_base: '{url}'}}"), "m"),
            (
                format!("api_base: {url}\nmodel: {{default: m, api_base: 'https://a.example'}}"),
                "m",
            ),
            (
                format!("api_base: https://a.example\nmodel: {{default: m, base_url: '{url}'}}"),
                "m",
            ),
            // `default`, then `model`, then `name`.
            (
                format!("model: {{model: m-key, base_url: '{url}'}}"),
                "m-key",
            ),
            (
                format!("model: {{name: n-key, base_url: '{url}'}}"),
                "n-key",
            ),
            (
                format!("model: {{name: n-key, model: m-key, base_url: '{url}'}}"),
                "m-key",
            ),
            (
                format!("model: {{default: '', name: n-key, base_url: '{url}'}}"),
                "n-key",
            ),
            // A name with its provider. The server and the protocol come only from the section, as in
            // `test_nested_extras_do_not_change_endpoint_precedence` of Hermes.
            (
                format!(
                    "model: {{default: {{provider: custom, model: x/y, base_url: 'https://nested.example/v1', \
                    api_mode: anthropic_messages}}, base_url: '{url}'}}"
                ),
                "x/y",
            ),
            (
                format!("model: {{name: {{default: ' x/y '}}, base_url: '{url}'}}"),
                "x/y",
            ),
        ] {
            let route = route(&yaml, "");
            assert_eq!(route.model, model, "{yaml}");
            assert_eq!(
                route.url.as_str(),
                "https://example.com/v1/chat/completions",
                "{yaml}"
            );
        }
        let length = |yaml: &str| route(yaml, "").window.pinned();
        let model = format!("default: m, base_url: '{url}'");
        assert_eq!(
            length(&format!("context_length: 8000\nmodel: {{{model}}}")),
            Some(8000)
        );
        assert_eq!(
            length(&format!(
                "context_length: 8000\nmodel: {{{model}, context_length: 9000}}"
            )),
            Some(9000)
        );
    }

    #[test]
    fn the_provider_of_the_section_comes_before_the_older_places() {
        let provider = |yaml: &str| config(yaml, "").model.provider;
        for (yaml, expected) in [
            ("provider: opencode-go\nmodel: {default: m}", "opencode-go"),
            (
                "provider: stale\nmodel: {default: m, provider: right}",
                "right",
            ),
            ("model: {default: {provider: nous, model: m}}", "nous"),
            (
                "model: {default: {provider: nous, model: m}, provider: auto}",
                "nous",
            ),
            (
                "model: {default: {provider: nous, model: m}, provider: anthropic}",
                "anthropic",
            ),
            ("model: {model: {provider: openai, model: m}}", "openai"),
            (
                "provider: stale\nmodel: {name: {provider: openai, model: m}}",
                "openai",
            ),
            ("model: {default: m, provider: 2}", "2"),
        ] {
            assert_eq!(provider(yaml).as_deref(), Some(expected), "{yaml}");
        }
        assert_eq!(provider("model: {default: m}"), None);
    }

    #[test]
    fn settings_that_are_not_ported_are_refused() {
        let refused = |yaml| config(yaml, "").route(None).unwrap_err();
        assert_eq!(refused(""), RouteError::NoModel);
        assert_eq!(refused("model:"), RouteError::NoModel);
        assert_eq!(
            refused("model: some/model"),
            RouteError::Provider("auto".to_owned())
        );
        assert_eq!(
            refused("model: {provider: anthropic, default: m, base_url: 'https://example.com'}"),
            RouteError::Provider("anthropic".to_owned())
        );
        assert_eq!(
            refused(
                "model: {default: m, base_url: 'https://example.com', api_mode: codex_responses}"
            ),
            RouteError::ApiMode("codex_responses".to_owned())
        );
        assert_eq!(
            refused("model: {default: m, base_url: 'example.com/v1'}"),
            RouteError::BaseUrl("example.com/v1".to_owned())
        );
    }

    #[test]
    fn disk_watchdog_rearms_with_the_hermes_default_but_not_explicit_null() {
        for (yaml, expected) in [
            ("gateway: {}", Some("300")),
            ("gateway: {startup_watchdog_timeout_seconds: null}", None),
            (
                "gateway: {startup_watchdog_timeout_seconds: 45}",
                Some("45"),
            ),
        ] {
            let config = config(yaml, "");
            assert_eq!(config.watchdog_settings().1.as_deref(), expected);
        }
    }

    // WD-002: a managed off switch overrides the profile without discarding its timeout.
    #[test]
    fn disk_watchdog_reads_the_managed_switch_and_timeout() {
        let overlaid = |user: &str, managed: Option<&str>, env_text: &str| {
            let user = parse_yaml(user).unwrap();
            let managed = managed.map(|text| safe_load(text).unwrap());
            let env = Environment::parse(env_text);
            let merged = apply_overlay(&user, managed.as_ref(), &env);
            Config::from_expanded(merged, env, false).unwrap()
        };
        let off = overlaid(
            "gateway: {startup_watchdog: true, startup_watchdog_timeout_seconds: 42}",
            Some("gateway: {startup_watchdog: false}"),
            "",
        );
        assert_eq!(off.watchdog_settings(), (false, Some("42".into())));

        let timeout = overlaid(
            "gateway: {startup_watchdog: true, startup_watchdog_timeout_seconds: 42}",
            Some("gateway: {startup_watchdog_timeout_seconds: 65}"),
            "",
        );
        assert_eq!(timeout.watchdog_settings(), (true, Some("65".into())));

        let profile = overlaid(
            "gateway: {startup_watchdog: false}",
            None,
            "FERRMES_TEST_ADMIN_DEADLINE=65\n",
        );
        assert!(!profile.watchdog_settings().0);

        let pinned = overlaid(
            "gateway: {startup_watchdog: false}",
            Some("gateway: {startup_watchdog_timeout_seconds: '${FERRMES_TEST_ADMIN_DEADLINE}'}"),
            "FERRMES_TEST_ADMIN_DEADLINE=65\n",
        );
        let oracle: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/gateway/hermes/disk-watchdog.json"
        ))
        .unwrap();
        assert_eq!(
            pinned.watchdog_settings().1.as_deref(),
            oracle["watchdog_managed_dotenv"].as_str()
        );
    }

    #[test]
    fn the_idle_time_has_a_default_and_zero_turns_it_off() {
        let idle = |yaml: &str| config(yaml, "").idle_exit();
        assert_eq!(idle(""), Some(DEFAULT_IDLE_EXIT));
        assert_eq!(
            idle("gateway: {unmanaged_idle_exit_seconds: 1.5}"),
            Some(Duration::from_millis(1500))
        );
        for never in ["0", "-5", "'0'", ".inf", "false"] {
            let yaml = format!("gateway: {{unmanaged_idle_exit_seconds: {never}}}");
            assert_eq!(idle(&yaml), None, "{never}");
        }
    }

    /// `true` is 1 for `float` in Python. Hermes makes a text of the times for a stop first, and `True` is no
    /// number.
    #[test]
    fn true_is_a_number_only_where_hermes_takes_it_for_one() {
        let yes = config(
            "model: {provider: custom, default: m, base_url: 'http://127.0.0.1:1'}\n\
             agent: {offline_wait_minutes: true, restart_drain_timeout: true, gateway_timeout: true, \
             restart_after_turn_timeout: true}\n\
             gateway: {unmanaged_idle_exit_seconds: true}",
            "",
        );
        assert_eq!(yes.idle_exit(), Some(Duration::from_secs(1)));
        let route = yes.route(None).unwrap();
        assert_eq!(route.network_wait, Duration::from_mins(1));
        assert_eq!(yes.drain_time(), Duration::ZERO);
        assert_eq!(yes.longest_silence(), Some(DEFAULT_SILENCE));
        assert_eq!(yes.restart_warning_time(), Duration::from_secs(1));
    }

    /// `_bridge_section_to_env` and `_load_env_or_agent_cfg_timeout` in Hermes.
    #[test]
    fn each_time_for_a_stop_has_its_own_order_of_settings() {
        let env = "HERMES_RESTART_DRAIN_TIMEOUT=30\nHERMES_CRON_DRAIN_TIMEOUT=20\nHERMES_RESTART_AFTER_TURN_TIMEOUT=0\nHERMES_AGENT_TIMEOUT=40\n";
        let times = |yaml: &str| {
            let config = config(yaml, env);
            let silence = config.longest_silence().unwrap().as_secs();
            let times = [
                config.drain_time(),
                config.drain_time_of_programs(),
                config.restart_warning_time(),
            ];
            (times.map(|time| time.as_secs()), silence)
        };
        assert_eq!(times(""), ([30, 20, 0], 40));
        let in_file = "agent: {restart_drain_timeout: 5, cron_drain_timeout: 0, restart_after_turn_timeout: 6, gateway_timeout: 7}";
        assert_eq!(times(in_file), ([5, 0, 0], 7));
        let nothing = "agent: {restart_drain_timeout: null, cron_drain_timeout: null, restart_after_turn_timeout: null, gateway_timeout: null}";
        assert_eq!(times(nothing), ([0, 30, 0], DEFAULT_SILENCE.as_secs()));
    }

    /// Cases of `test_empty_response_guard.py` in Hermes.
    #[test]
    fn only_a_clear_no_turns_a_guard_off() {
        for no in ["false", "'false'", "' Off '", "'0'", "no"] {
            let guard = config(
                &format!("agent: {{empty_response_guard: {{enabled: {no}}}}}"),
                "",
            );
            assert!(!guard.guards_empty_answers(), "{no}");
        }
        for yes in [
            "{}",
            "{enabled: true}",
            "{enabled: 0}",
            "{enabled: null}",
            "false",
        ] {
            let guard = config(&format!("agent: {{empty_response_guard: {yes}}}"), "");
            assert!(guard.guards_empty_answers(), "{yes}");
        }
    }

    /// The numbers are those of `int` and `float` in Python.
    #[test]
    fn a_number_can_have_another_form() {
        let settings = |value: &str| {
            let yaml = format!(
                "model: {{provider: custom, default: m, base_url: 'http://127.0.0.1:1', context_length: {value}}}\n\
                 agent: {{api_max_retries: {value}}}\n\
                 gateway: {{unmanaged_idle_exit_seconds: {value}}}"
            );
            let config = config(&yaml, "");
            let route = config.route(None).unwrap();
            (
                route.attempts.get(),
                config.model.context_length,
                config.idle_exit(),
            )
        };
        let seconds = |seconds| Some(Duration::from_secs_f64(seconds));
        assert_eq!(settings("5"), (5, Some(5), seconds(5.0)));
        assert_eq!(settings("' 5 '"), (5, Some(5), seconds(5.0)));
        assert_eq!(settings("5.9"), (5, Some(5), seconds(5.9)));
        assert_eq!(settings("-5"), (1, Some(-5), None));
        assert_eq!(
            config("agent: [5]\ngateway: [0]", "").idle_exit(),
            Some(DEFAULT_IDLE_EXIT)
        );
        for nothing in ["many", "[5]", "{a: 5}", "null"] {
            assert_eq!(
                settings(nothing),
                (3, None, Some(DEFAULT_IDLE_EXIT)),
                "{nothing}"
            );
        }
    }

    /// Rule YAML-001, with the answers of Hermes in `tests/gateway/hermes/numbers.json`. The settings of the watchdog of the
    /// loop are a finding of the check of the plugin runtime.
    #[test]
    fn each_form_of_a_number_is_the_time_and_the_size_of_hermes() {
        let answers = include_str!("../../tests/gateway/hermes/numbers.json");
        let answers: Vec<Value> = serde_json::from_str(answers).unwrap();
        let cases = include_str!("../../tests/gateway/hermes/cases.json");
        let cases: Value = serde_json::from_str(cases).unwrap();
        assert_eq!(cases["numbers"].as_array().unwrap().len(), answers.len());
        for hermes in answers {
            let value = hermes["name"].as_str().unwrap();
            let yaml = format!(
                "model: {{provider: custom, default: m, base_url: 'http://127.0.0.1:1'}}\n\
                 gateway: {{unmanaged_idle_exit_seconds: {value}, loop_watchdog: {value}, \
                 loop_watchdog_probe_interval_s: {value}, loop_watchdog_probe_timeout_s: 20, \
                 loop_watchdog_max_strikes: {value}}}\n\
                 loop_watchdog_probe_timeout_s: {value}\n\
                 agent: {{restart_drain_timeout: {value}, restart_after_turn_timeout: {value}, \
                 gateway_timeout: {value}, offline_wait_minutes: {value}}}\n\
                 logging: {{max_size_mb: {value}}}"
            );
            let config = config(&yaml, "");
            // Rust has no time that is as long as the largest number, so there it is the longest one.
            let time = |name: &str| {
                let seconds = hermes[name].as_f64().unwrap().max(0.0);
                Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
            };
            let or_never = |time: Duration| {
                Some(time).filter(|time| !time.is_zero() && *time != Duration::MAX)
            };
            assert_eq!(config.idle_exit(), or_never(time("idle_exit")), "{value}");
            assert_eq!(config.drain_time(), time("drain"), "{value}");
            assert_eq!(
                config.restart_warning_time(),
                time("restart_warning"),
                "{value}"
            );
            let silence = Some(time("silence")).filter(|time| !time.is_zero());
            assert_eq!(config.longest_silence(), silence, "{value}");
            let wait = config.route(None).unwrap().network_wait;
            assert_eq!(wait, time("network_wait"), "{value}");
            let limits = config.loop_limits();
            assert_eq!(limits.is_some(), hermes["loop_watchdog"], "{value}");
            if let Some(limits) = limits {
                assert_eq!(limits.interval, time("loop_interval"), "{value}");
                assert_eq!(limits.timeout, time("loop_timeout"), "{value}");
                assert_eq!(limits.max_strikes, hermes["loop_strikes"], "{value}");
            }
            // A size that is no number stops Hermes with this error. The port takes the usual size.
            let size = match &hermes["log_size"] {
                Value::String(error) => {
                    assert_eq!(error, "TypeError");
                    Some(5 * 1024 * 1024)
                }
                size => {
                    let size = size.as_f64().unwrap();
                    (size >= 0.0).then(|| {
                        format!("{size:.0}")
                            .parse()
                            .unwrap_or(i64::MAX.unsigned_abs())
                    })
                }
            };
            assert_eq!(config.log().limit.map(|limit| limit.size), size, "{value}");
        }
    }

    /// DBF-004: a store that opens later takes the present settings. While nobody can read `.env`, the last ones stay.
    #[tokio::test]
    async fn a_store_takes_the_present_variables() {
        let home = tempfile::tempdir().unwrap();
        let env = home.path().join(".env");
        let provider = "persistence: {provider: '${PROVIDER_OF_THE_TEST}'}";
        fs::write(home.path().join("config.yaml"), provider).unwrap();
        fs::write(&env, "PROVIDER_OF_THE_TEST=sqlite").unwrap();
        let config = Config::read(home.path()).await.unwrap();
        let options = StoreOptions {
            database: config.database(home.path()),
            ..StoreOptions::default()
        };
        // Another test can start a program at any time. It has the log of a closed store for a moment, and then nobody can
        // open the same file.
        let open = |name| Store::open(&home.path().join(name), options.clone());
        drop(open("first.db").unwrap());
        fs::remove_file(&env).unwrap();
        fs::create_dir(&env).unwrap();
        drop(open("second.db").unwrap());
        fs::remove_dir(&env).unwrap();
        fs::write(&env, "PROVIDER_OF_THE_TEST=").unwrap();
        drop(open("third.db").unwrap());
        // Hermes takes the value as it is, at the start and later.
        fs::write(&env, "PROVIDER_OF_THE_TEST=' sqlite '").unwrap();
        let config = Config::read(home.path()).await.unwrap();
        let at_start = StoreOptions {
            database: config.database,
            ..StoreOptions::default()
        };
        let path = home.path().join("at the start.db");
        for refused in [open("later.db"), Store::open(&path, at_start)] {
            let refused = refused.unwrap_err().to_string();
            assert!(refused.contains("provider ' sqlite '"), "{refused}");
        }
    }

    #[test]
    fn no_error_or_debug_text_shows_a_key() {
        let mistake = parse_yaml("model:\n  api_key: secret-1\n  api_key2: [secret-1")
            .err()
            .unwrap();
        assert!(!mistake.contains("secret-1"), "{mistake}");
        let key = ApiKey("secret-1".to_owned());
        assert_eq!(format!("{key:?}"), "ApiKey(..)");
        assert_eq!(key.redact("bad key secret-1"), "bad key [key]");
        let env = Environment::parse("OPENAI_API_KEY=secret-1\n");
        let debug = format!("{env:?}");
        assert!(!debug.contains("secret-1"), "{debug}");
        assert!(debug.contains("OPENAI_API_KEY"), "{debug}");
    }

    /// Intent: `ferrmes-l3j.42` — when `config.yaml` has a mistake at startup, `read_config`
    /// takes stop/silence times, idle exit, log level, and database settings from the newest good
    /// copy in `backups/config/`, while keeping `loop_watchdog` and `gateway.standalone` at defaults
    /// and keeping WAL when the good copy names no `journal_mode`.
    #[tokio::test]
    async fn broken_startup_config_takes_only_hermes_good_copy_settings() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let backups = home.join("backups/config");
        fs::create_dir_all(&backups).unwrap();
        fs::write(home.join("config.yaml"), "agent: [\n").unwrap();
        fs::write(
            backups.join("config.yaml.good.20260101-000001"),
            "agent:\n  restart_drain_timeout: 10\ngateway:\n  unmanaged_idle_exit_seconds: 60\n",
        )
        .unwrap();
        fs::write(
            backups.join("config.yaml.good.20260101-000002"),
            "agent:\n  restart_drain_timeout: 42\ngateway:\n  unmanaged_idle_exit_seconds: 120\n  standalone: true\n  loop_watchdog_max_strikes: 7\nlogging:\n  level: debug\n",
        )
        .unwrap();

        let live = ferrmes_settings::LiveSettings::new(|_| ());
        let fallback = live.read_root(home);
        assert!(fallback.is_some());

        let (config, mistake) = super::super::read_config(home, fallback.as_deref()).await;
        assert!(mistake.is_some());
        assert_eq!(config.drain_time(), Duration::from_secs(42));
        assert_eq!(config.idle_exit(), Some(Duration::from_secs(120)));
        assert_eq!(config.log().level, LevelFilter::DEBUG);
        assert_eq!(config.database(home).configured_journal(), "wal");
        // Loop watchdog and standalone stay at defaults on a broken file, matching Hermes v1.0.8.
        assert_eq!(
            config.loop_limits().unwrap().max_strikes,
            DEFAULT_LOOP_LIMITS.max_strikes
        );
        assert!(!config.is_standalone());
    }

    /// Intent: `ferrmes-9xd` — administrator model overlays in `Config::route` preserve the user's
    /// server endpoint/key on bare `model: x`, let admin root keys win over `model.*`, and preserve
    /// user bare `model: x` when admin sets a mapping.
    #[test]
    fn admin_model_overlay_preserves_user_endpoint_and_wins_on_root_keys() {
        let env = Environment::parse("");
        let user = parse_yaml(
            "model:\n  default: user-model\n  provider: custom\n  base_url: http://127.0.0.1:8000/v1\n  api_key: synthetic-key\n",
        )
        .unwrap();
        let admin_bare = parse_yaml("model: admin-model\n").unwrap();
        let merged = apply_overlay(&user, Some(&admin_bare), &env);
        let route = Config::from_expanded(merged, env.clone(), false)
            .unwrap()
            .route(None)
            .unwrap();
        assert_eq!(route.model, "admin-model");
        assert_eq!(route.base_url, "http://127.0.0.1:8000/v1");
        assert_eq!(route.key.secret(), "synthetic-key");

        let admin_root = parse_yaml(
            "provider: custom\nbase_url: http://127.0.0.1:9000/v1\nmodel:\n  model: pinned-model\n",
        )
        .unwrap();
        let merged = apply_overlay(&user, Some(&admin_root), &env);
        let route = Config::from_expanded(merged, env.clone(), false)
            .unwrap()
            .route(None)
            .unwrap();
        assert_eq!(route.model, "pinned-model");
        assert_eq!(route.base_url, "http://127.0.0.1:9000/v1");

        let user_bare = parse_yaml("model: user-bare\n").unwrap();
        let admin_map =
            parse_yaml("model:\n  provider: custom\n  base_url: http://127.0.0.1:9001/v1\n")
                .unwrap();
        let merged = apply_overlay(&user_bare, Some(&admin_map), &env);
        let route = Config::from_expanded(merged, env, false)
            .unwrap()
            .route(None)
            .unwrap();
        assert_eq!(route.model, "user-bare");
        assert_eq!(route.base_url, "http://127.0.0.1:9001/v1");
    }
}
