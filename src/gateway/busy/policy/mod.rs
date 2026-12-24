//! The settings that a chat keeps from its start: the model, the tools, the folder, and the keys. They are the
//! `LocalSessionPolicy` of Hermes. A client that starts a chat can choose them, and a restart does not change them.

pub(super) mod create;
pub(super) mod keys;
pub(super) mod read;
pub(super) mod refresh;
pub(super) mod restore;
pub(super) mod route;
pub(super) mod secrets;
pub(super) mod tools;
pub(super) mod turn;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::{Map, Value, json};

use super::{Step, made, storage};
use crate::gateway::{
    python::{json_dumps, one_line, parse, str_of, strip},
    rules::{
        HermesError,
        live::Live,
        macros::for_python,
        values::{HermesPath, Plain, Record, Tuple, is_true},
    },
};

const REFUSED: &str = "persistence.core.errors:AuthorityRefusal";
const NONE: [Value; 0] = [];

/// The settings of a profile, or a part of them.
type Config = Map<String, Value>;

/// The way to a value in the settings. A step is a key, the number of a thing in a list, or nothing for a value of the
/// terminal.
type Path = Vec<Value>;

/// A dictionary that Hermes keeps as a text.
#[derive(Clone, Debug, PartialEq)]
struct JsonText {
    text: String,
    value: Config,
}

impl<'de> Deserialize<'de> for JsonText {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        match parse(&text) {
            Ok(Value::Object(value)) => Ok(Self { text, value }),
            _ => Err(D::Error::custom("this is no dictionary of JSON")),
        }
    }
}

impl Serialize for JsonText {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.text.serialize(to)
    }
}

impl JsonText {
    fn new(value: Config) -> Step<Self> {
        let text = json_dumps(&value).map_err(|_| for_python())?;
        Ok(Self { text, value })
    }

    /// The same with the keys in order.
    fn sorted(value: Config) -> Step<Self> {
        let sorted = crate::gateway::python::sorted(Value::Object(value.clone()));
        let text = json_dumps(&sorted).map_err(|_| for_python())?;
        Ok(Self { text, value })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "these are the fields of Hermes"
)]
struct Settings {
    source: String,
    platform: String,
    cwd: String,
    model: Option<String>,
    toolsets: Tuple<Vec<String>>,
    config_json: JsonText,
    /// What the client asked for at the start.
    request_json: JsonText,
    terminal_json: JsonText,
    credential_ref: Option<String>,
    config_secret_ref: Option<String>,
    editor_mcp_json: Option<String>,
    kanban_json: Option<String>,
    safe_mode: bool,
    ignore_user_config: bool,
    skills_prompt: Option<String>,
    coding_posture: bool,
    client_env_json: Option<String>,
    client_env_remote: bool,
    client_env_rules_json: Option<String>,
    edit_approval_policy: String,
}

type Policy = Record<Settings>;

const POLICY: &str = "gateway.session_policy:LocalSessionPolicy";

fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_policy:{name}"))
}

/// The name that a client gives at the start, and the kind of client that the agent sees.
const SURFACES: [(&str, &str); 6] = [
    ("cli", "cli"),
    ("tui", "tui"),
    ("gui", "desktop"),
    ("acp", "acp"),
    ("tool", "cli"),
    ("oneshot", "cli"),
];

fn surface(source: &str) -> Option<&'static str> {
    SURFACES
        .iter()
        .find(|(name, _)| *name == source)
        .map(|(_, surface)| *surface)
}

/// These chats go into the database under the name `local`.
fn is_stored_as_local(source: &str) -> bool {
    surface(source).is_some() && !["tool", "oneshot"].contains(&source)
}

/// The gateway refuses a wish or a stored chat. `field` and `detail` say which check it was.
fn refusal(reason: &str, field: Option<&str>, detail: Option<&str>) -> HermesError {
    let line = |text: Option<&str>, limit| {
        text.map(|text| one_line(text, limit))
            .filter(|text| !text.is_empty())
    };
    HermesError::new(REFUSED, reason)
        .with("reason", reason)
        .with("field", line(field, 80))
        .with("detail", line(detail, 160))
}

/// A wish of the client that the gateway cannot fulfil.
fn refuse<T>(field: &str, detail: impl AsRef<str>) -> Step<T> {
    Err(refusal(
        "invalid_params",
        Some(field),
        Some(detail.as_ref()),
    ))
}

/// The key of this chat is not there any more, so it cannot ask a model.
fn no_key(field: &str, detail: &str) -> HermesError {
    refusal("launch_credentials_unavailable", Some(field), Some(detail))
}

/// `str(value or '').strip()`.
fn said(value: Option<&Value>) -> String {
    value
        .filter(|value| is_true(value))
        .map_or_default(|value| strip(&str_of(value)).to_owned())
}

/// `config.get(name) or {}`, when it is a dictionary.
fn part<'a>(config: &'a Config, name: &str) -> Option<&'a Config> {
    config.get(name).and_then(Value::as_object)
}

/// `config.setdefault(name, {})`.
fn part_mut<'a>(config: &'a mut Config, name: &str) -> Step<&'a mut Config> {
    config
        .entry(name)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(for_python)
}

/// Takes a setting from `live`, also when it is not there any more.
fn follow(target: &mut Config, live: &Config, key: &str) {
    match live.get(key) {
        Some(value) => target.insert(key.to_owned(), value.clone()),
        None => target.shift_remove(key),
    };
}

/// The value at the end of a path, if there is one. It is `gateway.session_policy_credentials:_defined` of Hermes.
fn at<'a>(root: &'a Value, path: &[Value]) -> Option<&'a Value> {
    path.iter().try_fold(root, |value, step| match value {
        Value::Array(items) => items.get(usize::try_from(step.as_u64()?).ok()?),
        Value::Object(map) => map.get(step.as_str()?),
        _ => None,
    })
}

/// The settings without the empty parts. `model: name` means the same as `model: {default: name}`.
fn present(config: Config) -> Config {
    let mut config: Config = config
        .into_iter()
        .filter(|(_, value)| !value.is_null())
        .collect();
    if let Some(model) = config.get_mut("model")
        && let Some(name) = model.as_str()
    {
        *model = if strip(name).is_empty() {
            json!({})
        } else {
            json!({"default": name})
        };
    }
    config
}

/// Values of Python that must be plain JSON. Python does the work for other ones.
fn plain(value: Value) -> Step<Config> {
    match serde_json::from_value(value) {
        Ok(Plain(Value::Object(config))) => Ok(config),
        _ => Err(for_python()),
    }
}

/// The settings file of the profile of this `SessionAuthority`.
async fn settings_file(owner: &Live<'_>) -> Step<HermesPath> {
    let folder: HermesPath = storage(owner).await?.field("scope.profile_dir").await?;
    let path = folder.path.join("config.yaml");
    Ok(HermesPath { path })
}

/// The settings in a file, as the gateway reads them for a turn.
async fn read_settings(near: &Live<'_>, file: &HermesPath) -> Step<Config> {
    plain(
        near.function("gateway.run:_load_gateway_config", [file])
            .await?,
    )
}

/// The terminal settings of the profile that the gateway works for now.
fn own_terminal() -> Value {
    made(
        "terminal_backends.terminal_scope:build_profile_terminal_scope",
        &[made("hermes_constants:get_hermes_home", &NONE)],
    )
}

/// A field of the `SessionAuthority` that the first use makes.
async fn table<'a>(owner: &Live<'a>, name: &str, kind: &str) -> Step<Live<'a>> {
    match owner.child(name).await? {
        Some(table) => Ok(table),
        None => {
            owner
                .part_of("__dict__.setdefault", (name, made(kind, &NONE)))
                .await
        }
    }
}
