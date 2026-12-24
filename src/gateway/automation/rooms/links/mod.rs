//! The members of a room on other gateways: what each gateway can do, the permits, and the turns that one gateway asks
//! from another. A gateway believes nothing about itself that comes from outside, and in doubt it says no.

pub(in crate::gateway::automation) mod address;
pub(in crate::gateway::automation) mod catalog;
pub(in crate::gateway::automation) mod grants;
pub(in crate::gateway::automation) mod policy;
pub(in crate::gateway::automation) mod secret;
pub(in crate::gateway::automation) mod stored;
pub(in crate::gateway::automation) mod task;

use serde_json::Value;

use super::{
    checks::{Check, Wrong, wrong_fields},
    files::is_hex,
};
use crate::gateway::access::{ask::Done, dictionary::Dictionary};

const PEER: Check<'_> = Check("gateway.hosted_room_peer:HostedRoomPeerError");
/// The version of the permits and of the turns. A gateway with another version gets no turn.
const VERSION: i64 = 2;
const MOST_IN_NAME: usize = 256;

/// A name of a room, a member, a gateway or a task. `gateway.hosted_room_peer:_identifier` of Hermes.
fn name(value: &Value, field: &str) -> Done<String> {
    let is_right = |text: &str| {
        text.starts_with(|first: char| first.is_ascii_alphanumeric())
            && text
                .bytes()
                .all(|sign| sign.is_ascii_alphanumeric() || b"._:@/-".contains(&sign))
    };
    let invalid = format!("{field} is invalid");
    PEER.formed(value, field, MOST_IN_NAME, is_right, &invalid)
}

/// `gateway.hosted_room_peer:_positive_int` of Hermes.
fn positive(value: &Value, field: &str) -> Done<i64> {
    let message = format!("{field} must be a positive integer");
    PEER.number(value, &message, 1, None)
}

/// A SHA-256 as text. `gateway.hosted_room_peer:_digest` of Hermes.
fn digest(value: &Value, field: &str) -> Done<String> {
    let text = value
        .as_str()
        .filter(|text| text.len() == 64 && is_hex(text));
    let text = text.ok_or_else(|| PEER.fail(format!("{field} must be a sha256 digest")))?;
    Ok(text.to_owned())
}

/// A dictionary with these keys and no others.
fn fields(value: &Value, label: &str, required: &[&str], optional: &[&str]) -> Done<Dictionary> {
    let Some(value) = Dictionary::of(value) else {
        return Err(PEER.fail(format!("{label} must be an object")));
    };
    let (problem, names) = match wrong_fields(&value, required, optional) {
        None => return Ok(value),
        Some(Wrong::Missing(names)) => ("missing", names.join(", ")),
        Some(Wrong::Unknown(names)) => ("unknown", names.join(", ")),
    };
    Err(PEER.fail(format!("{label} {problem} fields: {names}")))
}
