//! Configuration precedence from `gateway/config_env.py` and
//! `gateway/platforms/api_server.py`. See test-kit/HERMES-LICENSE.

use indexmap::IndexMap;
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};
use tracing::{error, warn};

use super::LOG;
use crate::{ConnectError, python};

const DEFAULT_PORT: i64 = 8642;
const DEFAULT_RUN_LIMIT: usize = 10;

#[derive(Clone)]
pub struct ApiServerSettings {
    pub(super) host: String,
    pub(super) port: i64,
    pub(super) origins: Vec<String>,
    pub(super) key: String,
    pub(super) profile: String,
    pub(super) model: String,
    pub(super) max_concurrent_runs: usize,
    enabled_by_env: bool,
    model_routes: IndexMap<String, ApiModelRoute>,
    takes_any_model: bool,
    shows_tools: bool,
    longest_saved_tool_output: usize,
}

/// The model behind a name of `model_routes`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct ApiModelRoute {
    pub model: String,
    pub provider: Option<String>,
    /// The key for the provider. It must not go to the log or to a caller.
    pub api_key: Option<String>,
    pub base_url: Option<String>,
}

fn model_routes(raw: Option<&Value>) -> IndexMap<String, ApiModelRoute> {
    let raw = match raw {
        Some(Value::Object(raw)) => raw,
        Some(other) if python::truth(other) => {
            warn!(target: LOG, "api_server model_routes ignored: expected a mapping, got {}", python::json_type(other));
            return IndexMap::new();
        }
        _ => return IndexMap::new(),
    };
    let mut routes = IndexMap::new();
    for (alias, config) in raw {
        let name = python::strip(alias);
        let Some(config) = config.as_object().filter(|_| !name.is_empty()) else {
            let shown = if name.is_empty() { alias } else { name };
            warn!(target: LOG, "api_server model_routes: dropping invalid route entry {}", python::str_repr(shown));
            continue;
        };
        let text = |key: &str| {
            let value = config.get(key).filter(|value| !value.is_null())?;
            let text = python::json_str(value);
            let text = python::strip(&text);
            (!text.is_empty()).then(|| text.to_owned())
        };
        let Some(model) = text("model") else {
            warn!(target: LOG, "api_server model_routes: route {} has no 'model'; dropping", python::str_repr(name));
            continue;
        };
        let route = ApiModelRoute {
            model,
            provider: text("provider"),
            api_key: text("api_key"),
            base_url: text("base_url"),
        };
        routes.insert(name.to_owned(), route);
    }
    routes
}

/// `_coerce_request_bool`: a yes or no as programs write it. Each other value is the default.
#[must_use]
pub fn api_bool(value: Option<&Value>, default: bool) -> bool {
    match value {
        Some(Value::Bool(value)) => *value,
        Some(Value::String(text)) => match python::strip(text).to_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        _ => default,
    }
}

impl ApiServerSettings {
    /// Read the extra platform settings and this profile's environment. The
    /// environment overlay runs only when the profile supplies a usable key.
    #[must_use]
    pub fn read(
        extra: &Map<String, Value>,
        variable: impl Fn(&str) -> Option<String>,
        launch_profile: &str,
    ) -> Self {
        let env_key = variable("API_SERVER_KEY").unwrap_or_default();
        let enabled_by_env = usable(&env_key);
        let string = |name: &str, env: &str, default: &str| {
            let value = variable(env);
            if enabled_by_env && value.as_ref().is_some_and(|s| !s.is_empty()) {
                return value.unwrap_or_default();
            }
            extra
                .get(name)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or(value)
                .unwrap_or_else(|| default.to_owned())
        };
        let key = if enabled_by_env {
            env_key
        } else {
            extra
                .get("key")
                .map_or(env_key, |v| v.as_str().unwrap_or_default().to_owned())
        };
        let env_port = variable("API_SERVER_PORT").and_then(|v| python::integer(&v));
        let port = if let (true, Some(port)) = (enabled_by_env, env_port) {
            port
        } else {
            match extra.get("port") {
                None | Some(Value::Null) => env_port,
                Some(port) => python::as_integer(port),
            }
            .unwrap_or(DEFAULT_PORT)
        };
        let raw = variable("API_SERVER_CORS_ORIGINS").unwrap_or_default();
        let from_env = parts(&raw);
        let origins = match extra.get("cors_origins") {
            Some(value) if !enabled_by_env || from_env.is_empty() => origins(value),
            _ => from_env,
        };
        let profile = launch_profile.to_lowercase();
        let model = string("model_name", "API_SERVER_MODEL_NAME", "");
        let model = match (python::strip(&model), profile.as_str()) {
            ("", "default" | "custom" | "") => "hermes-agent".to_owned(),
            ("", _) => profile.clone(),
            (value, _) => value.to_owned(),
        };
        Self {
            host: string("host", "API_SERVER_HOST", "127.0.0.1"),
            port,
            key,
            origins,
            model,
            profile,
            max_concurrent_runs: DEFAULT_RUN_LIMIT,
            enabled_by_env,
            model_routes: model_routes(extra.get("model_routes")),
            takes_any_model: api_bool(extra.get("direct_model_requests"), false),
            shows_tools: api_bool(extra.get("tool_progress_events"), true),
            longest_saved_tool_output: 0,
        }
    }

    /// The name of the callers that share their runs: those with the key of this profile. It says nothing about the key
    /// (`_run_idempotency_scope`). `prefix` is the profile of the path, if the path names one.
    #[must_use]
    pub fn caller_scope(&self, prefix: Option<&str>) -> String {
        let profile = prefix.filter(|name| !name.is_empty()).unwrap_or("default");
        let key = match &*self.key {
            "" => "unauthenticated-test-listener",
            key => key,
        };
        let digest = Sha256::digest(format!("{profile}\0{key}"));
        base16ct::lower::encode_string(&digest)
    }

    /// Read the cap from the whole profile, independently of the platform's
    /// extras. Missing and malformed settings use ten. Zero disables it.
    #[must_use]
    pub fn with_gateway_config(mut self, config: &Value) -> Self {
        let number = |name: &str| {
            python::as_integer(&config["gateway"]["api_server"][name])
                .map(|number| usize::try_from(number.max(0)).unwrap_or(usize::MAX))
        };
        self.max_concurrent_runs = number("max_concurrent_runs").unwrap_or(DEFAULT_RUN_LIMIT);
        self.longest_saved_tool_output =
            number("history_tool_output_max_chars").unwrap_or_default();
        self
    }

    /// The explicit enable flag wins. A secondary profile's own key grants
    /// access to its mirror on the primary listener without starting a server.
    #[must_use]
    pub fn enabled(&self, configured: Option<bool>, secondary: bool) -> bool {
        configured.unwrap_or(self.enabled_by_env && !secondary)
    }

    /// The name of the server as a model.
    #[must_use]
    pub fn model(&self) -> &str {
        &self.model
    }

    #[must_use]
    pub fn max_concurrent_runs(&self) -> usize {
        self.max_concurrent_runs
    }

    /// The models that the settings give a name of their own.
    #[must_use]
    pub fn model_routes(&self) -> &IndexMap<String, ApiModelRoute> {
        &self.model_routes
    }

    /// A request without a provider can name any model. Else such a name has no effect.
    #[must_use]
    pub fn takes_any_model(&self) -> bool {
        self.takes_any_model
    }

    /// A stream of chat completions has the steps of the tools.
    #[must_use]
    pub fn shows_tools(&self) -> bool {
        self.shows_tools
    }

    /// The most characters of a tool result in the saved history of a response. Zero is no limit.
    #[must_use]
    pub fn longest_saved_tool_output(&self) -> usize {
        self.longest_saved_tool_output
    }

    /// Whether the settings have a key that the server can start with.
    #[must_use]
    pub fn has_usable_key(&self) -> bool {
        usable(&self.key)
    }

    #[must_use]
    pub fn has_key(&self) -> bool {
        !self.key.is_empty()
    }

    /// Whether the settings name a page whose programs may call from a browser.
    #[must_use]
    pub fn lets_browsers_in(&self) -> bool {
        !self.origins.is_empty()
    }

    pub(super) fn check(&self) -> Result<(), ConnectError> {
        if usable(&self.key) {
            return Ok(());
        }
        let host = &self.host;
        if self.key.is_empty() {
            error!(target: LOG, "[Api_Server] Refusing to start: API_SERVER_KEY is required for the API server, including loopback-only binds on {host}.");
        } else {
            error!(target: LOG, "[Api_Server] Refusing to start: API_SERVER_KEY is a placeholder or too short (<16 chars). This endpoint dispatches terminal-capable agent work — a guessable key is remote code execution. Generate a strong secret (e.g. `openssl rand -hex 32`) and set API_SERVER_KEY before starting the API server on {host}.");
        }
        Err(ConnectError::Fatal {
            code: "api_server_key_invalid",
            text: "API_SERVER_KEY was rejected by the startup guard (missing, placeholder/too short, or strength unverifiable — see the error logged above). Generate a strong secret (e.g. `openssl rand -hex 32`), set API_SERVER_KEY, then `/platforms resume api_server`.".to_owned(),
            is_retryable: false,
        })
    }
}

fn parts(text: &str) -> Vec<String> {
    text.split(',')
        .map(python::strip)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn origins(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => parts(text),
        Value::Array(items) => items
            .iter()
            .map(|v| python::strip(&python::json_str(v)).to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        Value::Null | Value::Bool(false) => Vec::new(),
        other if other.as_f64() == Some(0.0) => Vec::new(),
        other => vec![python::json_str(other)],
    }
}

/// Whether a key of the server is long enough and no placeholder (`has_usable_secret`). The literal
/// placeholders in `hermes_cli/auth.py` all have fewer than 16 characters. The shapes can be much longer.
#[must_use]
pub fn usable(key: &str) -> bool {
    let cleaned = python::strip(key);
    if cleaned.chars().count() < 16 {
        return false;
    }
    let lower = cleaned.to_lowercase();
    if lower.starts_with("your_") && lower.ends_with("_here") {
        return false;
    }
    if ["sk-", "ghp_", "hf_"].iter().any(|prefix| {
        lower
            .strip_prefix(prefix)
            .is_some_and(|tail| !tail.is_empty() && tail.chars().all(|c| c == 'x'))
    }) {
        return false;
    }
    let mut stripped = lower
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .peekable();
    stripped.peek().is_none() || stripped.any(|c| c != 'x')
}
