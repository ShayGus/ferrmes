//! Reads the settings that this part of the gateway uses from `config.yaml` and `.env`.

use std::{
    collections::HashMap,
    env, fmt, io,
    num::NonZeroU32,
    path::{Path, PathBuf},
    time::Duration,
};

use reqwest::Url;
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_json::{Map, Value};

use super::policy;

const DEFAULT_IDLE_EXIT: Duration = Duration::from_mins(10);
const DEFAULT_RESTART_WARNING: Duration = Duration::from_mins(30);
const DEFAULT_ATTEMPTS: NonZeroU32 = NonZeroU32::new(3).unwrap();
/// Hermes sends this text to a server that needs no key.
const NO_KEY: &str = "no-key-required";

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
        "ferrmes cannot use the provider `{0}` yet. It can use only `provider: custom` with a `base_url`"
    )]
    Provider(String),
    #[error("ferrmes cannot use `api_mode: {0}` yet. It can use only `chat_completions`")]
    ApiMode(String),
    #[error("`model.base_url` is not an http or https address: `{0}`")]
    BaseUrl(String),
    #[error("`model.api_key` changed after the start of this chat. Start a new chat")]
    OtherKey,
    #[error("the settings that this chat keeps have a mistake: {0}")]
    Kept(String),
}

/// The settings from `config.yaml` and `.env`.
#[derive(Default)]
pub(super) struct Config {
    model: ModelSettings,
    agent: Agent,
    gateway: GatewaySection,
    env: Environment,
    /// Each section of the file, also those that only a chat keeps for Hermes.
    sections: Map<String, Value>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct File {
    model: Option<Model>,
    agent: Option<Agent>,
    gateway: Option<GatewaySection>,
    // Older files have these settings of the model here.
    #[serde(deserialize_with = "text_or_number")]
    provider: Option<String>,
    base_url: Option<String>,
    api_base: Option<String>,
    context_length: Option<u64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Model {
    Name(String),
    Section(Box<ModelSection>),
}

/// The `model` section as it can be in the file. The first of the three names that has a text counts.
#[derive(Default, Deserialize)]
#[serde(default)]
struct ModelSection {
    default: Option<ModelName>,
    model: Option<ModelName>,
    name: Option<ModelName>,
    #[serde(deserialize_with = "text_or_number")]
    provider: Option<String>,
    base_url: Option<String>,
    /// The name of `base_url` in other programs.
    api_base: Option<String>,
    api_key: Option<String>,
    #[serde(alias = "api_key_env")]
    key_env: Option<String>,
    api_mode: Option<String>,
    context_length: Option<u64>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ModelName {
    Plain(String),
    WithProvider(Box<ModelWithProvider>),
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
    #[serde(flatten)]
    #[expect(
        clippy::zero_sized_map_values,
        reason = "`flatten` needs a map, and only the names are used"
    )]
    not_used: HashMap<String, IgnoredAny>,
}

/// The settings of the model, after each one has only one place.
#[derive(Default)]
struct ModelSettings {
    name: Option<String>,
    provider: Option<String>,
    base_url: Option<String>,
    api_key: Option<String>,
    key_env: Option<String>,
    api_mode: Option<String>,
    context_length: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Agent {
    api_max_retries: Option<u32>,
    // A mistake in one of these does not stop the gateway. It uses the default, as Hermes does.
    restart_drain_timeout: Option<Value>,
    restart_after_turn_timeout: Option<Value>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct GatewaySection {
    unmanaged_idle_exit_seconds: Option<Value>,
}

impl ModelSettings {
    /// Reads the older and the other ways to write the settings, with the order of Hermes.
    fn from_file(file: File) -> (Self, Agent, GatewaySection) {
        let section = match file.model {
            None => ModelSection::default(),
            Some(Model::Name(name)) => ModelSection {
                default: Some(ModelName::Plain(name)),
                ..ModelSection::default()
            },
            Some(Model::Section(section)) => *section,
        };
        let mut provider = filled(section.provider);
        let mut chosen = None;
        for (place, name) in [
            ("default", section.default),
            ("model", section.model),
            ("name", section.name),
        ] {
            let name = match name {
                None => None,
                Some(ModelName::Plain(name)) => filled(Some(name)),
                Some(ModelName::WithProvider(nested)) => {
                    let nested = *nested;
                    for key in nested.not_used.keys() {
                        // The value can be a key for a server, so only its name goes to the log.
                        tracing::warn!("config.yaml: model.{place}.{key} is not used");
                    }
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
        let settings = Self {
            name: chosen,
            provider: provider.or_else(|| filled(file.provider)),
            base_url: filled(section.base_url)
                .or_else(|| filled(file.base_url))
                .or_else(|| filled(file.api_base))
                .or_else(|| filled(section.api_base)),
            api_key: section.api_key,
            key_env: section.key_env,
            api_mode: section.api_mode,
            context_length: [section.context_length, file.context_length]
                .into_iter()
                .flatten()
                .find(|length| *length > 0),
        };
        (
            settings,
            file.agent.unwrap_or_default(),
            file.gateway.unwrap_or_default(),
        )
    }
}

/// The text without the space around it, if it has something.
fn filled(text: Option<String>) -> Option<String> {
    Some(text?.trim().to_owned()).filter(|text| !text.is_empty())
}

/// Reads a name. A name of digits, such as `provider: 2`, is a number in YAML.
fn text_or_number<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    match Value::deserialize(deserializer)? {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text)),
        Value::Number(number) => Ok(Some(number.to_string())),
        _ => Err(serde::de::Error::custom("this must be a text")),
    }
}

/// Where a chat sends its messages. It does not change during the chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Route {
    pub(super) provider: String,
    pub(super) model: String,
    /// The address of the server as it is in the settings.
    pub(super) base_url: String,
    pub(super) url: Url,
    pub(super) key: ApiKey,
    pub(super) context_length: Option<u64>,
    /// How many times the gateway sends one message before it gives up.
    pub(super) attempts: NonZeroU32,
}

/// A key for a model server. Its `Debug` text does not show the key.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct ApiKey(String);

impl ApiKey {
    pub(super) fn secret(&self) -> &str {
        &self.0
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
            context_length: None,
            attempts: DEFAULT_ATTEMPTS,
        }
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(..)")
    }
}

impl Config {
    /// Reads the files. A file that does not exist is the same as an empty file.
    pub(super) async fn read(home: &Path) -> Result<Self, ConfigError> {
        let path = home.join("config.yaml");
        let text = read_if_present(&path).await?.unwrap_or_default();
        let env = read_if_present(&home.join(".env")).await?;
        Self::parse(&text, &env.unwrap_or_default())
            .map_err(|reason| ConfigError::Invalid { path, reason })
    }

    fn parse(yaml: &str, env: &str) -> Result<Self, String> {
        let (model, agent, gateway) = ModelSettings::from_file(parse_yaml(yaml)?);
        Ok(Self {
            model,
            agent,
            gateway,
            env: Environment::parse(env),
            sections: parse_yaml(yaml)?,
        })
    }

    /// The settings in the form that a new chat keeps: with the values of the variables, and with one place
    /// for each setting of the model. `model` is the choice of the client, if it made one.
    pub(super) fn for_a_chat(&self, model: Option<&str>) -> Value {
        let mut sections = self.sections.clone();
        let mut chosen = match sections.remove("model") {
            Some(Value::Object(section)) => section,
            _ => Map::new(),
        };
        for name in ["provider", "base_url", "api_base", "context_length"] {
            sections.remove(name);
        }
        for name in ["default", "model", "name", "api_base"] {
            chosen.remove(name);
        }
        let settings = &self.model;
        for (name, value) in [
            ("default", model.or(settings.name.as_deref())),
            ("provider", settings.provider.as_deref()),
            ("base_url", settings.base_url.as_deref()),
        ] {
            if let Some(value) = value {
                chosen.insert(name.to_owned(), value.into());
            }
        }
        if let Some(length) = settings.context_length {
            chosen.insert("context_length".to_owned(), length.into());
        }
        if !chosen.is_empty() {
            sections.insert("model".to_owned(), chosen.into());
        }
        sections.retain(|_, section| !section.is_null());
        let mut sections = Value::Object(sections);
        self.env.expand_all(&mut sections);
        sections
    }

    /// How long a gateway that a client started stays without work. `None` means that it stays.
    pub(super) fn idle_exit(&self) -> Option<Duration> {
        let name = "gateway.unmanaged_idle_exit_seconds";
        let setting = self.gateway.unmanaged_idle_exit_seconds.as_ref();
        time(name, setting, DEFAULT_IDLE_EXIT).filter(|time| !time.is_zero())
    }

    /// How long the running turns can go on after the gateway began to stop. `None` is without end.
    pub(super) fn drain_time(&self) -> Option<Duration> {
        let name = "agent.restart_drain_timeout";
        let setting = self
            .variable("HERMES_RESTART_DRAIN_TIMEOUT")
            .or_else(|| self.agent.restart_drain_timeout.clone());
        time(name, setting.as_ref(), Duration::ZERO)
    }

    /// How often the log says what holds a restart. `None` means never.
    pub(super) fn restart_warning(&self) -> Option<Duration> {
        let name = "agent.restart_after_turn_timeout";
        let setting = self
            .variable("HERMES_RESTART_AFTER_TURN_TIMEOUT")
            .or_else(|| self.agent.restart_after_turn_timeout.clone());
        time(name, setting.as_ref(), DEFAULT_RESTART_WARNING)
    }

    fn variable(&self, name: &str) -> Option<Value> {
        self.env.get(name).map(Value::String)
    }

    /// Finds the model server of a chat from the settings that the chat keeps.
    pub(super) fn route_of_chat(&self, kept: &Value) -> Result<Route, RouteError> {
        let request = &kept["request_json"].as_str().unwrap_or("{}");
        let request: Value =
            serde_json::from_str(request).map_err(|error| RouteError::Kept(error.to_string()))?;
        if request["follow_profile_config"] == true {
            return self.route(request["model"].as_str());
        }
        let settings = policy::settings(kept, &self.for_a_chat(None))
            .map_err(|error| RouteError::Kept(error.to_string()))?
            .ok_or(RouteError::OtherKey)?;
        let file = serde_json::from_value(settings)
            .map_err(|error| RouteError::Kept(error.to_string()))?;
        let (model, agent, _) = ModelSettings::from_file(file);
        self.find_route(&model, &agent, None)
    }

    /// Finds the model server that the settings name now. `model` is the choice of the client, if it made one.
    pub(super) fn route(&self, model: Option<&str>) -> Result<Route, RouteError> {
        self.find_route(&self.model, &self.agent, model)
    }

    fn find_route(
        &self,
        settings: &ModelSettings,
        agent: &Agent,
        model: Option<&str>,
    ) -> Result<Route, RouteError> {
        let setting = |value: &Option<String>| {
            value
                .as_deref()
                .map(|value| self.env.expand(value).trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let model = model
            .map(str::to_owned)
            .or_else(|| setting(&settings.name))
            .ok_or(RouteError::NoModel)?;
        let provider = setting(&settings.provider).unwrap_or_else(|| "auto".to_owned());
        let ("custom" | "auto", Some(base_url)) = (provider.as_str(), setting(&settings.base_url))
        else {
            return Err(RouteError::Provider(provider));
        };
        if let Some(mode) = setting(&settings.api_mode).filter(|mode| mode != "chat_completions") {
            return Err(RouteError::ApiMode(mode));
        }
        let url =
            chat_completions(&base_url).ok_or_else(|| RouteError::BaseUrl(base_url.clone()))?;
        let key = setting(&settings.api_key)
            .filter(|key| !key.contains("${"))
            .or_else(|| self.env.get(&setting(&settings.key_env)?))
            .or_else(|| self.env.key_for(&url, &base_url))
            .unwrap_or_else(|| NO_KEY.to_owned());
        Ok(Route {
            provider: "custom".to_owned(),
            model,
            base_url,
            url,
            key: ApiKey(key),
            context_length: settings.context_length,
            attempts: agent.api_max_retries.map_or(DEFAULT_ATTEMPTS, |count| {
                NonZeroU32::new(count).unwrap_or(NonZeroU32::MIN)
            }),
        })
    }
}

/// Reads a number of seconds as Python does. A negative number is zero. `None` is without end.
fn time(name: &str, setting: Option<&Value>, default: Duration) -> Option<Duration> {
    let seconds = match setting {
        None | Some(Value::Null) => return Some(default),
        Some(Value::Bool(is_one)) => Some(f64::from(*is_one)),
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) if text.trim().is_empty() => return Some(default),
        Some(Value::String(text)) => text.trim().parse().ok(),
        Some(Value::Array(_) | Value::Object(_)) => None,
    };
    let Some(seconds) = seconds else {
        tracing::warn!("{name} is not a number, so the gateway uses {default:?}");
        return Some(default);
    };
    Duration::try_from_secs_f64(seconds.max(0.0)).ok()
}

async fn read_if_present(path: &Path) -> Result<Option<String>, ConfigError> {
    match tokio::fs::read_to_string(path).await {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(ConfigError::Read {
            path: path.to_owned(),
            source,
        }),
    }
}

fn parse_yaml<T: DeserializeOwned + Default>(text: &str) -> Result<T, String> {
    // The reason must not show the lines of the file, because one of them can hold a key.
    let options = serde_saphyr::options! {
        with_snippet: false,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::LastWins,
    };
    let file: Option<T> =
        serde_saphyr::from_str_with_options(text, options).map_err(|error| error.to_string())?;
    Ok(file.unwrap_or_default())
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

/// The variables from `.env`, and then those of the process. Hermes uses the same order.
#[derive(Default)]
struct Environment {
    file: HashMap<String, String>,
}

impl Environment {
    fn parse(text: &str) -> Self {
        let mut file = HashMap::new();
        for line in dotenvy::from_read_iter(text.as_bytes()) {
            if let Ok((name, value)) = line {
                file.insert(name, value);
            } else {
                // The error itself shows the line, and the line can hold a key.
                tracing::warn!("a line in .env has a mistake, and it is not used");
            }
        }
        Self { file }
    }

    fn get(&self, name: &str) -> Option<String> {
        let value = self
            .file
            .get(name)
            .cloned()
            .or_else(|| env::var(name).ok())?;
        Some(value.trim().to_owned()).filter(|value| !value.is_empty())
    }

    /// Replaces `${NAME}` and `${env:NAME}`. A name that has no value stays as it is.
    fn expand(&self, text: &str) -> String {
        let mut expanded = String::with_capacity(text.len());
        let mut rest = text;
        while let Some((before, after)) = rest.split_once("${") {
            let Some((name, after)) = after.split_once('}') else {
                break;
            };
            expanded.push_str(before);
            match self.get(name.trim().trim_start_matches("env:")) {
                Some(value) => expanded.push_str(&value),
                None => expanded.extend(["${", name, "}"]),
            }
            rest = after;
        }
        expanded + rest
    }

    /// Replaces the names of variables in each text of the settings.
    fn expand_all(&self, settings: &mut Value) {
        match settings {
            Value::String(text) => *text = self.expand(text),
            Value::Array(items) => items.iter_mut().for_each(|item| self.expand_all(item)),
            Value::Object(fields) => fields.values_mut().for_each(|field| self.expand_all(field)),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    /// A key that belongs to the host of the address. A key never goes to another host.
    fn key_for(&self, url: &Url, base_url: &str) -> Option<String> {
        let host = url.host_str()?.trim_end_matches('.');
        let is_host = |domain: &str| {
            host.strip_suffix(domain)
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        };
        let own_server = self
            .get("OPENAI_BASE_URL")
            .is_some_and(|own| own.trim_end_matches('/') == base_url.trim_end_matches('/'));
        let is_openai = is_host("openai.com") || is_host("openai.azure.com") || own_server;
        [
            (is_host("ollama.com"), "OLLAMA_API_KEY"),
            (is_openai, "OPENAI_API_KEY"),
            (is_host("openrouter.ai"), "OPENROUTER_API_KEY"),
        ]
        .into_iter()
        .filter(|(belongs, _)| *belongs)
        .find_map(|(_, name)| self.get(name))
        .or_else(|| self.get(&vendor_key(host)?))
    }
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
    use serde_json::json;

    use super::*;

    fn config(yaml: &str, env: &str) -> Config {
        Config::parse(yaml, env).unwrap()
    }

    fn route(yaml: &str, env: &str) -> Route {
        config(yaml, env).route(None).unwrap()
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
                provider: "custom".to_owned(),
                model: "small-model".to_owned(),
                base_url: "http://127.0.0.1:8080/v1/".to_owned(),
                url: Url::parse("http://127.0.0.1:8080/v1/chat/completions").unwrap(),
                key: ApiKey("secret-1".to_owned()),
                context_length: Some(200_000),
                attempts: NonZeroU32::MIN,
            }
        );
        let chosen = config(yaml, "").route(Some("large-model")).unwrap();
        assert_eq!(chosen.model, "large-model");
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
        assert_eq!(route(&missing, env).key.secret(), NO_KEY);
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
        let length = |yaml: &str| route(yaml, "").context_length;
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
    fn a_chat_keeps_all_settings_in_one_form() {
        let yaml = "
base_url: 'http://${HOST}/v1'
context_length: 8000
model: {name: {provider: custom, model: x/y}, api_key: '${KEY}', timeout: 5}
empty:
discord: {prompts: {123: '${HOST} and ${OTHER}'}}
";
        assert_eq!(
            config(yaml, "HOST=a.example\nKEY=key-1\n").for_a_chat(None),
            json!({
                "model": {
                    "default": "x/y", "provider": "custom", "base_url": "http://a.example/v1",
                    "context_length": 8000, "api_key": "key-1", "timeout": 5,
                },
                "discord": {"prompts": {"123": "a.example and ${OTHER}"}},
            })
        );
        assert_eq!(config("", "").for_a_chat(None), json!({}));
        let chosen = config("model: small", "").for_a_chat(Some("large"));
        assert_eq!(chosen, json!({"model": {"default": "large"}}));
    }

    #[test]
    fn a_chat_stays_with_its_model_server() {
        let yaml = |url: &str, key: &str| {
            format!("model: {{provider: custom, default: m, base_url: '{url}', api_key: {key}}}")
        };
        let kept = |config: &Config, request: Value| {
            policy::policy(policy::Choices {
                chat: &"local-1".to_owned().into(),
                profile: &"/home".to_owned().into(),
                request: request.as_object().unwrap(),
                source: "cli",
                cwd: "/",
                config: config.for_a_chat(None),
            })
            .unwrap()
        };
        let old = config(&yaml("http://old/v1", "key-1"), "");
        let chat = kept(&old, json!({}));
        assert_eq!(old.route_of_chat(&chat), old.route(None));

        let new = config(&yaml("http://new/v1", "key-1"), "");
        let route = new.route_of_chat(&chat).unwrap();
        assert_eq!(
            (&*route.base_url, route.key.secret()),
            ("http://old/v1", "key-1")
        );
        let other_key = config(&yaml("http://old/v1", "key-2"), "");
        assert_eq!(other_key.route_of_chat(&chat), Err(RouteError::OtherKey));

        // A chat of Hermes can follow the settings of the profile.
        let follows = kept(&old, json!({"follow_profile_config": true}));
        assert_eq!(new.route_of_chat(&follows), new.route(None));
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
    fn the_idle_time_has_a_default_and_zero_turns_it_off() {
        let idle = |yaml| config(yaml, "").idle_exit();
        assert_eq!(idle(""), Some(DEFAULT_IDLE_EXIT));
        assert_eq!(
            idle("gateway: {unmanaged_idle_exit_seconds: 1.5}"),
            Some(Duration::from_millis(1500))
        );
        assert_eq!(idle("gateway: {unmanaged_idle_exit_seconds: 0}"), None);
    }

    #[test]
    fn no_error_or_debug_text_shows_a_key() {
        let mistake = parse_yaml::<File>("model:\n  api_key: secret-1\n  api_key2: [secret-1")
            .err()
            .unwrap();
        assert!(!mistake.contains("secret-1"), "{mistake}");
        let key = ApiKey("secret-1".to_owned());
        assert_eq!(format!("{key:?}"), "ApiKey(..)");
        assert_eq!(key.redact("bad key secret-1"), "bad key [key]");
    }
}
