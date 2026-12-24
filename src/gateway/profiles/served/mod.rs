//! The profiles that one gateway serves: which one a message belongs to, and what happens when somebody makes, changes
//! or removes a profile while the gateway runs.

pub(super) mod homes;
pub(super) mod hooks;
pub(super) mod identity;
pub(super) mod reconcile;
pub(super) mod serve;
pub(super) mod tasks;
pub(super) mod unserve;
pub(super) mod verbs;

use serde_json::{Value, json};

use super::http::{later, made, part_of, text_of};
use crate::gateway::rules::{
    Call, HermesError,
    live::Live,
    values::{Object, Truth, Tuple},
};

/// The home of a profile, or nothing when the gateway does not know the name.
pub(super) type Homes = serde_json::Map<String, Value>;

/// The profiles that the gateway serves now, with their homes.
pub(super) const SERVED: &str = "_served_profile_homes";
/// The state of the settings of each profile when its bots started.
pub(super) const SIGNATURES: &str = "_served_profile_signatures";
pub(super) const SIGNATURE: &str = "gateway.run_profile_reconcile:profile_serve_signature";
pub(super) const TO_THREAD: &str = "asyncio:to_thread";

/// The gateway.
pub(super) fn own(call: &Call) -> Live<'_> {
    Live::argument(call, "self")
}

/// Whether the error is one of a step that Hermes lets fail. An end of the program goes on.
pub(super) fn may_pass(error: &HermesError) -> bool {
    !error.is_cancel() || error.class_name() == "ConfigBackendUnavailable"
}

/// The work of a step that may fail. `line` writes the error to the log.
pub(super) async fn quiet<T: Default>(
    work: impl Future<Output = Result<T, HermesError>>,
    line: impl FnOnce(&HermesError),
) -> Result<T, HermesError> {
    match work.await {
        Err(error) if !error.is_cancel() => {
            line(&error);
            Ok(T::default())
        }
        done => done,
    }
}

/// The last steps happen also after an error, as with `finally` in Python. An error of them replaces the first one.
pub(super) async fn and_then_always<T>(
    work: impl Future<Output = Result<T, HermesError>>,
    end: impl Future<Output = Result<(), HermesError>>,
) -> Result<T, HermesError> {
    let done = work.await;
    end.await?;
    done
}

/// A field that says yes or no. An object without it says no.
pub(super) async fn is_set(object: &Live<'_>, field: &str) -> Result<bool, HermesError> {
    // Python answers, because only Python knows this for its own objects.
    let is_true = object.other("operator:truth");
    match is_true.call("", [part_of(object, field)]).await {
        Err(error) if error.is("builtins:AttributeError") => Ok(false),
        is_true => is_true,
    }
}

/// The answer of a method that says yes or no.
pub(super) async fn says(object: &Live<'_>, method: &str) -> Result<bool, HermesError> {
    let Truth(yes) = object.call(method, ()).await?;
    Ok(yes)
}

/// The dictionary in a field, or a new empty one if there is nothing in the field. The new one is not in the field.
pub(super) async fn dict_or_new<'a>(
    object: &Live<'a>,
    field: &str,
) -> Result<Live<'a>, HermesError> {
    if let Some(dict) = object.child(field).await?
        && dict.is_true().await?
    {
        return Ok(dict);
    }
    object.other("builtins:dict").part_of("", ()).await
}

/// The dictionary in a field. A new one comes into the field when there is none.
pub(super) async fn dict_in<'a>(object: &Live<'a>, field: &str) -> Result<Live<'a>, HermesError> {
    if let Some(dict) = object.child(field).await? {
        return Ok(dict);
    }
    let dict = object.other("builtins:dict").part_of("", ()).await?;
    object.set(field, &dict).await?;
    Ok(dict)
}

/// The profiles that the gateway serves. There are none before it is ready.
pub(super) async fn served_homes(own: &Live<'_>) -> Result<Homes, HermesError> {
    let homes: Option<Option<Homes>> = own.known_field(SERVED).await?;
    Ok(homes.flatten().unwrap_or_default())
}

/// The profile that started the gateway.
pub(super) async fn first_profile(own: &Live<'_>) -> Result<String, HermesError> {
    let name: Option<Option<String>> = own.known_field("_primary_profile_name").await?;
    let name = name.flatten().filter(|name| !name.is_empty());
    Ok(name.unwrap_or_else(|| "default".to_owned()))
}

/// `Path(home)`.
pub(super) fn path(home: impl serde::Serialize) -> Value {
    made("pathlib:Path", json!([home]))
}

/// A file or a folder in this folder.
pub(super) fn beside(home: &Value, name: &str) -> Value {
    made("operator:truediv", json!([path(home), name]))
}

/// The state of the settings of these homes, read in a worker thread. A slow disk must not stop the event loop.
pub(super) async fn signatures(call: &Call, homes: &[&Value]) -> Result<Vec<Value>, HermesError> {
    if homes.is_empty() {
        return Ok(Vec::new());
    }
    let read = made("builtins:map", json!([Object::name(SIGNATURE), homes]));
    Live::name(call, TO_THREAD)
        .call("", json!([Object::name("builtins:list"), read]))
        .await
}

/// All profiles of this computer that the gateway may serve, read in a worker thread.
pub(super) async fn installed(own: &Live<'_>, flags: Value) -> Result<Homes, HermesError> {
    let list = own.other("gateway.run_profile_reconcile:_profiles_to_serve_off_loop");
    let all: Vec<Tuple<(String, Value)>> = list.call_named("", (), flags).await?;
    Ok(all.into_iter().map(|profile| profile.items).collect())
}

/// The profile and its home, as Python has them in a list.
pub(super) fn pairs(homes: &Homes) -> Vec<Tuple<(&String, Value)>> {
    let pair = |(name, home)| Tuple {
        items: (name, path(home)),
    };
    homes.iter().map(pair).collect()
}

/// `asyncio.run_coroutine_threadsafe(function(args), loop)`.
pub(super) fn started_from_a_thread(
    function: &impl serde::Serialize,
    args: Value,
    event_loop: &Live<'_>,
) -> Value {
    let work = later(function, "__call__", args, json!({}));
    made(
        "asyncio:run_coroutine_threadsafe",
        json!([work, event_loop]),
    )
}

/// `<class>: <text>` of an error for a person.
pub(super) async fn shown(call: &Call, kind: &str, error: &HermesError) -> String {
    format!("{kind}: {}", text_of(call, error).await)
}

/// A method of the gateway, as an argument.
pub(super) fn method(name: &str) -> Value {
    part_of(Object::argument("self"), name)
}
