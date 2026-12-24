//! The list of bots, and the group chats of a profile.

pub(super) mod control;
pub(super) mod disk;
pub(super) mod envelope;
pub(super) mod peers;
pub(super) mod room;
pub(super) mod roster;

use serde_json::Value;

use crate::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::refusal,
    rules::{HermesError, live::Live},
};

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "actor",
    "attached",
    "authority",
    "catalog",
    "client",
    "connection",
    "reader",
    "service",
    "sibling",
    "siblings",
    "store",
];

/// The storage of the profile, which can also be closed.
async fn store_of<'a>(owner: &Live<'a>) -> Done<Live<'a>> {
    let find = "gateway.session_persistence:authority_persistence";
    let store = owner.made_by(find, [owner]).await?;
    store.ok_or_else(|| {
        let class = "persistence.core.errors:StoreUnavailable";
        HermesError::new(class, "the authority has no storage interface handle")
    })
}

/// Whether a dictionary has only these keys.
fn knows_only(values: &Dictionary, keys: &[&str]) -> bool {
    let is_known = |key: &Value| key.as_str().is_some_and(|key| keys.contains(&key));
    values.0.iter().all(|(key, _)| is_known(key))
}

/// The gateway has no part that runs the turns of group chats now.
fn no_driver() -> HermesError {
    refusal("runtime_coordination_required")
}
