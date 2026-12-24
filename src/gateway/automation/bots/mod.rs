//! Messages between bots: each profile has one chat for them, and a file for each message that says what became of it.

pub(super) mod cancel;
pub(super) mod chat;
pub(super) mod door;
pub(super) mod forward;
pub(super) mod mailbox;
pub(super) mod outcome;
pub(super) mod recover;
pub(super) mod relay;
pub(super) mod retry;
pub(super) mod shape;
pub(super) mod waits;

use serde_json::Value;

use crate::gateway::{
    access::{
        ask::{Done, is_a, must},
        dictionary::Dictionary,
    },
    automation::tools::REFUSAL,
    rules::{HermesError, live::Live},
};

/// These arguments stay in Python.
const KEPT: &[&str] = &[
    "actor",
    "authority",
    "client",
    "config",
    "connection",
    "entry",
    "exc",
    "future",
    "holder",
    "live",
    "operation",
    "own_profile",
    "persistence",
    "pins",
    "policy",
    "ref",
    "row",
    "rule",
    "runner",
    "source",
    "store",
    "task",
];

/// The title of the one chat for bots.
const TITLE: &str = "Bot Chat";
/// Another program writes in the chat now, so nobody took the message. Hermes knows it as `HELD_NOT_SENT`.
const HELD: &str = "runtime_coordination_required";
/// A reason that nobody knows more about. Hermes knows it as `UNKNOWN`.
const UNKNOWN: &str = "unknown";

/// Whether a text is the id of a delivery: 32 to 64 signs of a hexadecimal number.
fn is_delivery_id(id: &str) -> bool {
    let is_sign = |sign: u8| matches!(sign, b'0'..=b'9' | b'a'..=b'f');
    (32..=64).contains(&id.len()) && id.bytes().all(is_sign)
}

/// Whether the message still waits or its turn runs now.
fn is_open(record: &Dictionary) -> bool {
    let status = record.value("status");
    status == "queued" || status == "claimed"
}

/// The reason of an `AuthorityRefusal`. Another error has none.
pub(super) async fn reason_of(near: &Live<'_>, error: &HermesError) -> Done<Option<String>> {
    if !is_a(near, error, &[REFUSAL]).await? {
        return Ok(None);
    }
    let reason = error.field("reason").as_str();
    Ok(Some(reason.unwrap_or_default().to_owned()))
}

/// An object in a field of the authority. The first one that needs it makes it.
async fn kept<'a>(owner: &Live<'a>, name: &str, empty: Value) -> Done<Live<'a>> {
    if let Some(found) = owner.child(name).await? {
        return Ok(found);
    }
    owner.set(name, empty).await?;
    must(owner.child(name).await?)
}

#[cfg(test)]
mod tests {
    use super::is_delivery_id;

    #[test]
    fn the_id_of_a_delivery_has_only_small_signs() {
        assert!(is_delivery_id(&"0a".repeat(16)));
        assert!(!is_delivery_id(&"0A".repeat(16)));
        assert!(!is_delivery_id(&"0a".repeat(15)));
        assert!(!is_delivery_id(&"0a".repeat(33)));
    }
}
