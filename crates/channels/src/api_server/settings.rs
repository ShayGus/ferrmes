//! Configuration precedence from `gateway/config_env.py` and
//! `gateway/platforms/api_server.py`. See test-kit/HERMES-LICENSE.

use serde_json::{Map, Value};
use tracing::error;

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
        }
    }

    /// Read the cap from the whole profile, independently of the platform's
    /// extras. Missing and malformed settings use ten. Zero disables it.
    #[must_use]
    pub fn with_gateway_config(mut self, config: &Value) -> Self {
        self.max_concurrent_runs =
            python::as_integer(&config["gateway"]["api_server"]["max_concurrent_runs"])
                .map_or(DEFAULT_RUN_LIMIT, |limit| {
                    usize::try_from(limit.max(0)).unwrap_or(usize::MAX)
                });
        self
    }

    /// The explicit enable flag wins. A secondary profile's own key grants
    /// access to its mirror on the primary listener without starting a server.
    #[must_use]
    pub fn enabled(&self, configured: Option<bool>, secondary: bool) -> bool {
        configured.unwrap_or(self.enabled_by_env && !secondary)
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

/// The literal placeholders in `hermes_cli/auth.py` all have fewer than
/// 16 characters. The shapes can be much longer.
pub(super) fn usable(key: &str) -> bool {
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
