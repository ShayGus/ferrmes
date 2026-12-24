//! A turn can run in a program of its own. The gateway starts it, reads what it says, and stops it. Such a program can
//! also live longer than the gateway: then the next gateway takes it over.

use serde_json::Value;

use crate::gateway::{
    access::ask::{Done, must},
    rules::live::Live,
};

pub(super) mod held;
pub(super) mod launch;
pub(super) mod log;
pub(super) mod lost;
pub(super) mod pump;
pub(super) mod spared;
pub(super) mod turns;
pub(super) mod usage;

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "accepted",
    "actor",
    "admission",
    "authority",
    "connection",
    "error",
    "holds",
    "key",
    "live",
    "pending",
    "persistence",
    "policy",
    "process",
    "recording",
    "record",
    "ref",
    "row",
    "rows",
    "scope",
    "scrub",
    "store",
    "task",
    "worker",
    "worker_class",
];

/// `dictionary[key]`, as an object.
async fn at<'a>(of: &Live<'a>, key: &str) -> Done<Live<'a>> {
    of.part_of("__getitem__", [key]).await
}

/// `dictionary[key]`.
async fn value_at<T: serde::de::DeserializeOwned>(of: &Live<'_>, key: &str) -> Done<T> {
    of.call("__getitem__", [key]).await
}

/// `getattr(object, name, {}).get(key)`.
async fn found_in(of: &Live<'_>, name: &str, key: impl serde::Serialize) -> Done<Value> {
    match of.child(name).await? {
        Some(all) => all.call("get", [key]).await,
        None => Ok(Value::Null),
    }
}

/// The id of the chat in a `SessionRef`.
async fn chat_of(reference: &Live<'_>) -> Done<Value> {
    reference.field("session_id").await
}

/// What the gateway knows about an open chat.
async fn open_chat<'a>(owner: &Live<'a>, chat: &Value) -> Done<Live<'a>> {
    owner.part_of("sessions.__getitem__", [chat]).await
}

/// The dictionary in a field of the authority. The first one that needs it makes it.
async fn kept<'a>(owner: &Live<'a>, name: &str) -> Done<Live<'a>> {
    if let Some(found) = owner.child(name).await? {
        return Ok(found);
    }
    owner.set(name, serde_json::json!({})).await?;
    must(owner.child(name).await?)
}
