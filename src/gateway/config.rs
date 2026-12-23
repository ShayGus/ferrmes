//! Reads the settings of the gateway from `config.yaml` and `.env`. The agent reads its own settings.

use std::{
    collections::HashMap,
    env, io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;
use serde_json::Value;

const DEFAULT_IDLE_EXIT: Duration = Duration::from_mins(10);
const DEFAULT_RESTART_WARNING: Duration = Duration::from_mins(30);

#[derive(Debug, thiserror::Error)]
pub(crate) enum ConfigError {
    #[error("cannot read {path}", path = .path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("{path} has a mistake: {reason}", path = .path.display())]
    Invalid { path: PathBuf, reason: String },
}

/// The settings from `config.yaml` and `.env`.
#[derive(Default)]
pub(super) struct Config {
    sections: Sections,
    env: Environment,
}

// A mistake in one of these does not stop the gateway. It uses the default, as Hermes does.

#[derive(Default, Deserialize)]
#[serde(default)]
struct Sections {
    agent: Option<AgentSection>,
    gateway: Option<GatewaySection>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AgentSection {
    restart_drain_timeout: Option<Value>,
    restart_after_turn_timeout: Option<Value>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct GatewaySection {
    unmanaged_idle_exit_seconds: Option<Value>,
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
        Ok(Self {
            sections: parse_yaml(yaml)?,
            env: Environment::parse(env),
        })
    }

    /// How long a gateway that a client started stays without work. `None` means that it stays.
    pub(super) fn idle_exit(&self) -> Option<Duration> {
        let name = "gateway.unmanaged_idle_exit_seconds";
        let setting = self.sections.gateway.as_ref();
        let setting = setting.and_then(|section| section.unmanaged_idle_exit_seconds.as_ref());
        time(name, setting, DEFAULT_IDLE_EXIT).filter(|time| !time.is_zero())
    }

    /// How long the running turns can go on after the gateway began to stop. `None` is without end.
    pub(super) fn drain_time(&self) -> Option<Duration> {
        let name = "agent.restart_drain_timeout";
        let setting = self
            .variable("HERMES_RESTART_DRAIN_TIMEOUT")
            .or_else(|| self.sections.agent.as_ref()?.restart_drain_timeout.clone());
        time(name, setting.as_ref(), Duration::ZERO)
    }

    /// How often the log says what holds a restart. `None` means never.
    pub(super) fn restart_warning(&self) -> Option<Duration> {
        let name = "agent.restart_after_turn_timeout";
        let setting = self
            .variable("HERMES_RESTART_AFTER_TURN_TIMEOUT")
            .or_else(|| {
                self.sections
                    .agent
                    .as_ref()?
                    .restart_after_turn_timeout
                    .clone()
            });
        time(name, setting.as_ref(), DEFAULT_RESTART_WARNING)
    }

    fn variable(&self, name: &str) -> Option<Value> {
        self.env.get(name).map(Value::String)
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

fn parse_yaml(text: &str) -> Result<Sections, String> {
    // The reason must not show the lines of the file, because one of them can hold a key.
    let options = serde_saphyr::options! {
        with_snippet: false,
        duplicate_keys: serde_saphyr::DuplicateKeyPolicy::LastWins,
    };
    let file: Option<Sections> =
        serde_saphyr::from_str_with_options(text, options).map_err(|error| error.to_string())?;
    Ok(file.unwrap_or_default())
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_idle_time_has_a_default_and_zero_turns_it_off() {
        let idle = |yaml| Config::parse(yaml, "").unwrap().idle_exit();
        assert_eq!(idle(""), Some(DEFAULT_IDLE_EXIT));
        assert_eq!(idle("gateway:"), Some(DEFAULT_IDLE_EXIT));
        assert_eq!(
            idle("gateway: {unmanaged_idle_exit_seconds: 1.5}"),
            Some(Duration::from_millis(1500))
        );
        assert_eq!(idle("gateway: {unmanaged_idle_exit_seconds: 0}"), None);
    }

    #[test]
    fn no_error_shows_a_key() {
        let mistake = parse_yaml("model:\n  api_key: secret-1\n  api_key2: [secret-1")
            .err()
            .unwrap();
        assert!(!mistake.contains("secret-1"), "{mistake}");
    }
}
