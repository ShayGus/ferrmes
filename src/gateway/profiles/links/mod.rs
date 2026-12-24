//! The link of each bot to its app: how it starts, fails, comes back and ends.

pub(super) mod backoff;
pub(super) mod boot;
pub(super) mod claims;
pub(super) mod fatal;
pub(super) mod handoff;
pub(super) mod heal;
pub(super) mod limits;
pub(super) mod make;
pub(super) mod refusals;
pub(super) mod retry;
pub(super) mod scopes;
pub(super) mod supervise;
pub(super) mod watch;
pub(super) mod waves;
pub(super) mod wire;

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{DeserializeOwned, Error as _},
};
use serde_json::{Value, json};

use super::{
    bots::{get, name_of},
    http::ask,
    served::{is_set, own},
};
use crate::gateway::{
    python::{is_true, str_of},
    rules::{Call, HermesError, live::Live, values::Truth},
};

/// A name of the module that has the link of each bot.
macro_rules! module {
    ($name:literal) => {
        concat!("gateway.run_adapters:", $name)
    };
}
/// A method of the gateway in that module.
macro_rules! gateway {
    ($name:literal) => {
        concat!("gateway.run_adapters:GatewayAdapterLifecycleMixin.", $name)
    };
}
/// A name of the module that brings back the bots of the other profiles.
macro_rules! recovery {
    ($name:literal) => {
        concat!("gateway.run_adapters_recovery:", $name)
    };
}
/// A method of the gateway in that module.
macro_rules! healer {
    ($name:literal) => {
        concat!(
            "gateway.run_adapters_recovery:GatewaySecondaryReconnectMixin.",
            $name
        )
    };
}
use {gateway, healer, module, recovery};

/// The bots of the first profile that have a connection.
const BOTS: &str = "adapters";
/// The bots of the first profile that wait for their next try.
const WAITING: &str = "_failed_platforms";
/// The bots of the other profiles that have a connection.
const OTHERS: &str = "_profile_adapters";
/// The tasks that bring back the bots of the other profiles.
const HEALERS: &str = "_profile_failed_platforms";
/// The tokens and ports that belong to a bot without a connection.
const HELD: &str = "_secondary_held_claims";
/// The same for a bot whose profile the gateway does not serve any more.
const ENDING: &str = "_teardown_held_claims";
const REGISTRY: &str = "gateway.platform_registry:platform_registry";
const STATUS: &str = "_update_platform_runtime_status";
const HOME_SCOPE: &str = "gateway.run:_profile_runtime_scope";
/// The clock of the module. A test puts its own one there.
const CLOCK: &str = module!("time.monotonic");
const CANCELLED: &str = "asyncio.exceptions:CancelledError";

/// Waits for an object of Python that works in the background, as `await object`.
async fn wait_for<T: DeserializeOwned>(
    call: &Call,
    object: impl Serialize,
) -> Result<T, HermesError> {
    ask(call, "operator:getitem", json!([[object], 0])).await
}

/// Whether a dictionary or a set in a field has this key. An object without the field has no keys.
async fn has(object: &Live<'_>, field: &str, key: impl Serialize) -> Result<bool, HermesError> {
    match object.child(field).await? {
        Some(dict) => Ok(dict.call::<Truth>("__contains__", [key]).await?.0),
        None => Ok(false),
    }
}

/// What a dictionary in a field has for a profile and an app.
async fn of_app<'a>(
    own: &Live<'a>,
    field: &str,
    profile: &str,
    app: &Value,
) -> Result<Option<Live<'a>>, HermesError> {
    match super::bots::of_profile(own, field, profile).await? {
        Some(apps) => get(&apps, app).await,
        None => Ok(None),
    }
}

/// Whether the gateway stops now.
async fn is_ending(own: &Live<'_>) -> Result<bool, HermesError> {
    match own.child("_shutdown_event").await? {
        Some(event) => super::served::says(&event, "is_set").await,
        None => Ok(false),
    }
}

async fn is_running(own: &Live<'_>) -> Result<bool, HermesError> {
    is_set(own, "_running").await
}

/// A time limit in seconds. A person can also set `inf` for no limit, and JSON has no number for that.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Seconds(f64);

impl<'de> Deserialize<'de> for Seconds {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let given = Value::deserialize(from)?;
        let limitless = || given["$float"].as_str()?.parse().ok();
        given
            .as_f64()
            .or_else(limitless)
            .map(Self)
            .ok_or_else(|| D::Error::custom("this is no time in seconds"))
    }
}

impl Serialize for Seconds {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        if self.0.is_finite() {
            return to.serialize_f64(self.0);
        }
        json!({"$float": self.0.to_string()}).serialize(to)
    }
}

/// The set in a field. A new one comes into the field when there is none.
async fn set_in<'a>(object: &Live<'a>, field: &str) -> Result<Live<'a>, HermesError> {
    if let Some(set) = object.child(field).await? {
        return Ok(set);
    }
    let set = object.other("builtins:set").part_of("", ()).await?;
    object.set(field, &set).await?;
    Ok(set)
}

/// Writes the state of a bot, for `hermes status`. The key is the app, or the profile and the app.
async fn status(own: &Live<'_>, key: impl Serialize, state: Value) -> Result<(), HermesError> {
    own.call_named::<Value>(STATUS, [key], state).await?;
    Ok(())
}

/// `value or text` for a person or for the log.
fn or_else(value: &Value, text: &str) -> String {
    if is_true(value) {
        str_of(value)
    } else {
        text.to_owned()
    }
}

/// The app of a call.
fn app_of(call: &Call) -> Value {
    call.get("platform").unwrap_or_default()
}

/// The profile of a call.
fn profile_of(call: &Call) -> String {
    call.get("profile_name").unwrap_or_default()
}

/// What went wrong with a bot, as the bot says it.
struct Fault {
    code: Value,
    text: Value,
    may_heal: bool,
}

impl Fault {
    async fn of(bot: &Live<'_>) -> Result<Self, HermesError> {
        let Truth(may_heal) = bot.field("fatal_error_retryable").await?;
        Ok(Self {
            code: bot.field("fatal_error_code").await?,
            text: bot.field("fatal_error_message").await?,
            may_heal,
        })
    }
}

/// The keys and the values of a dictionary of Python.
fn entries(dict: &Value) -> Vec<(Value, Value)> {
    if let Some(pairs) = dict["$map"].as_array() {
        let pair = |pair: &Value| (pair[0].clone(), pair[1].clone());
        return pairs.iter().map(pair).collect();
    }
    let pairs = dict.as_object().into_iter().flatten();
    pairs
        .map(|(key, value)| (json!(key), value.clone()))
        .collect()
}

/// The dictionary in a field, read in one step. An object without the field has an empty one.
async fn read(object: &Live<'_>, field: &str) -> Result<Vec<(Value, Value)>, HermesError> {
    let dict: Option<Value> = object.known_field(field).await?;
    Ok(entries(&dict.unwrap_or_default()))
}
