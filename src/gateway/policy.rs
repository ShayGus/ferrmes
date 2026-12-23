//! The settings that a chat keeps from its first moment, in the form that Hermes stores with the chat.
//!
//! This port uses only a few of them. The others are the defaults of Hermes, so that Hermes can go on with
//! a chat that this port made. The file never gets a key or a password: it gets only a check sum, by which
//! Hermes finds the same key again in the settings of the profile.

use reqwest::Url;
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{
    ids::{ProfileId, SessionId},
    python::json_dumps,
};

/// The groups of tools that a chat of the `hermes` command has.
const TOOLSETS: [&str; 17] = [
    "browser",
    "clarify",
    "code_execution",
    "computer_use",
    "connections",
    "cronjob",
    "delegation",
    "file",
    "image_gen",
    "memory",
    "session_search",
    "skills",
    "terminal",
    "todo",
    "tts",
    "vision",
    "web",
];
/// The settings of the terminal tool, with the values that Hermes uses without a setting.
const TERMINAL: [(&str, &str); 37] = [
    ("TERMINAL_DOCKER_IMAGE_PINNED", "0"),
    ("TERMINAL_SSH_HOST", ""),
    ("TERMINAL_SSH_USER", ""),
    ("TERMINAL_SSH_PORT", "22"),
    ("TERMINAL_SSH_KEY", ""),
    ("TERMINAL_DOCKER_ORPHAN_REAPER", "True"),
    ("TERMINAL_DOCKER_PERSIST_ACROSS_PROCESSES", "True"),
    ("TERMINAL_SANDBOX_DIR", ""),
    ("TERMINAL_LIFETIME_SECONDS", "300"),
    ("TERMINAL_DOCKER_SHARED_CONTAINER_KEY", ""),
    ("TERMINAL_HOME_MODE", "auto"),
    ("TERMINAL_ENV", "local"),
    ("TERMINAL_MODAL_MODE", "auto"),
    ("TERMINAL_DEGRADED_MODE", "warn"),
    ("TERMINAL_TEMP_DIR", ""),
    ("TERMINAL_TIMEOUT", "180"),
    ("TERMINAL_DOCKER_IMAGE", SANDBOX),
    ("TERMINAL_DOCKER_FORWARD_ENV", "[]"),
    ("TERMINAL_DOCKER_ENV", "{}"),
    ("TERMINAL_MODAL_IMAGE", SANDBOX),
    ("TERMINAL_DAYTONA_IMAGE", SANDBOX),
    ("TERMINAL_VERCEL_IMAGE", "vercel/sandbox/universal:latest"),
    ("TERMINAL_VERCEL_RUNTIME", ""),
    ("TERMINAL_CONTAINER_CPU", "1"),
    ("TERMINAL_CONTAINER_MEMORY", "5120"),
    ("TERMINAL_CONTAINER_DISK", "51200"),
    ("TERMINAL_CONTAINER_PERSISTENT", "True"),
    ("TERMINAL_DOCKER_VOLUMES", "[]"),
    ("TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE", "False"),
    ("TERMINAL_DOCKER_NETWORK", "True"),
    ("TERMINAL_DOCKER_EXTRA_ARGS", "[]"),
    ("TERMINAL_DOCKER_SHM_SIZE", "1g"),
    ("TERMINAL_DOCKER_RUN_AS_HOST_USER", "False"),
    ("TERMINAL_DOCKER_SNAP_COMPAT", "False"),
    ("TERMINAL_PERSISTENT_SHELL", "True"),
    ("TERMINAL_SSH_SYNC_FILES", "True"),
    ("TERMINAL_SSH_PASSTHROUGH_ENV", "True"),
];
/// Starts a text that says which secrets are in the settings of the profile.
const FROM_THE_PROFILE: &str = "profile-config-v1:";
const KEY_OF_THE_MODEL: [&str; 2] = ["model", "api_key"];
const SANDBOX: &str = "nousresearch/hermes-sandbox:desktop";

/// What a chat needs for its settings.
pub(super) struct Choices<'a> {
    pub(super) chat: &'a SessionId,
    pub(super) profile: &'a ProfileId,
    /// What the client asked for, without the name of the request.
    pub(super) request: &'a Map<String, Value>,
    pub(super) source: &'a str,
    pub(super) cwd: &'a str,
    /// The settings of the profile, with the model that the client chose.
    pub(super) config: Value,
}

/// Makes the settings that the chat keeps.
pub(super) fn policy(choices: Choices<'_>) -> serde_json::Result<Value> {
    let mut config = choices.config;
    let mut secrets = Vec::new();
    take_secrets(&mut config, &mut Vec::new(), &mut secrets);
    let mut terminal =
        Map::from_iter(TERMINAL.map(|(name, value)| (name.to_owned(), value.into())));
    terminal.insert("TERMINAL_CWD".to_owned(), choices.cwd.into());
    let mut policy = json!({
        "source": choices.source, "platform": "cli", "cwd": choices.cwd, "model": config["model"]["default"],
        "toolsets": TOOLSETS, "config_json": config.to_string(),
        "request_json": serde_json::to_string(choices.request)?,
        "terminal_json": Value::from(terminal).to_string(),
        "skills_prompt": null, "kanban_json": null, "safe_mode": false, "ignore_user_config": false,
    });
    let reference = if secrets.is_empty() {
        None
    } else {
        // Hermes makes the check sum from the settings as they are up to here.
        Some(format!(
            "{FROM_THE_PROFILE}{}",
            json_dumps(&json!({
                "home": choices.profile, "profile": choices.profile, "session": choices.chat,
                "policy": digest(&policy)?,
                "bound": secrets.iter().filter_map(|secret| secret.server(&config).transpose())
                    .collect::<Result<Vec<_>, _>>()?,
                "entries": secrets.iter().map(Secret::mark).collect::<Result<Vec<_>, _>>()?,
            }))?
        ))
    };
    policy["config_secret_ref"] = reference.into();
    policy["edit_approval_policy"] = "ask".into();
    policy["coding_posture"] = false.into();
    policy["client_env_remote"] = false.into();
    for name in [
        "credential_ref",
        "editor_mcp_json",
        "client_env_json",
        "client_env_rules_json",
    ] {
        policy[name] = Value::Null;
    }
    Ok(policy)
}

/// The settings that a chat keeps, with the key of its model server from the settings of the profile.
/// Returns `None` if that key is not the one of the start of the chat.
pub(super) fn settings(policy: &Value, profile: &Value) -> serde_json::Result<Option<Value>> {
    let mut settings: Value = serde_json::from_str(policy["config_json"].as_str().unwrap_or("{}"))?;
    let Some(reference) = policy["config_secret_ref"].as_str() else {
        return Ok(Some(settings));
    };
    let Some(reference) = reference.strip_prefix(FROM_THE_PROFILE) else {
        // The key was only in the memory of an older gateway.
        return Ok(None);
    };
    let reference: Value = serde_json::from_str(reference)?;
    let entries = reference["entries"].as_array().into_iter().flatten();
    // The other secrets are for tools, and this port has no tools.
    for mark in entries.filter(|mark| mark[0] == json!(KEY_OF_THE_MODEL)) {
        let secret = Secret {
            path: KEY_OF_THE_MODEL.map(Value::from).to_vec(),
            value: profile["model"]["api_key"].clone(),
        };
        if secret.mark()? != *mark {
            return Ok(None);
        }
        settings["model"]["api_key"] = secret.value;
    }
    Ok(Some(settings))
}

/// A key or a password from the settings of the profile.
struct Secret {
    /// The names and the numbers that lead to its place.
    path: Vec<Value>,
    value: Value,
}

impl Secret {
    /// The place of the secret, and a mark by which one can see that the secret changed.
    fn mark(&self) -> serde_json::Result<Value> {
        let text = match &self.value {
            Value::String(text) => text.clone(),
            other => json_dumps(other)?,
        };
        Ok(json!([
            self.path,
            format!("sha256:{}", &sha256(&text)[..16])
        ]))
    }

    /// The place of the secret, and a check sum of the server that it is for. Hermes gives a secret only to
    /// the same server. This port knows only the server of the model.
    fn server(&self, config: &Value) -> serde_json::Result<Option<Value>> {
        const NAMES: [&str; 7] = [
            "provider", "base_url", "api", "url", "command", "args", "api_mode",
        ];
        if self.path != KEY_OF_THE_MODEL {
            return Ok(None);
        }
        let model = &config["model"];
        let base_url = same_form(model["base_url"].as_str().unwrap_or_default());
        let mut server = Map::new();
        for name in NAMES {
            if let Some(value) = model.get(name) {
                server.insert(name.to_owned(), value.clone());
            }
        }
        if !base_url.is_empty() {
            server.insert("base_url".to_owned(), base_url.as_str().into());
        }
        let is_named = model["provider"] == "custom";
        let resolved = if is_named {
            ["custom", &base_url]
        } else {
            ["auto", ""]
        };
        server.insert("resolved".to_owned(), json!(resolved));
        Ok(Some(json!([
            self.path,
            digest(&json!([self.path, server]))?
        ])))
    }
}

/// Takes each key and each password out of the settings.
fn take_secrets(settings: &mut Value, path: &mut Vec<Value>, secrets: &mut Vec<Secret>) {
    let mut look = |name: Value, value: &mut Value| {
        let is_secret = name.as_str().is_some_and(is_secret);
        let is_empty = matches!(value, Value::Null | Value::Bool(false))
            || ["", "{}", "[]"].iter().any(|empty| value == empty)
            || value.as_f64() == Some(0.0)
            || value.as_array().is_some_and(Vec::is_empty)
            || value.as_object().is_some_and(Map::is_empty);
        path.push(name);
        if is_secret && !is_empty {
            secrets.push(Secret {
                path: path.clone(),
                value: value.take(),
            });
        } else {
            take_secrets(value, path, secrets);
        }
        path.pop();
    };
    match settings {
        Value::Object(fields) => {
            for (name, value) in fields {
                look(name.as_str().into(), value);
            }
        }
        Value::Array(items) => {
            for (place, value) in items.iter_mut().enumerate() {
                look(place.into(), value);
            }
        }
        _ => {}
    }
}

/// Whether a setting with this name can hold a secret. The names are those of Hermes, from
/// `agent/credential_persistence.py`, `hermes_cli/config.py` and `gateway/session_policy.py`
/// (MIT, see test-kit/HERMES-LICENSE).
fn is_secret(name: &str) -> bool {
    /// Each of these sections can hold a secret under any name.
    const SECTIONS: [&str; 7] = [
        "env",
        "headers",
        "extra_headers",
        "docker_env",
        "docker_extra_args",
        "terminal_docker_env",
        "terminal_docker_extra_args",
    ];
    const NAMES: [&str; 18] = [
        "key",
        "passwd",
        "bearer",
        "jwt",
        "access_token",
        "refresh_token",
        "agent_key",
        "api_key",
        "apikey",
        "authorization",
        "credential",
        "credentials",
        "password",
        "secret",
        "token",
        "tokens",
        "client_secret",
        "private_key",
    ];
    const ENDS: [&str; 4] = ["_key", "_token", "_secret", "_password"];
    const HARMLESS: [&str; 1] = ["agent_key_id"];
    let name = with_underscores(name);
    !HARMLESS.contains(&name.as_str())
        && (SECTIONS.contains(&name.as_str())
            || NAMES.contains(&name.as_str())
            || ENDS.iter().any(|end| name.ends_with(end)))
}

/// Writes `apiKey`, `api-key` and `api.key` as `api_key`.
fn with_underscores(name: &str) -> String {
    let mut text = String::with_capacity(name.len() + 4);
    let mut is_after_small = false;
    for letter in name.trim().chars() {
        if letter.is_ascii_uppercase() && is_after_small {
            text.push('_');
        }
        is_after_small = letter.is_ascii_lowercase() || letter.is_ascii_digit();
        text.extend(match letter {
            '-' | '.' => '_'.to_lowercase(),
            letter => letter.to_lowercase(),
        });
    }
    text
}

/// Writes an address in the one form that Hermes compares.
fn same_form(address: &str) -> String {
    let Ok(url) = Url::parse(address.trim()) else {
        return address.trim().to_owned();
    };
    let text = url.as_str();
    if url.query().is_some() {
        text.to_owned()
    } else {
        text.trim_end_matches('/').to_owned()
    }
}

fn digest(value: &impl Serialize) -> serde_json::Result<String> {
    json_dumps(value).map(|text| sha256(&text))
}

fn sha256(text: &str) -> String {
    base16ct::lower::encode_string(&Sha256::digest(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The check sums come from `gateway/session_policy_credentials.py` of Hermes with the same settings.
    #[test]
    fn hermes_finds_the_key_again_by_the_same_check_sums() {
        let key = Secret {
            path: KEY_OF_THE_MODEL.map(Value::from).to_vec(),
            value: "key-1".into(),
        };
        assert_eq!(
            key.mark().unwrap(),
            json!([KEY_OF_THE_MODEL, "sha256:be2974546978e373"])
        );
        for (model, sum) in [
            (
                json!({"provider": "custom", "base_url": "HTTP://LocalHost:80/v1/"}),
                "7a12586c2e905a93792293c08a44e15790948aa0a2e5bec1afd1543f486df3c7",
            ),
            (
                json!({"provider": "auto", "base_url": "https://API.x.ai/v1/"}),
                "1a87574ac9d1001010311bb8da47dbbf7e807b96704ab88a7c93da83ef737167",
            ),
            (
                json!({"base_url": "https://a.b/v1", "api_mode": "chat_completions"}),
                "289d29422c31bc08b189a407c04de33e46a77a0131bd55b1eac16f8f01b8660d",
            ),
        ] {
            let server = key.server(&json!({"model": model})).unwrap();
            assert_eq!(server, Some(json!([KEY_OF_THE_MODEL, sum])), "{model}");
        }
    }

    #[test]
    fn a_chat_keeps_no_secret_and_gets_only_the_same_key_again() {
        let chat = SessionId::from("local-1".to_owned());
        let profile = ProfileId::from("/home".to_owned());
        let model =
            json!({"provider": "custom", "base_url": "http://127.0.0.1:1/v1", "api_key": "key-1"});
        let config = json!({"model": model, "tools": {"apiKey": "key-2", "list": [{"env": {"A": "key-3"}}], "token": ""}});
        let kept = policy(Choices {
            chat: &chat,
            profile: &profile,
            request: &Map::new(),
            source: "cli",
            cwd: "/",
            config: config.clone(),
        })
        .unwrap();
        assert!(!kept.to_string().contains("key-"), "{kept}");
        let again = settings(&kept, &config).unwrap().unwrap();
        assert_eq!(again["model"], model);
        for other in [json!({"model": {"api_key": "key-4"}}), json!({})] {
            assert_eq!(settings(&kept, &other).unwrap(), None);
        }
    }
}
