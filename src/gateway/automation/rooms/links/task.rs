//! A turn that one gateway asks from another, with everything that says which turn it is.

use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::{PEER, digest, fields, name, positive};
use crate::gateway::{
    access::{ask::Done, dictionary::Dictionary},
    automation::tools::fallible,
    profiles::secrets::is_same,
    python::strip,
    rules::{Rule, macros::plain, values::Record},
};

const CLASS: &str = "gateway.hosted_room_peer:HostedMemberDispatch";
const PROMPT_BYTES: usize = 256 * 1024;
const PROMPT: &str = "prompt";
const PROMPT_HASH: &str = "prompt_digest";

/// What a field must be.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Name,
    Number,
    Hash,
    /// The prompt and its hash have a check of their own.
    Prompt,
}

const FIELDS: [(&str, Kind); 17] = [
    ("protocol_version", Kind::Number),
    ("room_id", Kind::Name),
    ("home_install_id", Kind::Name),
    ("authority_gateway_id", Kind::Name),
    ("authority_epoch", Kind::Number),
    ("member_id", Kind::Name),
    ("target_install_id", Kind::Name),
    ("target_profile", Kind::Name),
    ("task_id", Kind::Name),
    ("execution_generation", Kind::Number),
    ("source_event_seq", Kind::Number),
    ("cancellation_scope_id", Kind::Name),
    (PROMPT, Kind::Prompt),
    (PROMPT_HASH, Kind::Prompt),
    ("capability_digest", Kind::Hash),
    ("execution_policy_digest", Kind::Hash),
    ("trace_id", Kind::Name),
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    fallible!(
        "gateway.hosted_room_peer:HostedMemberDispatch.from_mapping",
        |_call, value: Value| task(&value).map(record)
    ),
    plain!(
        "gateway.hosted_room_peer:HostedMemberDispatch.as_mapping",
        &[],
        |call| call.get::<Record<Dictionary>>("self")?.fields
    ),
];

/// The value of a field, after its check.
pub(super) fn checked(kind: Kind, value: &Value, field: &str) -> Done<Value> {
    Ok(match kind {
        Kind::Name => name(value, field)?.into(),
        Kind::Number => positive(value, field)?.into(),
        Kind::Hash => digest(value, field)?.into(),
        Kind::Prompt => value.clone(),
    })
}

/// The turn as an object of Python.
pub(in crate::gateway::automation::rooms) fn record(fields: Dictionary) -> Record<Dictionary> {
    Record {
        class: CLASS.to_owned(),
        fields,
    }
}

/// A turn from outside, after all checks.
pub(in crate::gateway::automation::rooms) fn task(value: &Value) -> Done<Dictionary> {
    let known = FIELDS.map(|(field, _)| field);
    let value = fields(value, "dispatch", &known, &[])?;
    let prompt = value.value(PROMPT);
    let text = prompt.as_str().filter(|text| !strip(text).is_empty());
    let text = text.ok_or_else(|| PEER.fail("prompt must be a non-empty string"))?;
    if text.len() > PROMPT_BYTES {
        return Err(PEER.fail("prompt is too large"));
    }
    let given = digest(&value.value(PROMPT_HASH), PROMPT_HASH)?;
    let expected = base16ct::lower::encode_string(&Sha256::digest(text));
    if !is_same(expected.as_bytes(), given.as_bytes()) {
        return Err(PEER.fail("prompt_digest does not match prompt"));
    }
    let mut task = Dictionary::default();
    for (field, kind) in FIELDS {
        task.put(field, checked(kind, &value.value(field), field)?);
    }
    Ok(task)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_prompt_must_have_its_hash() {
        let value = |text: &str| {
            let mut value = Dictionary::default();
            for (field, kind) in FIELDS {
                value.put(
                    field,
                    match kind {
                        Kind::Name => json!("a"),
                        Kind::Number => json!(1),
                        Kind::Hash => json!("b".repeat(64)),
                        Kind::Prompt => Value::Null,
                    },
                );
            }
            value.put(PROMPT, text);
            let hash = base16ct::lower::encode_string(&Sha256::digest("hello"));
            value.put(PROMPT_HASH, hash);
            value
        };
        let right = value("hello");
        assert_eq!(json!(task(&json!(right)).unwrap()), json!(right));
        let error = task(&json!(value("hello "))).unwrap_err();
        assert_eq!(error.text(), "prompt_digest does not match prompt");
        task(&json!(value(" "))).unwrap_err();
        let mut more = value("hello");
        more.put("more", 1);
        let error = task(&json!(more)).unwrap_err();
        assert_eq!(error.text(), "dispatch unknown fields: more");
    }
}
