//! The way of a message of a chat app: into the queue, through its turn, and back to the chat with the answer.

pub(super) mod arrive;
pub(super) mod burst;
pub(super) mod busy;
pub(super) mod context;
pub(super) mod deliver;
pub(super) mod marker;
pub(super) mod media;
pub(super) mod producer;
pub(super) mod run;

use serde::Serialize;
use serde_json::{Value, json};

use super::Step;
use crate::gateway::rules::live::Live;

/// A name of the module `gateway.session_ingress`. A test of Hermes can replace it.
fn own<'a>(any: &Live<'a>, name: &str) -> Live<'a> {
    any.other(&format!("gateway.session_ingress:{name}"))
}

/// A dictionary that the owner of the chats gets when it is needed the first time.
async fn registry<'a>(owner: &Live<'a>, name: &str) -> Step<Live<'a>> {
    if let Some(found) = owner.child(name).await? {
        return Ok(found);
    }
    owner.set(name, json!({})).await?;
    owner.part(name).await
}

/// Deletes the key when it still has exactly this value.
async fn delete_own(table: &Live<'_>, key: &Value, value: &Live<'_>) -> Step<()> {
    if let Some(now) = table.later("get", [key]).await?
        && now.same(value).await?
    {
        table.call::<()>("__delitem__", [key]).await?;
    }
    Ok(())
}

/// Sets a context variable of the module for this task, and gives back what [`reset`] needs.
async fn set<'a>(any: &Live<'a>, name: &str, value: impl Serialize) -> Step<Live<'a>> {
    own(any, name).part_of("set", [value]).await
}

async fn reset(any: &Live<'_>, name: &str, token: Live<'_>) -> Step<()> {
    own(any, name).call("reset", [token]).await
}
