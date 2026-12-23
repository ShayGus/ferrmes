//! Reads the settings that this part of the gateway uses from `config.yaml` and `.env`.

use std::{
    collections::HashMap,
    env, fmt, io,
    num::NonZeroU32,
    path::{Path, PathBuf},
    time::Duration,
};

use reqwest::Url;
use serde::Deserialize;

const DEFAULT_IDLE_EXIT: Duration = Duration::from_mins(10);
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
}

/// The settings from `config.yaml` and `.env`.
pub(super) struct Config {
    file: File,
    env: Environment,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct File {
    model: Option<Model>,
    agent: Option<Agent>,
    gateway: Option<GatewaySection>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Model {
    Name(String),
    Details(Box<ModelDetails>),
}

#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct ModelDetails {
    default: Option<String>,
    model: Option<String>,
    provider: Option<String>,
    base_url: Option<String>,
    api_key: Option<String>,
    #[serde(alias = "api_key_env")]
    key_env: Option<String>,
    api_mode: Option<String>,
    context_length: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Agent {
    api_max_retries: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct GatewaySection {
    unmanaged_idle_exit_seconds: Option<f64>,
}

/// Where a chat sends its messages. It does not change during the chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Route {
    pub(super) provider: String,
    pub(super) model: String,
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

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(..)")
    }
}

impl Config {
    /// Reads the files. A file that does not exist is the same as an empty file.
    pub(super) async fn read(home: &Path) -> Result<Self, ConfigError> {
        let path = home.join("config.yaml");
        let file = match read_if_present(&path).await? {
            Some(text) => {
                parse_yaml(&text).map_err(|reason| ConfigError::Invalid { path, reason })?
            }
            None => File::default(),
        };
        let path = home.join(".env");
        let env = Environment::parse(&read_if_present(&path).await?.unwrap_or_default());
        Ok(Self { file, env })
    }

    /// How long a gateway that a client started stays without work. `None` means that it stays.
    pub(super) fn idle_exit(&self) -> Option<Duration> {
        let section = self.file.gateway.as_ref();
        match section.and_then(|section| section.unmanaged_idle_exit_seconds) {
            None => Some(DEFAULT_IDLE_EXIT),
            Some(seconds) if seconds > 0.0 => Duration::try_from_secs_f64(seconds).ok(),
            Some(_) => None,
        }
    }

    /// Finds the model server for a new chat. `model` is the choice of the client, if it made one.
    pub(super) fn route(&self, model: Option<&str>) -> Result<Route, RouteError> {
        let details = match &self.file.model {
            None => ModelDetails::default(),
            Some(Model::Name(name)) => ModelDetails {
                default: Some(name.clone()),
                ..ModelDetails::default()
            },
            Some(Model::Details(details)) => details.as_ref().clone(),
        };
        let setting = |value: &Option<String>| {
            value
                .as_deref()
                .map(|value| self.env.expand(value).trim().to_owned())
                .filter(|value| !value.is_empty())
        };
        let model = model
            .map(str::to_owned)
            .or_else(|| setting(&details.default))
            .or_else(|| setting(&details.model))
            .ok_or(RouteError::NoModel)?;
        let provider = setting(&details.provider).unwrap_or_else(|| "auto".to_owned());
        let ("custom" | "auto", Some(base_url)) = (provider.as_str(), setting(&details.base_url))
        else {
            return Err(RouteError::Provider(provider));
        };
        if let Some(mode) = setting(&details.api_mode).filter(|mode| mode != "chat_completions") {
            return Err(RouteError::ApiMode(mode));
        }
        let url =
            chat_completions(&base_url).ok_or_else(|| RouteError::BaseUrl(base_url.clone()))?;
        let key = setting(&details.api_key)
            .filter(|key| !key.contains("${"))
            .or_else(|| self.env.get(&setting(&details.key_env)?))
            .or_else(|| self.env.key_for(&url, &base_url))
            .unwrap_or_else(|| NO_KEY.to_owned());
        let attempts = self
            .file
            .agent
            .as_ref()
            .and_then(|agent| agent.api_max_retries);
        Ok(Route {
            provider: "custom".to_owned(),
            model,
            url,
            key: ApiKey(key),
            context_length: details.context_length,
            attempts: attempts.map_or(DEFAULT_ATTEMPTS, |count| {
                NonZeroU32::new(count).unwrap_or(NonZeroU32::MIN)
            }),
        })
    }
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

fn parse_yaml(text: &str) -> Result<File, String> {
    // The reason must not show the lines of the file, because one of them can hold a key.
    let options = serde_saphyr::options! {
        with_snippet: false,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::LastWins,
    };
    let file: Option<File> =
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

    /// A key that belongs to the host of the address. A key never goes to another host.
    fn key_for(&self, url: &Url, base_url: &str) -> Option<String> {
        let is_host = |domain: &str| {
            url.host_str()
                .and_then(|host| host.strip_suffix(domain))
                .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        };
        let own_server = self
            .get("OPENAI_BASE_URL")
            .is_some_and(|own| own.trim_end_matches('/') == base_url.trim_end_matches('/'));
        if is_host("openai.com") || is_host("openai.azure.com") || own_server {
            self.get("OPENAI_API_KEY")
        } else if is_host("openrouter.ai") {
            self.get("OPENROUTER_API_KEY")
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(yaml: &str, env: &str) -> Config {
        Config {
            file: parse_yaml(yaml).unwrap(),
            env: Environment::parse(env),
        }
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
        let mistake = parse_yaml("model:\n  api_key: secret-1\n  api_key2: [secret-1")
            .err()
            .unwrap();
        assert!(!mistake.contains("secret-1"), "{mistake}");
        let key = ApiKey("secret-1".to_owned());
        assert_eq!(format!("{key:?}"), "ApiKey(..)");
        assert_eq!(key.redact("bad key secret-1"), "bad key [key]");
    }
}
